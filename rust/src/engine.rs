// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The paging router's thread: every 10 milliseconds it reads the live pages' flows, runs the router (router.rs) and
//! writes the sixteen zone flows `wbs-paging-zone-<n>` (mono, 48 kilohertz).
//!
//! A zone with no page passes on its intercom key, COMS ZONE<n> (`wbs-coms-zone<n>`): the zone flows are the talkback
//! of the venue PA (public address) zones (PLACE.STAGE rust/venues zones.rs, its talkback function), so the intercom
//! key is still heard there, and the zone's TALK dip (−15 decibels while its talkback carries a voice) is the
//! programme's ducking under a page.
//!
//! Why a separate file: the MXL (Media eXchange Layer) and the clock are one job, apart from the rules (router.rs) and
//! the API (Application Programming Interface, lib.rs).

use crate::router::{Event, Router, ZoneBlocks, RATE, ZONES};
use crate::{lock, zone_flow};
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};
use wbs_mxl::{engine, MxlFlow};
use wbs_rackio::block_loop::{self, BlockWorker};
use wbs_rackio::opener::{Clerk, Opener, Tried};
use wbs_rackio::pace::{loud_slice, Pace, MIXER_REST};
use wbs_rackio::{HeldReader, MAXIMUM_BLOCK, MAXIMUM_CHANNELS, RING_SECONDS};

/// The time of one pass. Why: a priority-1 page cuts in within one pass (the done-when: 50 milliseconds).
const PASS: Duration = Duration::from_millis(10);

/// The places of the opener: the intercom key of each zone, then the live flows of the pages that play. Why as many as
/// zones: each page that plays has a zone of its own.
const PLACES: usize = 2 * ZONES;

/// Reads the next samples of `input`, the channels averaged, over the silence in `samples`; short or closed: silence. Why:
/// a page and an intercom key are mono.
fn take(input: &mut Option<HeldReader>, samples: &mut [f64]) {
    // The check comes immediately before the read: a read of a flow that was made again would make its old files again.
    let Some(reader) = input.as_mut().filter(|reader| !reader.is_let_go()) else { return };
    let ready = reader.available().unwrap_or(0).min(samples.len());
    let channels = reader.read(ready, ready);
    let share = 1.0 / channels.len().max(1) as f64;
    for channel in channels {
        for (sum, sample) in samples.iter_mut().zip(channel) {
            *sum += f64::from(*sample) * share;
        }
    }
}

/// The work of the opener thread around the opening: the log and the tallies, which the audio thread must not write
/// (WardBeckSystems/WBSps.ca-Site-building-tools#64).
#[derive(Default)]
struct PagingClerk {
    /// The busy zones as they were last told, as bits (None: not told yet).
    busy_was: Option<u16>,
    /// The events that go to the log now.
    events: Vec<(u64, Event)>,
}

impl PagingClerk {
    /// Sets the zone-busy tallies (IS-07 (Interface Specification 07)), on a change.
    fn tell_busy(&mut self, busy: u16) {
        for zone in 0..ZONES {
            let zone_busy = busy & (1 << zone) != 0;
            if self.busy_was.is_none_or(|busy_was| (busy_was & (1 << zone) != 0) != zone_busy) {
                wbs_tally::set(&format!("paging/zone{}/busy", zone + 1), &format!("PAGING ZONE {} · BUSY", zone + 1), "PAGING", json!(zone_busy), "paging");
            }
        }
        self.busy_was = Some(busy);
    }
}

/// Refuses a flow that the zones cannot play, and logs the reason when it is another one than at the last try.
///
/// Why the channels: the audio thread reads each of them, and a flow of another program can have 1024.
fn refuse_unfit(entry: &mut Tried) {
    let Some(reader) = &entry.reader else {
        if entry.is_new {
            entry.problem.clear();
        }
        return;
    };
    let (rate, channel_count) = (reader.rate(), reader.channels());
    if rate == RATE && (1..=MAXIMUM_CHANNELS).contains(&channel_count) {
        entry.problem.clear();
        return;
    }
    let problem = format!("{}: {rate} Hz, {channel_count} channels (the zones take {RATE} Hz, 1 … {MAXIMUM_CHANNELS} channels)", entry.source);
    if entry.problem != problem {
        wbs_log::warn("paging", &problem);
    }
    entry.problem = problem;
    entry.reader = None;
}

