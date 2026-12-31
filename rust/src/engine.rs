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

use crate::router::{ZONES, RATE};
use crate::{lock, zone_flow};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use wbs_mxl::{engine, MxlFlow};
use wbs_rackio::pace::{loud_slice, Pace, MIXER_REST};
use wbs_rackio::{Reader, MAXIMUM_BLOCK, RING_SECONDS};

/// The time of one pass. Why: a priority-1 page cuts in within one pass (the done-when: 50 milliseconds).
const PASS: Duration = Duration::from_millis(10);

/// A flow that the router reads, with its place in the ring.
struct In {
    reader: Option<Reader>,
    cursor: usize,
    tried: Option<Instant>,
}

impl In {
    /// Opens `id` (at most once a second), its cursor at the head. Why: a page plays from the moment it starts.
    fn open(id: &str) -> In {
        let reader = Reader::open(id).filter(|reader| reader.rate() == RATE && reader.channels() >= 1);
        let cursor = reader.as_ref().and_then(|reader| reader.head()).unwrap_or(0);
        In { reader, cursor, tried: Some(Instant::now()) }
    }
    /// Reads `sample_count` samples, the channels averaged; short or closed: silence. Why: a page and an intercom key
    /// are mono.
    fn take(&mut self, sample_count: usize) -> Vec<f64> {
        let mut mono = vec![0.0; sample_count];
        let Some(reader) = &self.reader else { return mono };
        let Some(head) = reader.head() else {
            self.reader = None;
            return mono;
        };
        let ring_length = reader.ring_length().max(1);
        let mut ready = (head + ring_length - self.cursor) % ring_length;
        if ready > MAXIMUM_BLOCK {
            self.cursor = (head + ring_length - MAXIMUM_BLOCK) % ring_length;
            ready = MAXIMUM_BLOCK;
        }
        let ready = ready.min(sample_count);
        let channels = reader.read(self.cursor, ready);
        self.cursor = (self.cursor + ready) % ring_length;
        let share = 1.0 / channels.len().max(1) as f64;
        for channel in &channels {
            for (sum, sample) in mono.iter_mut().zip(channel) {
                *sum += f64::from(*sample) * share;
            }
        }
        mono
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

/// The thread. Why: lib.rs `start` runs it once.
pub fn run() {
    let _ = wbs_rackio::real_time::promote(wbs_rackio::real_time::PRIORITY);
    let zone_flows = flows();
    let mut keys: Vec<In> = (0..ZONES).map(|zone| In::open(&format!("wbs-coms-zone{}", zone + 1))).collect();
    let mut live: HashMap<String, In> = HashMap::new();
    let mut last = Instant::now();
    let mut busy_was = u16::MAX;
    // The pace: PASS while a page plays or waits or an intercom key carries sound, 20 milliseconds once all was silent
    // for 4 seconds (Ward-Beck-Audio-Tap#38). Why: still within the 50 milliseconds in which a page must cut in.
    let mut pace = Pace::new(Instant::now(), PASS, MIXER_REST);
    let mut wait = PASS;
    loop {
        std::thread::sleep(wait);
        let sample_count = ((last.elapsed().as_secs_f64() * RATE as f64) as usize).min(MAXIMUM_BLOCK);
        if sample_count == 0 {
            continue;
        }
        last += Duration::from_secs_f64(sample_count as f64 / RATE as f64);
        // the intercom keys, opened again once a second when gone
        for (zone, key) in keys.iter_mut().enumerate() {
            if key.reader.is_none() && key.tried.is_none_or(|tried| tried.elapsed() >= Duration::from_secs(1)) {
                *key = In::open(&format!("wbs-coms-zone{}", zone + 1));
            }
        }
        let key_blocks: Vec<Vec<f64>> = keys.iter_mut().map(|key| key.take(sample_count)).collect();
        let (zone_blocks, busy, events) = {
            let mut paging = lock();
            // the live flows of the pages that play or wait: opened when their page starts
            let wanted: Vec<String> = paging.router.active.iter().filter_map(|active| match &active.page.source { crate::router::Source::Live(flow) => Some(flow.clone()), _ => None }).collect();
            live.retain(|flow, _| wanted.contains(flow));
            for flow in &wanted {
                live.entry(flow.clone()).or_insert_with(|| In::open(flow));
            }
            let before = paging.router.events.len();
            let zone_blocks = paging.router.block(sample_count, |flow, wanted_count| live.get_mut(flow).map(|input| input.take(wanted_count)).unwrap_or_else(|| vec![0.0; wanted_count]));
            let events: Vec<_> = paging.router.events.iter().skip(before.min(paging.router.events.len())).cloned().collect();
            wait = pace.after(!paging.router.active.is_empty() || key_blocks.iter().any(|block| loud_slice(block)), Instant::now());
            (zone_blocks, paging.router.busy(), events)
        };
        for (zone, (flow, block)) in zone_flows.iter().zip(zone_blocks).enumerate() {
            wbs_mxl::write_planar(flow, &[block.unwrap_or_else(|| key_blocks[zone].clone())]);
        }
        // the zone-busy tallies (IS-07), on a change
        if busy != busy_was {
            for zone in 0..ZONES {
                let zone_busy = busy & (1 << zone) != 0;
                if busy_was == u16::MAX || (busy_was & (1 << zone) != 0) != zone_busy {
                    wbs_tally::set(&format!("paging/zone{}/busy", zone + 1), &format!("PAGING ZONE {} · BUSY", zone + 1), "PAGING", json!(zone_busy), "paging");
                }
            }
            busy_was = busy;
        }
        for (_, event) in events {
            wbs_log::information("paging", &format!("{event:?}"));
        }
    }
}
