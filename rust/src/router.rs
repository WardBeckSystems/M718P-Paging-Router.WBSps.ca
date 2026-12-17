// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The paging router's rules, with no MXL: who gets which zones, when, and what each zone plays, a block at a time.
//!
//! - A page asks for some of the sixteen zones at a PRIORITY, 1 … 4 (1: life safety). It waits in the QUEUE until every
//!   one of its zones is free; pages start in priority order, then in the order they came (a page that waits keeps its
//!   zones from a later or lower page, so it is not passed by). It waits at most its TIMEOUT, then it is dropped.
//! - Priority 1 does not wait: it takes its zones at the next block (10 ms here), and the pages it cuts go back to the
//!   queue (a live page carries on when the zones are free again, a stored message starts again).
//! - A zone plays one page at a time: never two at once.
//! - A page plays its CHIME first (two notes, the Generators' `Tone`), then its source: a live flow (a station's
//!   microphone) while its key is held or for its length, or a stored message once.
//!
//! Why a separate file: the rules are tested alone (rust/tests/paging.rs drives them with the Generators' tones). The
//! engine (engine.rs) gives them the flows and writes their zones.

use std::collections::VecDeque;
use std::sync::Arc;
use wbs_generators::Tone;

/// The number of zones. Why: the venues' PA has sixteen (PLACE.STAGE rust/venues zones.rs ZONES_MAX).
pub const ZONES: usize = 16;
/// The sample rate. Why: every flow of the Tap's places runs at 48 kHz.
pub const RATE: u32 = 48_000;
/// The chime: two notes (G5 then C5) of 0.45 s each, −12 dBFS, each falling away. Why: the pre-announce chime.
pub const CHIME_HZ: [f64; 2] = [783.99, 523.25];
pub const CHIME_NOTE: u64 = RATE as u64 * 45 / 100;
pub const CHIME_DB: f64 = -12.0;
/// A page fades in over 2 ms. Why: no click where a page starts (a cut page stops at once: priority 1 must be heard).
const FADE_IN: u64 = 96;
/// The longest live page, in samples (120 s). Why: a station key stuck down must not hold the zones for ever.
pub const LIVE_MAX: u64 = RATE as u64 * 120;
/// The default time a page waits in the queue (30 s). Why: an old page is no use once its moment is gone.
pub const TIMEOUT_S: f64 = 30.0;

/// Where a page's sound comes from.
#[derive(Clone)]
pub enum Source {
    /// a flow (a station's microphone, a turret's mic, any flow), read from the moment the page starts
    Live(String),
    /// a stored message, mono 48 kHz, played once
    Message(Arc<Vec<f32>>),
}

/// One page: what, where, how urgent.
#[derive(Clone)]
pub struct Page {
    /// the number that `request` gives
    pub id: u64,
    /// what the faces show: the station or the message
    pub name: String,
    /// what it plays
    pub src: Source,
    /// zones as bits: zone 1 = bit 0
    pub zones: u16,
    /// 1 (life safety) … 4
    pub priority: u8,
    /// two notes first
    pub chime: bool,
    /// a live page: its key is still held (released: it ends)
    pub held: bool,
    /// a live page's length in samples (None: while held, at most LIVE_MAX)
    pub length: Option<u64>,
    /// when it was asked for (samples of the router's clock)
    pub queued: u64,
    /// the longest wait in the queue (samples); then the page is dropped
    pub timeout: u64,
}

impl Page {
    /// Makes a page. Why: the API, the stations and the tests make pages the same way.
    pub fn new(name: &str, src: Source, zones: u16, priority: u8, chime: bool) -> Page {
        Page { id: 0, name: name.into(), src, zones, priority: priority.clamp(1, 4), chime, held: true, length: None, queued: 0, timeout: (TIMEOUT_S * RATE as f64) as u64 }
    }
}

/// A page that plays: its place in its sound and its two chime tones.
pub struct Active {
    /// the page itself
    pub page: Page,
    /// samples played (chime included)
    pub pos: u64,
    chime: [Tone; 2],
}

impl Active {
    fn new(page: Page) -> Active {
        let t = |k: usize| Tone::new(CHIME_HZ[k], CHIME_DB, RATE as f64);
        Active { page, pos: 0, chime: [t(0), t(1)] }
    }
    fn chime_len(&self) -> u64 {
        if self.page.chime { 2 * CHIME_NOTE } else { 0 }
    }
}

/// What happened, for the log and the faces.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// the page is heard now
    Started(u64),
    /// the page is over, or was cancelled
    Ended(u64),
    /// cut by a priority-1 page (the cut page, the page that cut it)
    Cut(u64, u64),
    /// it waited longer than its timeout and was dropped
    TimedOut(u64),
}

