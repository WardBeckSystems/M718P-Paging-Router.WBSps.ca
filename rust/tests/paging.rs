// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The done-when of XTM.WBSps.ca#122, driven by the Generators' tones: each station's microphone is a `Tone` at its own
//! frequency, and each zone's output is measured block by block (Goertzel) for which tone it carries.
//!
//! - Two pages at once to overlapping zones play in priority order, with no overlap: no block of a shared zone ever
//!   carries both tones, and the higher page plays first.
//! - A priority-1 page cuts in within 50 milliseconds.
//!
//! Why: the paging rules are the safety of a venue; these tests hold them.

use std::collections::HashMap;
use wbs_generators::Tone;
use wbs_paging::router::{bits, Event, Page, Router, Source, RATE};

/// The block of the engine: 10 milliseconds. Why: the tests run the router as the engine does.
const BLOCK: usize = 480;

/// Gives the level (0 … 1 amplitude) of `hertz` in `samples`. Why: tells which station a zone carries.
fn goertzel(samples: &[f64], hertz: f64) -> f64 {
    let angular = 2.0 * std::f64::consts::PI * hertz / RATE as f64;
    let coefficient = 2.0 * angular.cos();
    let (mut previous, mut before_previous) = (0.0, 0.0);
    for &sample in samples {
        let next = sample + coefficient * previous - before_previous;
        before_previous = previous;
        previous = next;
    }
    (previous * previous + before_previous * before_previous - coefficient * previous * before_previous).max(0.0).sqrt() * 2.0 / samples.len() as f64
}

/// The stations' microphones: one Generators tone each (−12 decibels full scale). Why: a page's sound is known exactly.
struct Microphones(HashMap<String, Tone>);

impl Microphones {
    fn new(tones: &[(&str, f64)]) -> Microphones {
        Microphones(tones.iter().map(|(name, hertz)| (name.to_string(), Tone::new(*hertz, -12.0, RATE as f64))).collect())
    }
    fn read(&mut self, flow: &str, sample_count: usize) -> Vec<f64> {
        let mut samples = vec![0.0; sample_count];
        if let Some(tone) = self.0.get_mut(flow) {
            tone.fill(&mut samples);
        }
        samples
    }
}

/// A live page of `seconds` from `flow`, no chime. Why: the tone is then heard from the first block.
fn page(flow: &str, zones: &[usize], priority: u8, seconds: f64) -> Page {
    let mut page = Page::new(flow, Source::Live(flow.into()), bits(zones), priority, false);
    page.length = Some((seconds * RATE as f64) as u64);
    page
}

/// The tone that a block carries: 1 (A, 1 kilohertz), 2 (B, 1.5 kilohertz), 3 (C, 2.25 kilohertz), 12 / 13 … for two
/// at once, 0 none.
fn which(samples: &[f64]) -> u32 {
    let mut found = 0;
    for (tone, hertz) in [(1, 1000.0), (2, 1500.0), (3, 2250.0)] {
        if goertzel(samples, hertz) > 0.05 {
            found = found * 10 + tone;
        }
    }
    found
}

#[test]
fn two_pages_to_overlapping_zones_play_in_priority_order_without_overlap() {
    let mut microphones = Microphones::new(&[("A", 1000.0), ("B", 1500.0)]);
    let mut router = Router::default();
    // in the same block: A at priority 3 to zones 1-4, B at priority 2 to zones 3-6
    let later_page = router.request(page("A", &[1, 2, 3, 4], 3, 0.5));
    let sooner_page = router.request(page("B", &[3, 4, 5, 6], 2, 0.5));
    let mut zone3 = Vec::new();
    let mut zone1 = Vec::new();
    for _ in 0..120 {
        let zones = router.block(BLOCK, |flow, sample_count| microphones.read(flow, sample_count));
        zone3.push(zones[2].as_deref().map(which).unwrap_or(0));
        zone1.push(zones[0].as_deref().map(which).unwrap_or(0));
        // zone 5 is B's only
        if let Some(zone5) = &zones[4] {
            assert!(matches!(which(zone5), 0 | 2), "zone 5 carries only B");
        }
    }
    // never both tones in a shared zone
    assert!(zone3.iter().all(|tone| matches!(tone, 0..=2)), "zone 3 overlapped: {zone3:?}");
    // B (priority 2) first, then A, nothing else
    let mut runs: Vec<u32> = zone3.iter().copied().filter(|tone| *tone != 0).collect();
    runs.dedup();
    assert_eq!(runs, [2, 1], "zone 3 plays B then A: {zone3:?}");
    // A waits whole: zone 1 (not shared) stays silent until A starts, so A plays in one piece
    let first_a = zone1.iter().position(|tone| *tone == 1).unwrap();
    assert!(first_a >= 49, "A waited for B to finish (block {first_a})");
    let started: Vec<u64> = router.events.iter().filter_map(|(_, event)| if let Event::Started(id) = event { Some(*id) } else { None }).collect();
    assert_eq!(started, [sooner_page, later_page]);
}