impl Clerk for PagingClerk {
    /// Refuses a flow of another rate or with too many channels, tells the busy zones and writes the events into the log.
    fn settle(&mut self, tried: &mut [Tried]) {
        for entry in tried {
            refuse_unfit(entry);
        }
        let busy = {
            let mut paging = lock();
            paging.router.take_not_logged(&mut self.events);
            paging.router.busy()
        };
        self.tell_busy(busy);
        for (_, event) in &self.events {
            wbs_log::information("paging", &format!("{event:?}"));
        }
    }
}

/// Makes the sixteen zone flows. Why: the venue zones and the router find them from the start, paged or not.
fn flows() -> Vec<Arc<MxlFlow>> {
    let mxl_engine = engine();
    (0..ZONES)
        .map(|zone| {
            let flow = Arc::new(MxlFlow::new(&mxl_engine.shared_memory_base_folder(), &mxl_engine.domain_id(), &zone_flow(zone), &format!("M718P PAGING ZONE {}", zone + 1), RATE, 1, RATE as usize * RING_SECONDS, 256, "paging"));
            wbs_mxl::register_flow(flow.clone());
            flow
        })
        .collect()
}

/// What the thread keeps from one pass to the next. Why: a test drives it one pass at a time, with its own clock. Each
/// buffer stays, so that a pass opens no file and allocates nothing.
struct Worker {
    zone_flows: Vec<Arc<MxlFlow>>,
    /// The thread that opens and closes the inputs, writes the log and sets the tallies.
    opener: Opener,
    /// The opened input of each place of the opener.
    inputs: Vec<Option<HeldReader>>,
    key_blocks: Vec<Vec<f64>>,
    page_blocks: ZoneBlocks,
    /// The time up to which the blocks are made.
    last: Instant,
    /// The busy zones at the last pass, as bits.
    busy_was: u16,
    /// PASS while a page plays or waits or an intercom key carries sound, 20 milliseconds once all was silent for 4
    /// seconds (Ward-Beck-Audio-Tap#38). Why: still within the 50 milliseconds in which a page must cut in.
    pace: Pace,
    wait: Duration,
    /// The monotonic clock. A test gives its own.
    now: fn() -> Instant,
}

/// Gives the intercom flow of zone `zone` (0 …).
fn key_flow(zone: usize) -> String {
    format!("wbs-coms-zone{}", zone + 1)
}

impl Worker {
    /// Makes the worker and the zone flows, and asks `opener` for the intercom keys.
    fn new(now: fn() -> Instant, opener: Opener) -> Worker {
        let mut worker = Worker {
            zone_flows: flows(),
            opener,
            inputs: (0..PLACES).map(|_| None).collect(),
            key_blocks: (0..ZONES).map(|_| Vec::with_capacity(MAXIMUM_BLOCK)).collect(),
            page_blocks: ZoneBlocks::default(),
            last: now(),
            busy_was: 0,
            pace: Pace::new(now(), PASS, MIXER_REST),
            wait: PASS,
            now,
        };
        for zone in 0..ZONES {
            worker.opener.want(zone, &key_flow(zone), now());
        }
        worker.meet_opener();
        worker
    }

    /// Gives the opener thread the wishes, and takes the inputs that it opened, each from its head. Why: a page plays from
    /// the moment it starts.
    fn meet_opener(&mut self) {
        let Worker { opener, inputs, .. } = self;
        opener.meet(|place, reader| inputs[place].replace(reader));
    }

    /// Asks for the live flows of the pages that play in `router`, and gives back those of the pages that ended.
    fn follow_pages(&mut self, router: &Router) {
        let now = (self.now)();
        let live_flows = || router.active.iter().filter_map(|active| active.page.live_flow());
        for place in ZONES..PLACES {
            let source = self.opener.source(place);
            if !source.is_empty() && !live_flows().any(|flow| flow == source) {
                if let Some(reader) = self.inputs[place].take() {
                    self.opener.give_back(reader);
                }
                self.opener.want(place, "", now);
            }
        }
        for flow in live_flows() {
            if place_of(&self.opener, flow).is_none() {
                if let Some(place) = place_of(&self.opener, "") {
                    self.opener.want(place, flow, now);
                }
            }
        }
    }

