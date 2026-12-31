// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The proof that a warm pass of the worker allocates nothing, frees nothing and opens no file
//! (WardBeckSystems/WBSps.ca-Site-building-tools#64). The looks of the opener thread run between the passes, not counted.
//!
//! The pass in which a page starts or ends is not in it: it moves the page, and frees its names. It opens no file.

use super::key_flow;
use super::recording_tests::Room;
use crate::router::{bits, Page, Source};
use crate::{lock, state_in_use};
use std::sync::Arc;
use std::time::Duration;
use wbs_pass_proof::{watch, Counting, Found, Noise};
use wbs_rackio::block_loop::BlockWorker;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Checks `passes` passes, each by itself.
fn check(room: &mut Room, passes: usize, when: &str) {
    for pass in 0..passes {
        room.feed();
        room.look();
        let found = watch(|| {
            room.worker.pass();
        });
        assert_eq!(found, Found::NOTHING, "{when}, pass {pass}");
    }
}

#[test]
fn a_warm_pass_allocates_nothing_and_opens_no_file() {
    let _alone = state_in_use();
    let mut room = Room::new(vec![Noise::new("test-desk", 2, 0.3), Noise::new(&key_flow(2), 1, 0.1)]);
    let request = |page: Page| lock().router.request(page);
    room.run(3);
    check(&mut room, 100, "with an intercom key");

    request(Page::new("DESK", Source::Live("test-desk".into()), bits(&[1, 2]), 3, true));
    request(Page::new("DOORS", Source::Message(Arc::new(vec![0.1; 48_000 * 60])), bits(&[7]), 4, false));
    request(Page::new("WAITS", Source::Live("test-desk".into()), bits(&[2]), 4, false));
    room.run(3);
    // Longer than a second of real time: the reader marks are due in it.
    // A fixed number of passes: the page that waits is dropped after 30 seconds of the test clock.
    for _part in 0..24 {
        check(&mut room, 50, "with a page, a message and a page that waits");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The passes in which a page starts, is cut and ends open no file.
#[test]
fn a_page_that_starts_or_ends_opens_no_file() {
    let _alone = state_in_use();
    let mut room = Room::new(vec![Noise::new("test-desk", 2, 0.3), Noise::new("test-safety", 1, 0.2)]);
    for pass in 0..120 {
        match pass {
            10 => drop(lock().router.request(Page::new("DESK", Source::Live("test-desk".into()), bits(&[1, 2]), 3, false))),
            40 => drop(lock().router.request(Page::new("SAFETY", Source::Live("test-safety".into()), bits(&[2]), 1, false))),
            70 => lock().router.release(2),
            100 => lock().router.release(1),
            _ => {}
        }
        room.feed();
        room.look();
        let found = watch(|| {
            room.worker.pass();
        });
        assert_eq!(found.file_opens, 0, "pass {pass}");
    }
    assert_eq!(lock().router.busy(), 0, "both pages ended");
}