#[test]
fn a_priority_1_page_cuts_in_within_50_milliseconds() {
    let mut microphones = Microphones::new(&[("A", 1000.0), ("C", 2250.0)]);
    let mut router = Router::default();
    let running_page = router.request(page("A", &[1, 2, 3], 3, 5.0));
    for _ in 0..30 {
        let zones = router.block(BLOCK, |flow, sample_count| microphones.read(flow, sample_count));
        assert_eq!(which(zones[1].as_ref().unwrap()), 1);
    }
    // the safety call to zone 2 arrives between two blocks
    let safety_page = router.request(page("C", &[2], 1, 1.0));
    let asked = router.now;
    let mut heard = None;
    for _ in 0..10 {
        let at = router.now;
        let zones = router.block(BLOCK, |flow, sample_count| microphones.read(flow, sample_count));
        let tone = zones[1].as_deref().map(which).unwrap_or(0);
        assert_ne!(tone, 12, "never both in zone 2");
        assert_ne!(tone, 13);
        if tone == 3 && heard.is_none() {
            heard = Some(at);
        }
        // A was cut in every zone (one page plays whole or waits), the zones 1 and 3 go quiet
        if heard.is_some() {
            assert!(zones[0].is_none() && zones[2].is_none());
        }
    }
    let milliseconds = (heard.expect("C heard") - asked) as f64 * 1000.0 / RATE as f64;
    assert!(milliseconds <= 50.0, "priority 1 heard after {milliseconds} ms");
    assert!(router.events.iter().any(|(_, event)| *event == Event::Cut(running_page, safety_page)));
    // A, still within its length, waits and plays again after C
    for _ in 0..120 {
        router.block(BLOCK, |flow, sample_count| microphones.read(flow, sample_count));
    }
    let restarts = router.events.iter().filter(|(_, event)| *event == Event::Started(running_page)).count();
    assert_eq!(restarts, 2);
}

#[test]
fn a_stored_message_plays_once_after_its_chime() {
    let mut router = Router::default();
    // a 0.2 second message: the Generators' tone at 1.5 kilohertz
    let mut samples = vec![0.0; RATE as usize / 5];
    Tone::new(1500.0, -12.0, RATE as f64).fill(&mut samples);
    let message: Vec<f32> = samples.iter().map(|sample| *sample as f32).collect();
    router.request(Page::new("doors", Source::Message(std::sync::Arc::new(message)), bits(&[7]), 4, true));
    let mut heard = Vec::new();
    for _ in 0..140 {
        let zones = router.block(BLOCK, |_, sample_count| vec![0.0; sample_count]);
        heard.push(zones[6].as_deref().map(|zone| (goertzel(zone, 783.99) > 0.02, goertzel(zone, 1500.0) > 0.05)));
    }
    let chime = heard.iter().position(|block| block.is_some_and(|tones| tones.0)).unwrap();
    let body = heard.iter().position(|block| block.is_some_and(|tones| tones.1)).unwrap();
    assert_eq!(chime, 0);
    assert!(body >= 90, "the message after the 0.9 s chime (block {body})");
    assert!(heard[body + 25].is_none(), "played once, then the zone is free");
}
