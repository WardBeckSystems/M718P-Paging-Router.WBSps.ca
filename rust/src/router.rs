// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The paging router's rules, with no MXL (Media eXchange Layer): who gets which zones, when, and what each zone plays,
//! a block at a time.
//!
//! - A page asks for some of the sixteen zones at a PRIORITY, 1 … 4 (1: life safety). It waits in the QUEUE until every
//!   one of its zones is free; pages start in priority order, then in the order they came (a page that waits keeps its
//!   zones from a later or lower page, so it is not passed by). It waits at most its TIMEOUT, then it is dropped.
//! - Priority 1 does not wait: it takes its zones at the next block (10 milliseconds here), and the pages it cuts go back
//!   to the queue (a live page carries on when the zones are free again, a stored message starts again).
//! - A zone plays one page at a time: never two at once.
//! - A page plays its CHIME first (two notes, the Generators' `Tone`), then its source: a live flow (a station's
//!   microphone) while its key is held or for its length, or a stored message once.
//!
//! Why a separate file: the rules are tested alone (rust/tests/paging.rs drives them with the Generators' tones). The
//! engine (engine.rs) gives them the flows and writes their zones.

use std::collections::VecDeque;
use std::sync::Arc;
use wbs_generators::Tone;

/// The number of zones. Why: the venues' PA (public address) has sixteen (PLACE.STAGE rust/venues zones.rs ZONES_MAX).
pub const ZONES: usize = 16;
/// The sample rate. Why: every flow of the Tap's places runs at 48 kilohertz.
pub const RATE: u32 = 48_000;
/// The chime: two notes (G5 then C5) of 0.45 seconds each, −12 decibels full scale, each falling away. Why: the
/// pre-announce chime.
pub const CHIME_HERTZ: [f64; 2] = [783.99, 523.25];
/// The length of one chime note, samples.
pub const CHIME_NOTE: u64 = RATE as u64 * 45 / 100;
/// The level of the chime, decibels full scale.
pub const CHIME_DECIBELS: f64 = -12.0;
/// A page fades in over 2 milliseconds. Why: no click where a page starts (a cut page stops at once: priority 1 must be
/// heard).
const FADE_IN: u64 = 96;
/// The longest live page, in samples (120 seconds). Why: a station key stuck down must not hold the zones for ever.
pub const LONGEST_LIVE: u64 = RATE as u64 * 120;
/// The default time a page waits in the queue (30 seconds). Why: an old page is no use once its moment is gone.
pub const TIMEOUT_SECONDS: f64 = 30.0;

/// Where a page's sound comes from.
#[derive(Clone)]
pub enum Source {
    /// a flow (a station's microphone, a turret's microphone, any flow), read from the moment the page starts
    Live(String),
    /// a stored message, mono 48 kilohertz, played once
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
    pub source: Source,
    /// zones as bits: zone 1 = bit 0
    pub zones: u16,
    /// 1 (life safety) … 4
    pub priority: u8,
    /// two notes first
    pub chime: bool,
    /// a live page: its key is still held (released: it ends)
    pub held: bool,
    /// a live page's length in samples (None: while held, at most LONGEST_LIVE)
    pub length: Option<u64>,
    /// when it was asked for (samples of the router's clock)
    pub queued: u64,
    /// the longest wait in the queue (samples); then the page is dropped
    pub timeout: u64,
}

impl Page {
    /// Makes a page. Why: the API (Application Programming Interface), the stations and the tests make pages the same way.
    pub fn new(name: &str, source: Source, zones: u16, priority: u8, chime: bool) -> Page {
        Page { id: 0, name: name.into(), source, zones, priority: priority.clamp(1, 4), chime, held: true, length: None, queued: 0, timeout: (TIMEOUT_SECONDS * RATE as f64) as u64 }
    }
}

impl Page {
    /// Gives the flow of a live page. Why: the engine opens it when the page starts.
    pub fn live_flow(&self) -> Option<&str> {
        match &self.source {
            Source::Live(flow) => Some(flow),
            Source::Message(_) => None,
        }
    }
}

