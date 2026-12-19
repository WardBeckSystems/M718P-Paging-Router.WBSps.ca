// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The paging router's thread: every 10 ms it reads the live pages' flows, runs the router (router.rs) and writes the
//! sixteen zone flows `wbs-paging-zone-<n>` (mono, 48 kHz).
//!
//! A zone with no page passes on its intercom key, COMS ZONE<n> (`wbs-coms-zone<n>`): the zone flows are the talkback
//! of the venue PA zones (PLACE.STAGE rust/venues zones.rs `tb_of`), so the intercom key is still heard there, and
//! the zone's TALK dip (−15 dB while its talkback carries a voice) is the programme's ducking under a page.
//!
//! Why a separate file: the MXL and the clock are one job, apart from the rules (router.rs) and the API (lib.rs).

use crate::router::{ZONES, RATE};
use crate::{lock, zone_flow};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use wbs_mxl::{engine, MxlFlow};
use wbs_rackio::pace::{loud_slice, Pace, MIXER_REST};
use wbs_rackio::{Reader, MAX_BLOCK, RING_S};

/// The time of one pass. Why: a priority-1 page cuts in within one pass (the done-when: 50 ms).
const PASS: Duration = Duration::from_millis(10);

/// A flow that the router reads, with its place in the ring.
struct In {
    r: Option<Reader>,
    cursor: usize,
    tried: Option<Instant>,
}

impl In {
    /// Opens `id` (at most once a second), its cursor at the head. Why: a page plays from the moment it starts.
    fn open(id: &str) -> In {
        let r = Reader::open(id).filter(|r| r.rate() == RATE && r.channels() >= 1);
        let cursor = r.as_ref().and_then(|r| r.head()).unwrap_or(0);
        In { r, cursor, tried: Some(Instant::now()) }
    }
    /// Reads `n` samples, the channels averaged; short or closed: silence. Why: a page and an intercom key are mono.
    fn take(&mut self, n: usize) -> Vec<f64> {
        let mut m = vec![0.0; n];
        let Some(r) = &self.r else { return m };
        let Some(head) = r.head() else {
            self.r = None;
            return m;
        };
        let len = r.len().max(1);
        let mut a = (head + len - self.cursor) % len;
        if a > MAX_BLOCK {
            self.cursor = (head + len - MAX_BLOCK) % len;
            a = MAX_BLOCK;
        }
        let a = a.min(n);
        let c = r.read(self.cursor, a);
        self.cursor = (self.cursor + a) % len;
        let k = 1.0 / c.len().max(1) as f64;
        for ch in &c {
            for (o, v) in m.iter_mut().zip(ch) {
                *o += f64::from(*v) * k;
            }
        }
        m
    }
}

/// Makes the sixteen zone flows. Why: the venue zones and the router find them from the start, paged or not.
fn flows() -> Vec<Arc<MxlFlow>> {
    let e = engine();
    (0..ZONES)
        .map(|k| {
            let f = Arc::new(MxlFlow::new(&e.shm_base_dir(), &e.domain_id(), &zone_flow(k), &format!("M718P PAGING ZONE {}", k + 1), RATE, 1, RATE as usize * RING_S, 256, "paging"));
            wbs_mxl::register_flow(f.clone());
            f
        })
        .collect()
}

/// The thread. Why: lib.rs `start` runs it once.
pub fn run() {
    let _ = wbs_rackio::rt::promote(wbs_rackio::rt::PRIO);
    let outs = flows();
    let mut keys: Vec<In> = (0..ZONES).map(|k| In::open(&format!("wbs-coms-zone{}", k + 1))).collect();
    let mut live: HashMap<String, In> = HashMap::new();
    let mut last = Instant::now();
    let mut busy_was = u16::MAX;
    // The pace: PASS while a page plays or waits or an intercom key carries sound, 20 ms once all was silent for 4 s
    // (Ward-Beck-Audio-Tap#38). Why: still within the 50 ms in which a page must cut in.
    let mut pace = Pace::new(Instant::now(), PASS, MIXER_REST);
    let mut wait = PASS;
    loop {
        std::thread::sleep(wait);
        let n = ((last.elapsed().as_secs_f64() * RATE as f64) as usize).min(MAX_BLOCK);
        if n == 0 {
            continue;
        }
        last += Duration::from_secs_f64(n as f64 / RATE as f64);
        // the intercom keys, opened again once a second when gone
        for (k, i) in keys.iter_mut().enumerate() {
            if i.r.is_none() && i.tried.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
                *i = In::open(&format!("wbs-coms-zone{}", k + 1));
            }
        }
        let key_blocks: Vec<Vec<f64>> = keys.iter_mut().map(|i| i.take(n)).collect();
        let (out, busy, events) = {
            let mut s = lock();
            // the live flows of the pages that play or wait: opened when their page starts
            let want: Vec<String> = s.router.active.iter().filter_map(|a| match &a.page.src { crate::router::Source::Live(f) => Some(f.clone()), _ => None }).collect();
            live.retain(|f, _| want.contains(f));
            for f in &want {
                live.entry(f.clone()).or_insert_with(|| In::open(f));
            }
            let before = s.router.events.len();
            let out = s.router.block(n, |flow, m| live.get_mut(flow).map(|i| i.take(m)).unwrap_or_else(|| vec![0.0; m]));
            let events: Vec<_> = s.router.events.iter().skip(before.min(s.router.events.len())).cloned().collect();
            wait = pace.after(!s.router.active.is_empty() || key_blocks.iter().any(|b| loud_slice(b)), Instant::now());
            (out, s.router.busy(), events)
        };
        for (k, (f, o)) in outs.iter().zip(out).enumerate() {
            wbs_mxl::write_planar(f, &[o.unwrap_or_else(|| key_blocks[k].clone())]);
        }
        // the zone-busy tallies (IS-07), on a change
        if busy != busy_was {
            for k in 0..ZONES {
                let b = busy & (1 << k) != 0;
                if busy_was == u16::MAX || (busy_was & (1 << k) != 0) != b {
                    wbs_tally::set(&format!("paging/zone{}/busy", k + 1), &format!("PAGING ZONE {} · BUSY", k + 1), "PAGING", json!(b), "paging");
                }
            }
            busy_was = busy;
        }
        for (_, e) in events {
            wbs_log::info("paging", &format!("{e:?}"));
        }
    }
}
