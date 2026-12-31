// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The blocks of the worker in a run that is the same each time: each sample and its place, compared with
//! `tests/golden/recorded-blocks.json` (XTM.WBSps.ca#301).
//!
//! The test gives the clock (wbs-pass-proof `TestClock`).
//!
//! A meant change of the sound: `WBS_GOLDEN_BLESS=1 cargo test -p wbs-paging recorded`, then commit the file. The whole
//! recording: `WBS_RECORD_FILE=<file>`.

use super::{key_flow, PagingClerk, Worker, PLACES};
use crate::router::{bits, Page, Router, Source};
use crate::{lock, state_in_use};
use serde_json::{json, Map, Value};
use std::sync::Arc;
use std::time::Duration;
use wbs_pass_proof::{Noise, Recording, TestClock};
use wbs_rackio::block_loop::BlockWorker;
use wbs_rackio::opener::Opener;

/// The time between two passes, and its frames at 48 kHz.
const STEP: Duration = Duration::from_millis(10);
const STEP_FRAMES: usize = 480;

/// The router with its sources, driven by the test.
pub(super) struct Room {
    pub(super) worker: Worker,
    clerk: PagingClerk,
    pub(super) sources: Vec<Noise>,
    recording: Recording,
    pass: usize,
    waits: Vec<Duration>,
}

impl Room {
    /// Moves the clock one step on, and writes the sources.
    pub(super) fn feed(&mut self) {
        TestClock::advance(STEP);
        self.pass += 1;
        // The sources rest one pass in seven, and give their frames on the next.
        if !self.pass.is_multiple_of(7) {
            for source in &mut self.sources {
                source.write(if self.pass % 7 == 1 { 2 * STEP_FRAMES } else { STEP_FRAMES });
            }
        }
    }

    /// Does one look of the opener thread. Why: the test has no thread, so that each run is the same.
    pub(super) fn look(&mut self) {
        self.worker.opener.desk().look(TestClock::now(), &mut self.clerk);
    }

    /// Does `passes` recorded passes, with a look of the opener thread before each.
    pub(super) fn run(&mut self, passes: usize) {
        for _pass in 0..passes {
            self.feed();
            self.look();
            let wait = self.worker.pass();
            if self.waits.last() != Some(&wait) {
                self.waits.push(wait);
            }
            self.recording.take();
        }
    }

    /// Gives the digest of the outputs until now, the waits that the worker asked for and the events of the router.
    fn result(&self) -> Value {
        let events: Vec<String> = lock().router.events.iter().map(|(time, event)| format!("{time} {event:?}")).collect();
        json!({"flows": self.recording.digests(), "waits": format!("{:?}", self.waits), "events": events})
    }
}

impl Room {
    /// Makes the router as new, with these sources, and its worker.
    pub(super) fn new(sources: Vec<Noise>) -> Room {
        lock().router = Router::default();
        TestClock::start_again();
        let worker = Worker::new(TestClock::now, Opener::new(PLACES));
        let mut recording = Recording::new("wbs-paging-zone-");
        recording.follow();
        let mut room = Room { worker, clerk: PagingClerk::default(), sources, recording, pass: 0, waits: Vec::new() };
        // The clock stands still: the pass takes the intercom keys and writes nothing.
        room.look();
        room.worker.pass();
        room
    }
}

/// The router keeps the newest 64 events, and the log gets every one, also those of a page that a person cancels.
#[test]
fn every_event_reaches_the_log() {
    let _alone = state_in_use();
    let mut room = Room::new(Vec::new());
    let (before, _) = wbs_log::tail_since(0, 0);
    let mut expected = Vec::new();
    for _page in 0..50 {
        let number = lock().router.request(Page::new("SHORT", Source::Message(Arc::new(vec![0.1; 100])), bits(&[1]), 4, false));
        room.run(2);
        expected.extend([format!("Started({number})"), format!("Ended({number})")]);
    }
    let cancelled = lock().router.request(Page::new("DESK", Source::Live("test-missing".into()), bits(&[1]), 4, false));
    room.run(1);
    lock().router.cancel(cancelled);
    room.run(1);
    room.look();
    expected.extend([format!("Started({cancelled})"), format!("Ended({cancelled})")]);
    let logged: Vec<String> = wbs_log::tail_since(before, 1000).1.iter().filter_map(|line| line.split_once("[paging] ").map(|(_, event)| event.to_string())).collect();
    assert_eq!(logged, expected);
    let kept: Vec<String> = lock().router.events.iter().map(|(_, event)| format!("{event:?}")).collect();
    assert_eq!(kept, expected[expected.len() - 64..], "the newest 64 stay");
}