/// The sound of each zone for one block. Its buffers stay from block to block, so that a block allocates nothing
/// (WardBeckSystems/WBSps.ca-Site-building-tools#64).
#[derive(Default)]
pub struct ZoneBlocks {
    samples: [Vec<f64>; ZONES],
    /// The zones that a page plays in, as bits.
    played: u16,
}

impl ZoneBlocks {
    /// Gives the sound of zone `zone` (0 …), or None when no page plays there.
    pub fn zone(&self, zone: usize) -> Option<&Vec<f64>> {
        (self.played & (1 << zone) != 0).then(|| &self.samples[zone])
    }
}

/// A page that plays: its place in its sound and its two chime tones.
pub struct Active {
    /// the page itself
    pub page: Page,
    /// samples played (chime included)
    pub position: u64,
    chime: [Tone; 2],
}

impl Active {
    fn new(page: Page) -> Active {
        let tone = |note: usize| Tone::new(CHIME_HERTZ[note], CHIME_DECIBELS, RATE as f64);
        Active { page, position: 0, chime: [tone(0), tone(1)] }
    }
    fn chime_length(&self) -> u64 {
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
/// // One block of 10 milliseconds. The closure gives the next samples of a flow.
/// let zones = router.block(480, |_flow, sample_count| vec![0.5; sample_count]);
/// assert!(zones[0].is_some() && zones[1].is_some());
/// assert!(zones[2].is_none(), "zone 3 has no page");
/// router.release(id);
/// router.block(480, |_flow, sample_count| vec![0.5; sample_count]);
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
    /// the events that nobody took for the log yet
    not_logged: Vec<(u64, Event)>,
    /// samples since the router started
    pub now: u64,
    next: u64,
    /// The block of one page, and the pages that ended in it. Kept from block to block.
    samples: Vec<f64>,
    ended: Vec<u64>,
}

/// Gives the zones of a list of zone numbers (1 … 16) as bits. Why: the API names zones by number.
pub fn bits(zones: &[usize]) -> u16 {
    zones.iter().filter(|zone| (1..=ZONES).contains(zone)).fold(0, |bits, zone| bits | 1 << (zone - 1))
}

/// Gives the zone numbers of bits. Why: GET shows zones by number.
pub fn numbers(bits: u16) -> Vec<usize> {
    (0..ZONES).filter(|zone| bits & (1 << zone) != 0).map(|zone| zone + 1).collect()
}

impl Router {
    /// Queues a page. Gives its identifier. Why: every page waits in the queue first (even priority 1, for one block).
    pub fn request(&mut self, mut page: Page) -> u64 {
        self.next += 1;
        page.id = self.next;
        page.queued = self.now;
        self.queue.push(page);
        self.next
    }

    /// Lets go of a live page's key: it ends (or leaves the queue). Why: a station talks while its key is held.
    pub fn release(&mut self, id: u64) {
        self.queue.retain(|page| page.id != id);
        if let Some(active) = self.active.iter_mut().find(|active| active.page.id == id) {
            active.page.held = false;
        }
    }

    /// Takes a page away, queued or playing. Why: CANCEL on the face.
    pub fn cancel(&mut self, id: u64) {
        self.queue.retain(|page| page.id != id);
        if self.active.iter().any(|active| active.page.id == id) {
            self.active.retain(|active| active.page.id != id);
            self.log(Event::Ended(id));
        }
    }

    /// Tells if an event waits for the log.
    pub fn has_not_logged(&self) -> bool {
        !self.not_logged.is_empty()
    }

    /// Puts the events since the last call, oldest first, into `taken`, for the log. The router goes on with the list that
    /// was in `taken`, emptied, so that its room stays.
    ///
    /// Why a list of its own: `events` keeps its newest 64 only, so its length does not tell what is new.
    pub fn take_not_logged(&mut self, taken: &mut Vec<(u64, Event)>) {
        taken.clear();
        std::mem::swap(&mut self.not_logged, taken);
    }

    fn log(&mut self, event: Event) {
        self.not_logged.push((self.now, event.clone()));
        self.events.push_back((self.now, event));
        while self.events.len() > 64 {
            self.events.pop_front();
        }
    }

    /// The zones that play a page now, as bits. Why: the tallies (zone busy) and the queue.
    pub fn busy(&self) -> u16 {
        self.active.iter().fold(0, |bits, active| bits | active.page.zones)
    }

