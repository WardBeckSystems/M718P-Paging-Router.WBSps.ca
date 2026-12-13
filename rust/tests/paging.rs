// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The done-when of XTM.WBSps.ca#122, driven by the Generators' tones: each station's microphone is a `Tone` at its own
//! frequency, and each zone's output is measured block by block (Goertzel) for which tone it carries.
//!
//! - Two pages at once to overlapping zones play in priority order, with no overlap: no block of a shared zone ever
//!   carries both tones, and the higher page plays first.
//! - A priority-1 page cuts in within 50 ms.
//!
//! Why: the paging rules are the safety of a venue; these tests hold them.

use std::collections::HashMap;
use wbs_generators::Tone;
use wbs_paging::router::{bits, Event, Page, Router, Source, RATE};

/// The block of the engine: 10 ms. Why: the tests run the router as the engine does.
const N: usize = 480;

/// Gives the level (0 … 1 amplitude) of `hz` in `x`. Why: tells which station a zone carries.
fn goertzel(x: &[f64], hz: f64) -> f64 {
    let w = 2.0 * std::f64::consts::PI * hz / RATE as f64;
    let c = 2.0 * w.cos();
    let (mut s1, mut s2) = (0.0, 0.0);
    for &v in x {
        let s = v + c * s1 - s2;
        s2 = s1;
        s1 = s;
    }
    (s1 * s1 + s2 * s2 - c * s1 * s2).max(0.0).sqrt() * 2.0 / x.len() as f64
}

/// The stations' microphones: one Generators tone each (−12 dBFS). Why: a page's sound is known exactly.
struct Mics(HashMap<String, Tone>);

impl Mics {
    fn new(f: &[(&str, f64)]) -> Mics {
        Mics(f.iter().map(|(n, hz)| (n.to_string(), Tone::new(*hz, -12.0, RATE as f64))).collect())
    }
    fn read(&mut self, flow: &str, n: usize) -> Vec<f64> {
        let mut v = vec![0.0; n];
        if let Some(t) = self.0.get_mut(flow) {
            t.fill(&mut v);
        }
        v
    }
}

/// A live page of `secs` from `flow`, no chime. Why: the tone is then heard from the first block.
fn page(flow: &str, zones: &[usize], priority: u8, secs: f64) -> Page {
    let mut p = Page::new(flow, Source::Live(flow.into()), bits(zones), priority, false);
    p.length = Some((secs * RATE as f64) as u64);
    p
}

/// The tone that a block carries: 1 (A, 1 kHz), 2 (B, 1.5 kHz), 3 (C, 2.25 kHz), 12 / 13 … for two at once, 0 none.
fn which(x: &[f64]) -> u32 {
    let mut w = 0;
    for (k, hz) in [(1, 1000.0), (2, 1500.0), (3, 2250.0)] {
        if goertzel(x, hz) > 0.05 {
            w = w * 10 + k;
        }
    }
    w
}

#[test]
fn two_pages_to_overlapping_zones_play_in_priority_order_without_overlap() {
    let mut mics = Mics::new(&[("A", 1000.0), ("B", 1500.0)]);
    let mut r = Router::default();
    // in the same block: A at priority 3 to zones 1-4, B at priority 2 to zones 3-6
    let a = r.request(page("A", &[1, 2, 3, 4], 3, 0.5));
    let b = r.request(page("B", &[3, 4, 5, 6], 2, 0.5));
    let mut zone3 = Vec::new();
    let mut zone1 = Vec::new();
    for _ in 0..120 {
        let o = r.block(N, |f, n| mics.read(f, n));
        zone3.push(o[2].as_deref().map(which).unwrap_or(0));
        zone1.push(o[0].as_deref().map(which).unwrap_or(0));
        // zone 5 is B's only
        if let Some(z) = &o[4] {
            assert!(matches!(which(z), 0 | 2), "zone 5 carries only B");
        }
    }
    // never both tones in a shared zone
    assert!(zone3.iter().all(|w| matches!(w, 0..=2)), "zone 3 overlapped: {zone3:?}");
    // B (priority 2) first, then A, nothing else
    let mut runs: Vec<u32> = zone3.iter().copied().filter(|w| *w != 0).collect();
    runs.dedup();
    assert_eq!(runs, [2, 1], "zone 3 plays B then A: {zone3:?}");
    // A waits whole: zone 1 (not shared) stays silent until A starts, so A plays in one piece
    let first_a = zone1.iter().position(|w| *w == 1).unwrap();
    assert!(first_a >= 49, "A waited for B to finish (block {first_a})");
    let started: Vec<u64> = r.events.iter().filter_map(|(_, e)| if let Event::Started(i) = e { Some(*i) } else { None }).collect();
    assert_eq!(started, [b, a]);
}

#[test]
fn a_priority_1_page_cuts_in_within_50_ms() {
    let mut mics = Mics::new(&[("A", 1000.0), ("C", 2250.0)]);
    let mut r = Router::default();
    let a = r.request(page("A", &[1, 2, 3], 3, 5.0));
    for _ in 0..30 {
        let o = r.block(N, |f, n| mics.read(f, n));
        assert_eq!(which(o[1].as_ref().unwrap()), 1);
    }
    // the safety call to zone 2 arrives between two blocks
    let c = r.request(page("C", &[2], 1, 1.0));
    let asked = r.now;
    let mut heard = None;
    for _ in 0..10 {
        let at = r.now;
        let o = r.block(N, |f, n| mics.read(f, n));
        let w = o[1].as_deref().map(which).unwrap_or(0);
        assert_ne!(w, 12, "never both in zone 2");
        assert_ne!(w, 13);
        if w == 3 && heard.is_none() {
            heard = Some(at);
        }
        // A was cut in every zone (one page plays whole or waits), the zones 1 and 3 go quiet
        if heard.is_some() {
            assert!(o[0].is_none() && o[2].is_none());
        }
    }
    let ms = (heard.expect("C heard") - asked) as f64 * 1000.0 / RATE as f64;
    assert!(ms <= 50.0, "priority 1 heard after {ms} ms");
    assert!(r.events.iter().any(|(_, e)| *e == Event::Cut(a, c)));
    // A, still within its length, waits and plays again after C
    for _ in 0..120 {
        r.block(N, |f, n| mics.read(f, n));
    }
    let restarts = r.events.iter().filter(|(_, e)| *e == Event::Started(a)).count();
    assert_eq!(restarts, 2);
}

#[test]
fn a_stored_message_plays_once_after_its_chime() {
    let mut r = Router::default();
    // a 0.2 s message: the Generators' tone at 1.5 kHz
    let mut m = vec![0.0; RATE as usize / 5];
    Tone::new(1500.0, -12.0, RATE as f64).fill(&mut m);
    let msg: Vec<f32> = m.iter().map(|s| *s as f32).collect();
    r.request(Page::new("doors", Source::Message(std::sync::Arc::new(msg)), bits(&[7]), 4, true));
    let mut w = Vec::new();
    for _ in 0..140 {
        let o = r.block(N, |_, n| vec![0.0; n]);
        w.push(o[6].as_deref().map(|x| (goertzel(x, 783.99) > 0.02, goertzel(x, 1500.0) > 0.05)));
    }
    let chime = w.iter().position(|x| x.is_some_and(|x| x.0)).unwrap();
    let body = w.iter().position(|x| x.is_some_and(|x| x.1)).unwrap();
    assert_eq!(chime, 0);
    assert!(body >= 90, "the message after the 0.9 s chime (block {body})");
    assert!(w[body + 25].is_none(), "played once, then the zone is free");
}