/// Gives the loudest sample that zone `zone` (0 …) got in the next pass.
fn loudest(room: &mut Room, zone: usize, has_look: bool) -> f32 {
    room.feed();
    if has_look {
        room.look();
    }
    let from = room.worker.zone_flows[zone].write_head();
    room.worker.pass();
    room.worker.zone_flows[zone].read_planar(from, STEP_FRAMES)[0].iter().fold(0.0, |peak: f32, sample| peak.max(sample.abs()))
}

/// Gives the number of passes from the request of a page to its first sound. The look of the opener thread comes
/// `late` passes late.
fn passes_to_sound(late: usize) -> usize {
    let mut room = Room::new(vec![Noise::new("test-desk", 2, 0.3)]);
    room.run(14);
    lock().router.request(Page::new("DESK", Source::Live("test-desk".into()), bits(&[1]), 3, false));
    (0..20).position(|pass| loudest(&mut room, 0, !(1..=late).contains(&pass)) > 0.0).expect("the page is heard")
}

/// A page is heard at its third pass, as when the audio thread opened the flow itself; a look that comes late delays it by
/// that time and no more.
#[test]
fn a_page_starts_as_soon_as_its_flow_is_open() {
    let _alone = state_in_use();
    assert_eq!([0, 1, 2].map(passes_to_sound), [2, 3, 4]);
}

/// A microphone and an intercom key whose writers make their flows again are heard again, while the page plays on.
#[test]
fn a_source_that_is_made_again_is_heard_again() {
    let _alone = state_in_use();
    let mut room = Room::new(vec![Noise::new("test-desk", 2, 0.3), Noise::new(&key_flow(2), 1, 0.1)]);
    lock().router.request(Page::new("DESK", Source::Live("test-desk".into()), bits(&[1]), 3, false));
    room.run(10);
    assert_eq!(wbs_tally::value("paging/zone1/busy"), Some(json!(true)), "the opener thread told it");
    for (source, name) in room.sources.iter_mut().zip(["test-desk".to_string(), key_flow(2)]) {
        std::mem::replace(source, Noise::new(&name, 1, 0.3)).flow.close();
    }
    room.run(15);
    assert!([0, 2].map(|zone| (0..7).map(|_| loudest(&mut room, zone, true)).fold(0.0, f32::max)).iter().all(|peak| *peak > 0.0));
}

#[test]
fn the_recorded_blocks_are_the_same() {
    let _alone = state_in_use();
    let mut room = Room::new(vec![Noise::new("test-desk", 2, 0.3), Noise::new("test-safety", 1, 0.2), Noise::new(&key_flow(2), 1, 0.1)]);
    let mut results = Map::new();
    let request = |page: Page| lock().router.request(page);

    room.run(30);
    results.insert("the intercom key of zone 3".into(), room.result());

    let desk = request(Page::new("DESK", Source::Live("test-desk".into()), bits(&[1, 2, 3]), 3, true));
    room.run(130);
    results.insert("a page with its chime".into(), room.result());

    let safety = request(Page::new("SAFETY", Source::Live("test-safety".into()), bits(&[2]), 1, false));
    room.run(20);
    lock().router.release(safety);
    room.run(20);
    lock().router.release(desk);
    room.run(20);
    results.insert("a page that was cut in".into(), room.result());

    let message: Vec<f32> = (0..4_000).map(|index| (index % 100) as f32 / 200.0).collect();
    request(Page::new("DOORS", Source::Message(Arc::new(message)), bits(&[7, 16]), 4, false));
    request(Page::new("LOST", Source::Live("test-missing".into()), bits(&[8]), 4, false));
    room.run(20);
    results.insert("a message and a flow that is not there".into(), room.result());

    lock().router.queue.clear();
    lock().router.active.clear();
    // The key of zone 5 comes later: it is found within a second. Then all is silent, and the worker rests.
    room.sources = vec![Noise::new(&key_flow(4), 1, 0.1)];
    room.run(120);
    room.sources.clear();
    room.run(420);
    results.insert("a key that comes later, and the rest".into(), room.result());

    room.recording.write_file();
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/recorded-blocks.json");
    Recording::check(&golden, &Value::Object(results));
}