/// The router: the queue, the pages that play, the clock.
///
/// ```
/// use wbs_paging::router::{bits, Page, Router, Source};
///
/// let mut router = Router::default();
/// let id = router.request(Page::new("DESK", Source::Live("mic".into()), bits(&[1, 2]), 2, false));
/// // One block of 10 ms. The closure gives the next samples of a flow.
/// let zones = router.block(480, |_flow, n| vec![0.5; n]);
/// assert!(zones[0].is_some() && zones[1].is_some());
/// assert!(zones[2].is_none(), "zone 3 has no page");
/// router.release(id);
/// router.block(480, |_flow, n| vec![0.5; n]);
/// assert_eq!(router.busy(), 0);
/// ```
#[derive(Default)]
pub struct Router {
    /// the pages that wait
    pub queue: Vec<Page>,
    /// the pages that play
    pub active: Vec<Active>,
    /// the last 64 events, each with its time (samples)
    pub events: VecDeque<(u64, Event)>,
    /// samples since the router started
    pub now: u64,
    next: u64,
}

/// Gives the zones of a list of zone numbers (1 … 16) as bits. Why: the API names zones by number.
pub fn bits(zones: &[usize]) -> u16 {
    zones.iter().filter(|z| (1..=ZONES).contains(z)).fold(0, |b, z| b | 1 << (z - 1))
}

/// Gives the zone numbers of bits. Why: GET shows zones by number.
pub fn numbers(b: u16) -> Vec<usize> {
    (0..ZONES).filter(|k| b & (1 << k) != 0).map(|k| k + 1).collect()
}

impl Router {
    /// Queues a page. Gives its id. Why: every page waits in the queue first (even priority 1, for one block).
    pub fn request(&mut self, mut p: Page) -> u64 {
        self.next += 1;
        p.id = self.next;
        p.queued = self.now;
        self.queue.push(p);
        self.next
    }

    /// Lets go of a live page's key: it ends (or leaves the queue). Why: a station talks while its key is held.
    pub fn release(&mut self, id: u64) {
        self.queue.retain(|p| p.id != id);
        if let Some(a) = self.active.iter_mut().find(|a| a.page.id == id) {
            a.page.held = false;
        }
    }

    /// Takes a page away, queued or playing. Why: CANCEL on the face.
    pub fn cancel(&mut self, id: u64) {
        self.queue.retain(|p| p.id != id);
        if self.active.iter().any(|a| a.page.id == id) {
            self.active.retain(|a| a.page.id != id);
            self.log(Event::Ended(id));
        }
    }

    fn log(&mut self, e: Event) {
        self.events.push_back((self.now, e));
        while self.events.len() > 64 {
            self.events.pop_front();
        }
    }

    /// The zones that play a page now, as bits. Why: the tallies (zone busy) and the queue.
    pub fn busy(&self) -> u16 {
        self.active.iter().fold(0, |b, a| b | a.page.zones)
    }

    /// Gives the priority that zone `k` (0 …) plays now, if any. Why: the faces colour a busy zone by its priority.
    pub fn zone_priority(&self, k: usize) -> Option<u8> {
        self.active.iter().find(|a| a.page.zones & (1 << k) != 0).map(|a| a.page.priority)
    }

    /// The queue's turn: old pages dropped, priority 1 cuts in, then each waiting page that finds its zones free starts.
    ///
    /// Why: called at the start of each block, so a priority-1 page is heard within one block.
    pub fn schedule(&mut self) {
        let now = self.now;
        let (gone, keep): (Vec<Page>, Vec<Page>) = self.queue.drain(..).partition(|p| now.saturating_sub(p.queued) > p.timeout);
        self.queue = keep;
        for p in gone {
            self.log(Event::TimedOut(p.id));
        }
        self.queue.sort_by_key(|p| (p.priority, p.queued, p.id));
        // priority 1: the pages in its way go back to the queue
        let urgent: Vec<(u64, u16)> = self.queue.iter().filter(|p| p.priority == 1).map(|p| (p.id, p.zones)).collect();
        for (id, z) in urgent {
            let mut i = 0;
            while i < self.active.len() {
                if self.active[i].page.priority > 1 && self.active[i].page.zones & z != 0 {
                    let cut = self.active.remove(i).page;
                    self.log(Event::Cut(cut.id, id));
                    // a live page whose key is still held waits for the zones again; a message starts again
                    if cut.held || matches!(cut.src, Source::Message(_)) {
                        self.queue.push(Page { queued: now, ..cut });
                    }
                } else {
                    i += 1;
                }
            }
        }
        self.queue.sort_by_key(|p| (p.priority, p.queued, p.id));
        let mut claimed = 0u16;
        let mut i = 0;
        while i < self.queue.len() {
            let z = self.queue[i].zones;
            if z & (self.busy() | claimed) == 0 {
                let p = self.queue.remove(i);
                self.log(Event::Started(p.id));
                self.active.push(Active::new(p));
            } else {
                claimed |= z;
                i += 1;
            }
        }
    }