    /// Runs the router for `sample_count` samples into `page_blocks`, and asks for the flows of the pages that started.
    fn play_pages(&mut self, sample_count: usize) {
        let mut paging = lock();
        let Worker { opener, inputs, page_blocks, .. } = self;
        let read = |flow: &str, samples: &mut [f64]| {
            if let Some(place) = place_of(opener, flow) {
                take(&mut inputs[place], samples);
            }
        };
        paging.router.block_into(sample_count, read, page_blocks);
        self.follow_pages(&paging.router);
        let heard = !paging.router.active.is_empty() || self.key_blocks.iter().any(|block| loud_slice(block));
        self.wait = self.pace.after(heard, (self.now)());
        let busy = paging.router.busy();
        if paging.router.has_not_logged() || busy != self.busy_was {
            self.opener.ask();
        }
        self.busy_was = busy;
    }
}

/// Gives the place of the live flow `flow` in `opener` ("": a free place).
fn place_of(opener: &Opener, flow: &str) -> Option<usize> {
    (ZONES..PLACES).find(|place| opener.source(*place) == flow)
}

impl BlockWorker for Worker {
    /// Gives the flows that are gone or were made again back, and takes what was opened.
    fn rewire(&mut self) {
        let now = (self.now)();
        for (place, input) in self.inputs.iter_mut().enumerate() {
            if let Some(reader) = input.take_if(|reader| reader.is_let_go()) {
                self.opener.again(place, reader, now);
            }
        }
        self.meet_opener();
    }

    fn mix_block(&mut self) -> Duration {
        let since = (self.now)().saturating_duration_since(self.last);
        let sample_count = ((since.as_secs_f64() * RATE as f64) as usize).min(MAXIMUM_BLOCK);
        if sample_count == 0 {
            return self.wait;
        }
        self.last += Duration::from_secs_f64(sample_count as f64 / RATE as f64);
        for (input, block) in self.inputs.iter_mut().zip(&mut self.key_blocks) {
            block.clear();
            block.resize(sample_count, 0.0);
            take(input, block);
        }
        self.play_pages(sample_count);
        for (zone, (flow, key_block)) in self.zone_flows.iter().zip(&self.key_blocks).enumerate() {
            wbs_mxl::write_planar(flow, std::slice::from_ref(self.page_blocks.zone(zone).unwrap_or(key_block)));
        }
        // The wishes go now, so that the flow of a page that started is open at the next pass.
        self.meet_opener();
        self.wait
    }
}

/// The thread, real-time on the shared block loop (XTM.WBSps.ca#301). Why: lib.rs `start` runs it once.
pub fn run() {
    // The opener thread starts first: a new thread takes the scheduling of the one that makes it.
    let opener = Opener::start("paging-open", PLACES, PagingClerk::default());
    let make = move || {
        let worker = Worker::new(Instant::now, opener);
        // The first block is a whole one.
        std::thread::sleep(PASS);
        worker
    };
    block_loop::run(make, None);
}

/// The proof that a warm pass allocates nothing.
#[cfg(test)]
#[path = "allocation_tests.rs"]
mod allocation_tests;

/// The recorded blocks of a run.
#[cfg(test)]
#[path = "recording_tests.rs"]
mod recording_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use wbs_rackio::Reader;

    /// A flow of 65 channels or of another rate is refused with its reason; one of 64 channels is kept.
    #[test]
    fn a_flow_that_the_zones_cannot_play_is_refused() {
        let base = std::env::temp_dir().join(format!("wbs-paging-wide-{}", std::process::id()));
        for (rate, channel_count, is_kept) in [(RATE, MAXIMUM_CHANNELS, true), (RATE, MAXIMUM_CHANNELS + 1, false), (44_100, 2, false)] {
            let flow = MxlFlow::new(&base.to_string_lossy(), "dom", "test-wide", "WIDE", rate, channel_count, 4800, 256, "generator");
            let mut tried = [Tried { place: 0, source: "test-wide".into(), is_new: true, reader: Some(Reader::Own(Arc::new(flow))), problem: String::new() }];
            PagingClerk::default().settle(&mut tried);
            assert_eq!((tried[0].reader.is_some(), tried[0].problem.is_empty()), (is_kept, is_kept), "{rate} {channel_count}: {}", tried[0].problem);
        }
    }
}