    /// Gives the priority that zone `zone` (0 …) plays now, if any. Why: the faces colour a busy zone by its priority.
    pub fn zone_priority(&self, zone: usize) -> Option<u8> {
        self.active.iter().find(|active| active.page.zones & (1 << zone) != 0).map(|active| active.page.priority)
    }

    /// The queue's turn: old pages dropped, priority 1 cuts in, then each waiting page that finds its zones free starts.
    ///
    /// Why: called at the start of each block, so a priority-1 page is heard within one block.
    pub fn schedule(&mut self) {
        let now = self.now;
        let mut waiting = 0;
        while waiting < self.queue.len() {
            let page = &self.queue[waiting];
            if now.saturating_sub(page.queued) > page.timeout {
                let gone = self.queue.remove(waiting);
                self.log(Event::TimedOut(gone.id));
            } else {
                waiting += 1;
            }
        }
        // The key has the identifier of the page, so no two are the same.
        self.queue.sort_unstable_by_key(|page| (page.priority, page.queued, page.id));
        // priority 1: the pages in its way go back to the queue, behind those that wait now
        for place in 0..self.queue.len() {
            let Page { id, zones, priority, .. } = self.queue[place];
            if priority != 1 {
                continue;
            }
            let mut index = 0;
            while index < self.active.len() {
                if self.active[index].page.priority > 1 && self.active[index].page.zones & zones != 0 {
                    let cut = self.active.remove(index).page;
                    self.log(Event::Cut(cut.id, id));
                    // a live page whose key is still held waits for the zones again; a message starts again
                    if cut.held || matches!(cut.source, Source::Message(_)) {
                        self.queue.push(Page { queued: now, ..cut });
                    }
                } else {
                    index += 1;
                }
            }
        }
        self.queue.sort_unstable_by_key(|page| (page.priority, page.queued, page.id));
        let mut claimed = 0u16;
        let mut index = 0;
        while index < self.queue.len() {
            let zones = self.queue[index].zones;
            if zones & (self.busy() | claimed) == 0 {
                let page = self.queue.remove(index);
                self.log(Event::Started(page.id));
                self.active.push(Active::new(page));
            } else {
                claimed |= zones;
                index += 1;
            }
        }
    }

    /// Plays `sample_count` samples: each zone's sound (None: no page, the zone is free), after `schedule`.
    /// `read(flow, sample_count)` gives a live page's next samples of its flow (mono).
    ///
    /// Why: the tests read it directly. The engine uses `block_into`, which allocates nothing.
    pub fn block(&mut self, sample_count: usize, mut read: impl FnMut(&str, usize) -> Vec<f64>) -> Vec<Option<Vec<f64>>> {
        let mut blocks = ZoneBlocks::default();
        let fill = |flow: &str, samples: &mut [f64]| {
            let values = read(flow, samples.len());
            for (sample, value) in samples.iter_mut().zip(values) {
                *sample = value;
            }
        };
        self.block_into(sample_count, fill, &mut blocks);
        (0..ZONES).map(|zone| blocks.zone(zone).cloned()).collect()
    }