    /// Plays `n` samples: each zone's sound (None: no page, the zone is free), after `schedule`. `read(flow, n)` gives a
    /// live page's next `n` samples of its flow (mono).
    ///
    /// Why: the engine writes each zone's flow from it; the tests read it directly.
    pub fn block(&mut self, n: usize, mut read: impl FnMut(&str, usize) -> Vec<f64>) -> Vec<Option<Vec<f64>>> {
        self.schedule();
        let mut out: Vec<Option<Vec<f64>>> = vec![None; ZONES];
        let mut ended = Vec::new();
        for a in self.active.iter_mut() {
            let mut buf = vec![0.0; n];
            let cl = a.chime_len();
            // the chime, then the source
            let mut i = 0;
            while i < n && a.pos + (i as u64) < cl {
                let k = ((a.pos + i as u64) / CHIME_NOTE) as usize;
                let end = (i + (CHIME_NOTE * (k as u64 + 1) - (a.pos + i as u64)) as usize).min(n);
                a.chime[k].fill(&mut buf[i..end]);
                for (j, s) in buf[i..end].iter_mut().enumerate() {
                    let t = ((a.pos + (i + j) as u64) % CHIME_NOTE) as f64 / RATE as f64;
                    *s *= (t / 0.005).min(1.0) * (-t * 5.0).exp();
                }
                i = end;
            }
            let body = n - i;
            let at = (a.pos + i as u64).saturating_sub(cl);
            let mut done = false;
            if body > 0 {
                match &a.page.src {
                    Source::Live(flow) => {
                        let cap = a.page.length.unwrap_or(LIVE_MAX).min(LIVE_MAX);
                        let take = (body as u64).min(cap.saturating_sub(at)) as usize;
                        let v = read(flow, body);
                        for (o, s) in buf[i..i + take].iter_mut().zip(v) {
                            *o = s;
                        }
                        done = at + take as u64 >= cap || !a.page.held;
                    }
                    Source::Message(m) => {
                        let from = at as usize;
                        let to = (from + body).min(m.len());
                        for (o, &s) in buf[i..].iter_mut().zip(&m[from.min(to)..to]) {
                            *o = f64::from(s);
                        }
                        done = to >= m.len();
                    }
                }
            } else if !a.page.held && matches!(a.page.src, Source::Live(_)) && a.page.length.is_none() {
                // let go during the chime: no more
                done = true;
            }
            for (j, s) in buf.iter_mut().enumerate() {
                let p = a.pos + j as u64;
                if p < FADE_IN {
                    *s *= p as f64 / FADE_IN as f64;
                }
            }
            a.pos += n as u64;
            for (k, o) in out.iter_mut().enumerate() {
                if a.page.zones & (1 << k) != 0 {
                    *o = Some(buf.clone());
                }
            }
            if done {
                ended.push(a.page.id);
            }
        }
        for id in ended {
            self.active.retain(|a| a.page.id != id);
            self.log(Event::Ended(id));
        }
        self.now += n as u64;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live(name: &str, zones: &[usize], pr: u8, secs: f64) -> Page {
        let mut p = Page::new(name, Source::Live(name.into()), bits(zones), pr, false);
        p.length = Some((secs * RATE as f64) as u64);
        p
    }

    #[test]
    fn a_waiting_page_is_not_passed_by_a_lower_one() {
        let mut r = Router::default();
        let a = r.request(live("a", &[1], 3, 1.0));
        r.schedule();
        // b (priority 2) waits for zone 1; c (priority 4) wants zones 1 and 2: it must not start before b
        let b = r.request(live("b", &[1, 2], 2, 0.1));
        let c = r.request(live("c", &[2], 4, 0.1));
        r.schedule();
        assert_eq!(r.active.iter().map(|x| x.page.id).collect::<Vec<_>>(), [a]);
        assert_eq!(r.queue.iter().map(|x| x.id).collect::<Vec<_>>(), [b, c]);
    }

    #[test]
    fn a_page_waits_its_timeout_at_most() {
        let mut r = Router::default();
        r.request(live("a", &[1], 3, 100.0));
        let mut b = live("b", &[1], 3, 1.0);
        b.timeout = RATE as u64;
        let id = r.request(b);
        for _ in 0..150 {
            r.block(480, |_, n| vec![0.0; n]);
        }
        assert!(r.events.iter().any(|(_, e)| *e == Event::TimedOut(id)));
        assert!(r.queue.is_empty());
    }

    #[test]
    fn the_chime_comes_first() {
        let mut r = Router::default();
        let mut p = live("a", &[3], 3, 0.1);
        p.chime = true;
        r.request(p);
        let o = r.block(4800, |_, n| vec![0.0; n]);
        let z = o[2].as_ref().unwrap();
        assert!(z.iter().any(|s| s.abs() > 0.1), "the chime sounds");
        assert!(o[0].is_none() && o[3].is_none());
        assert_eq!(numbers(bits(&[1, 16, 17, 0])), [1, 16]);
    }
}