    /// Does the work of `block` into the buffers of `blocks`. `read(flow, samples)` writes a live page's next samples of its
    /// flow (mono) over the silence in `samples`.
    pub fn block_into(&mut self, sample_count: usize, mut read: impl FnMut(&str, &mut [f64]), blocks: &mut ZoneBlocks) {
        self.schedule();
        blocks.played = 0;
        let Router { active: playing, samples, ended, .. } = self;
        ended.clear();
        for active in playing.iter_mut() {
            samples.clear();
            samples.resize(sample_count, 0.0);
            let chime_length = active.chime_length();
            // the chime, then the source
            let mut filled = 0;
            while filled < sample_count && active.position + (filled as u64) < chime_length {
                let note = ((active.position + filled as u64) / CHIME_NOTE) as usize;
                let end = (filled + (CHIME_NOTE * (note as u64 + 1) - (active.position + filled as u64)) as usize).min(sample_count);
                active.chime[note].fill(&mut samples[filled..end]);
                for (offset, sample) in samples[filled..end].iter_mut().enumerate() {
                    let seconds = ((active.position + (filled + offset) as u64) % CHIME_NOTE) as f64 / RATE as f64;
                    *sample *= (seconds / 0.005).min(1.0) * (-seconds * 5.0).exp();
                }
                filled = end;
            }
            let body = sample_count - filled;
            let at = (active.position + filled as u64).saturating_sub(chime_length);
            let mut done = false;
            if body > 0 {
                match &active.page.source {
                    Source::Live(flow) => {
                        let cap = active.page.length.unwrap_or(LONGEST_LIVE).min(LONGEST_LIVE);
                        let take = (body as u64).min(cap.saturating_sub(at)) as usize;
                        read(flow, &mut samples[filled..]);
                        samples[filled + take..].fill(0.0);
                        done = at + take as u64 >= cap || !active.page.held;
                    }
                    Source::Message(message) => {
                        let from = at as usize;
                        let to = (from + body).min(message.len());
                        for (sample, &value) in samples[filled..].iter_mut().zip(&message[from.min(to)..to]) {
                            *sample = f64::from(value);
                        }
                        done = to >= message.len();
                    }
                }
            } else if !active.page.held && matches!(active.page.source, Source::Live(_)) && active.page.length.is_none() {
                // let go during the chime: no more
                done = true;
            }
            for (offset, sample) in samples.iter_mut().enumerate() {
                let position = active.position + offset as u64;
                if position < FADE_IN {
                    *sample *= position as f64 / FADE_IN as f64;
                }
            }
            active.position += sample_count as u64;
            for zone in (0..ZONES).filter(|zone| active.page.zones & (1 << zone) != 0) {
                blocks.samples[zone].clear();
                blocks.samples[zone].extend_from_slice(samples);
            }
            blocks.played |= active.page.zones;
            if done {
                ended.push(active.page.id);
            }
        }
        for index in 0..self.ended.len() {
            let id = self.ended[index];
            self.active.retain(|active| active.page.id != id);
            self.log(Event::Ended(id));
        }
        self.now += sample_count as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live(name: &str, zones: &[usize], priority: u8, seconds: f64) -> Page {
        let mut page = Page::new(name, Source::Live(name.into()), bits(zones), priority, false);
        page.length = Some((seconds * RATE as f64) as u64);
        page
    }

    #[test]
    fn a_waiting_page_is_not_passed_by_a_lower_one() {
        let mut router = Router::default();
        let first = router.request(live("a", &[1], 3, 1.0));
        router.schedule();
        // b (priority 2) waits for zone 1; c (priority 4) wants zones 1 and 2: it must not start before b
        let second = router.request(live("b", &[1, 2], 2, 0.1));
        let third = router.request(live("c", &[2], 4, 0.1));
        router.schedule();
        assert_eq!(router.active.iter().map(|active| active.page.id).collect::<Vec<_>>(), [first]);
        assert_eq!(router.queue.iter().map(|page| page.id).collect::<Vec<_>>(), [second, third]);
    }

    #[test]
    fn a_page_waits_its_timeout_at_most() {
        let mut router = Router::default();
        router.request(live("a", &[1], 3, 100.0));
        let mut waiting = live("b", &[1], 3, 1.0);
        waiting.timeout = RATE as u64;
        let id = router.request(waiting);
        for _ in 0..150 {
            router.block(480, |_, sample_count| vec![0.0; sample_count]);
        }
        assert!(router.events.iter().any(|(_, event)| *event == Event::TimedOut(id)));
        assert!(router.queue.is_empty());
    }

    #[test]
    fn the_chime_comes_first() {
        let mut router = Router::default();
        let mut page = live("a", &[3], 3, 0.1);
        page.chime = true;
        router.request(page);
        let zones = router.block(4800, |_, sample_count| vec![0.0; sample_count]);
        let zone_three = zones[2].as_ref().unwrap();
        assert!(zone_three.iter().any(|sample| sample.abs() > 0.1), "the chime sounds");
        assert!(zones[0].is_none() && zones[3].is_none());
        assert_eq!(numbers(bits(&[1, 16, 17, 0])), [1, 16]);
    }
}
