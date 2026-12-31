// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The M718P Paging Router (the M718 Talkback Address Module family; DSP (Digital Signal Processing) Modules Audit
//! 2026-12-13, 2026|59, item 1.7, XTM.WBSps.ca#122; user, 2026-12-13: "use WBS catalogue model numbers", each in its own
//! repository). The XTM (Ward-Beck XTM console) shows it as PLAYOUT ▸ PAGING, beside the venue PA (public address)
//! zones.
//!
//! Stadium and arena announcements, a safety call over everything, a pre-announce chime, a recorded message to chosen
//! zones, a queue when two pages arrive at once:
//! - Eight STATIONS: each a source flow (a turret's microphone, any flow), its zones (a GROUP or a list of zones), its
//!   PRIORITY (1 life safety … 4) and its CHIME. TALK held: a live page. Station 8 starts as LIFE SAFETY, priority 1.
//! - GROUPS: named sets of the sixteen zones (ALL to start).
//! - MESSAGES: the files of the messages folder (message.rs), played once to the zones asked for.
//! - The rules (router.rs): one page a zone, priority order, a queue with a timeout, priority 1 cuts in within 10
//!   milliseconds.
//! - The output (engine.rs): one mono flow a zone, `wbs-paging-zone-<n>`, the talkback of the venue PA zone n; a free
//!   zone passes on its intercom key. IS-07 tallies `paging/zone<n>/busy`.
//!
//! API (Application Programming Interface), the keys as on the wire (`src` a source flow, `timeout_s`, `waited_s` and
//! `played_s` in seconds, `t` a time in seconds):
//! - GET  /api/paging: {zones: [{n, flow, busy, priority, page}], active: [page], queue: [page], stations: [{n, name,
//!   "src", zones, group, priority, chime, talk, page}], groups: [{name, zones}], messages: [name], events: [{"t", what}],
//!   "timeout_s"}. A page: {id, name, zones, priority, chime, kind: live|message, "waited_s", "played_s"}.
//! - POST /api/paging {station: n, talk: true|false}: a live page while held.
//! - POST /api/paging {station: n, set: {name?, "src"?, zones?: [n], group?, priority?, chime?}}
//! - POST /api/paging {page: {"src"?: flow | message?: name, zones?: [n] | group?, priority?, chime?, seconds?}}: gives
//!   {id}. A live page of `seconds`, or a message once.
//! - POST /api/paging {release: id} | {cancel: id} | {clear: true}
//! - POST /api/paging {group: {name, zones: [n]}} | {group_remove: name}
//! - POST /api/paging {"timeout_s": 5 … 300}
//!
//! Files: router.rs (the rules), engine.rs (the thread), message.rs (the messages), store.rs (paging.json),
//! plugin.rs (the Tap host).

mod engine;
pub mod message;
mod plugin;
pub mod router;
mod store;
pub use plugin::plug;

use router::{bits, numbers, Page, Router, Source, RATE, ZONES};
use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// The number of stations. Why: eight page stations (the turrets and any flows), a rack with its zone modules.
pub const STATIONS: usize = 8;

/// One page station.
#[derive(Clone)]
pub struct Station {
    pub name: String,
    /// its microphone: a flow identifier (or flow#n)
    pub source: String,
    /// its zones: a group's name, else the list
    pub group: String,
    pub zones: u16,
    pub priority: u8,
    pub chime: bool,
    /// the page its TALK holds now
    pub page: Option<u64>,
}

impl Station {
    /// Station `index` (0 …) as it starts: named for its number, all zones, priority 3, chime; station 8 LIFE SAFETY at priority 1.
    /// Why: a fresh Tap pages at once, and one station is the safety call.
    fn new(index: usize) -> Station {
        let safety = index == STATIONS - 1;
        Station { name: if safety { "SAFETY".into() } else { format!("STN {}", index + 1) }, source: String::new(), group: "ALL".into(), zones: u16::MAX, priority: if safety { 1 } else { 3 }, chime: true, page: None }
    }
}

/// The paging router's state: the router, the stations, the groups.
pub struct Paging {
    pub router: Router,
    pub stations: Vec<Station>,
    pub groups: Vec<(String, u16)>,
    pub timeout_seconds: f64,
}

impl Paging {
    fn new() -> Paging {
        Paging { router: Router::default(), stations: (0..STATIONS).map(Station::new).collect(), groups: vec![("ALL".into(), u16::MAX)], timeout_seconds: router::TIMEOUT_SECONDS }
    }
    /// Gives the zones of a group, if it exists. Why: a station or a page names a group.
    fn group(&self, name: &str) -> Option<u16> {
        self.groups.iter().find(|group| group.0.eq_ignore_ascii_case(name)).map(|group| group.1)
    }
}

/// Gives the one state (paging.json read on the first call). Why: the API, the thread and the devices share it.
fn state() -> &'static Mutex<Paging> {
    static STATE: OnceLock<Mutex<Paging>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(store::load()))
}
/// Locks the state; a poisoned lock still gives it. Why: a panic in one thread must not stop paging.
fn lock() -> MutexGuard<'static, Paging> {
    state().lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Gives the flow of zone `zone` (0 …): wbs-paging-zone-<n>. Why: the venue zones take it as their talkback.
pub fn zone_flow(zone: usize) -> String {
    format!("wbs-paging-zone-{}", zone + 1)
}

/// Keeps the tests that use the one state apart. Why: they run beside each other in one program.
#[cfg(test)]
fn state_in_use() -> MutexGuard<'static, ()> {
    static ALONE: Mutex<()> = Mutex::new(());
    ALONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

static STARTED: AtomicBool = AtomicBool::new(false);

/// Starts the thread once. Why: the host may call start more than once.
pub fn start() {
    if !STARTED.swap(true, Ordering::SeqCst) {
        let _ = std::thread::Builder::new().name("paging".into()).spawn(engine::run);
    }
}

/// Gives a page as JSON (JavaScript Object Notation). Why: GET shows the queue and the pages that play alike.
fn page_json(page: &Page, now: u64, played: Option<u64>) -> Value {
    json!({"id": page.id, "name": page.name, "zones": numbers(page.zones), "priority": page.priority, "chime": page.chime,
           "kind": match page.source { Source::Live(_) => "live", Source::Message(_) => "message" },
           "waited_s": ((now.saturating_sub(page.queued)) as f64 / RATE as f64 * 10.0).round() / 10.0,
           "played_s": played.map(|samples| (samples as f64 / RATE as f64 * 10.0).round() / 10.0)})
}

/// What a GET tells of the router and the stations.
struct Snapshot {
    stations: Vec<Station>,
    groups: Vec<(String, u16)>,
    timeout_seconds: f64,
    /// The pages that play, each with the samples it has played, and the pages that wait.
    active: Vec<(Page, u64)>,
    queue: Vec<Page>,
    /// The newest events, the last one first.
    events: Vec<(u64, router::Event)>,
    now: u64,
    busy: u16,
    zone_priorities: [Option<u8>; ZONES],
}

impl Snapshot {
    /// Why a copy: the audio thread waits for the lock of `paging`, so it is held for the copy only.
    fn of(paging: &Paging) -> Snapshot {
        let router = &paging.router;
        Snapshot {
            stations: paging.stations.clone(),
            groups: paging.groups.clone(),
            timeout_seconds: paging.timeout_seconds,
            active: router.active.iter().map(|active| (active.page.clone(), active.position)).collect(),
            queue: router.queue.clone(),
            events: router.events.iter().rev().take(16).cloned().collect(),
            now: router.now,
            busy: router.busy(),
            zone_priorities: std::array::from_fn(|zone| router.zone_priority(zone)),
        }
    }
}

/// GET /api/paging. Why: the faces, the tallies' readers and the tests read it.
pub fn status() -> Value {
    // Read before the lock is taken: it looks at the disk.
    let messages = message::list();
    let copy = Snapshot::of(&lock());
    let zones: Vec<Value> = (0..ZONES)
        .map(|zone| json!({"n": zone + 1, "flow": zone_flow(zone), "busy": copy.busy & (1 << zone) != 0, "priority": copy.zone_priorities[zone],
                        "page": copy.active.iter().find(|(page, _)| page.zones & (1 << zone) != 0).map(|(page, _)| page.id)}))
        .collect();
    json!({
        "zones": zones,
        "active": copy.active.iter().map(|(page, position)| page_json(page, copy.now, Some(*position))).collect::<Vec<_>>(),
        "queue": copy.queue.iter().map(|page| page_json(page, copy.now, None)).collect::<Vec<_>>(),
        "stations": copy.stations.iter().enumerate().map(|(index, station)| json!({"n": index + 1, "name": station.name, "src": station.source, "group": station.group,
            "zones": numbers(station.zones), "priority": station.priority, "chime": station.chime, "talk": station.page.is_some(), "page": station.page})).collect::<Vec<_>>(),
        "groups": copy.groups.iter().map(|(name, zones)| json!({"name": name, "zones": numbers(*zones)})).collect::<Vec<_>>(),
        "messages": messages,
        "events": copy.events.iter().map(|(time, event)| json!({"t": (*time as f64 / RATE as f64 * 10.0).round() / 10.0, "what": format!("{event:?}")})).collect::<Vec<_>>(),
        "timeout_s": copy.timeout_seconds,
    })
}

/// Reads zones from `body`: `group` (a name) or `zones` ([n]). Why: a station and a page name their zones the same way.
fn zones_of(paging: &Paging, body: &Map<String, Value>) -> Result<Option<(String, u16)>, String> {
    if let Some(group) = body.get("group").and_then(Value::as_str) {
        return paging.group(group).map(|zones| Some((group.to_uppercase(), zones))).ok_or(format!("no group '{group}'"));
    }
    if let Some(numbers) = body.get("zones").and_then(Value::as_array) {
        let zones: Vec<usize> = numbers.iter().filter_map(Value::as_u64).map(|number| number as usize).collect();
        let zone_bits = bits(&zones);
        return if zone_bits == 0 { Err("zones: 1 … 16".into()) } else { Ok(Some((String::new(), zone_bits))) };
    }
    Ok(None)
}

/// Reads a priority 1 … 4. Why: every page and station has one.
fn priority(value: &Value) -> Result<u8, String> {
    value.as_u64().filter(|priority| (1..=4).contains(priority)).map(|priority| priority as u8).ok_or_else(|| "priority: 1 (life safety) … 4".into())
}

/// The most pages that wait. Why: each page with a message holds its audio in memory until it played.
const MOST_WAITING: usize = 64;

/// POST /api/paging (the grammar above). Gives GET's reply, or {id} for a page.
pub fn post(body: &Map<String, Value>) -> Result<Value, String> {
    // Decoded before the lock: the engine takes the same lock each 10 milliseconds, and a long message held up the pages
    // that play, also a life safety page.
    let mut message = body.get("page").and_then(|page| page["message"].as_str()).map(|name| message::load(name, RATE)).transpose()?;
    let mut paging = lock();
    let timeout = (paging.timeout_seconds * RATE as f64) as u64;
    if let Some(number) = body.get("station").and_then(Value::as_u64) {
        let index = (number as usize).checked_sub(1).filter(|index| *index < STATIONS).ok_or("station: 1 … 8")?;
        if let Some(Value::Object(set)) = body.get("set") {
            let zones = zones_of(&paging, set)?;
            let new_priority = set.get("priority").map(priority).transpose()?;
            let station = &mut paging.stations[index];
            if let Some(name) = set.get("name").and_then(Value::as_str) {
                station.name = name.trim().to_uppercase().chars().take(8).collect();
            }
            if let Some(source) = set.get("src").and_then(Value::as_str) {
                station.source = source.to_string();
            }
            if let Some((group, zone_bits)) = zones {
                (station.group, station.zones) = (group, zone_bits);
            }
            if let Some(new_priority) = new_priority {
                station.priority = new_priority;
            }
            if let Some(chime) = set.get("chime").and_then(Value::as_bool) {
                station.chime = chime;
            }
            drop(paging);
            store::save();
            return Ok(status());
        }
        if let Some(talk) = body.get("talk").and_then(Value::as_bool) {
            let station = paging.stations[index].clone();
            if talk && station.page.is_none() {
                if station.source.is_empty() {
                    return Err(format!("station {number} has no microphone (set its src)"));
                }
                let mut page = Page::new(&station.name, Source::Live(station.source.clone()), station.zones, station.priority, station.chime);
                page.timeout = timeout;
                let id = paging.router.request(page);
                paging.stations[index].page = Some(id);
            } else if !talk {
                if let Some(id) = paging.stations[index].page.take() {
                    paging.router.release(id);
                }
            }
            drop(paging);
            return Ok(status());
        }
        return Err("station: give talk or set".into());
    }
    if let Some(Value::Object(asked)) = body.get("page") {
        let (_, zones) = zones_of(&paging, asked)?.ok_or("page: zones or group")?;
        let page_priority = asked.get("priority").map(priority).transpose()?.unwrap_or(3);
        let chime = asked.get("chime").and_then(Value::as_bool).unwrap_or(true);
        let mut page = if let Some(message_name) = asked.get("message").and_then(Value::as_str) {
            let audio = message.take().ok_or("page: no message")?;
            Page::new(message_name, Source::Message(Arc::new(audio)), zones, page_priority, chime)
        } else if let Some(flow) = asked.get("src").and_then(Value::as_str).filter(|flow| !flow.is_empty()) {
            let seconds = asked.get("seconds").and_then(Value::as_f64).filter(|seconds| (0.1..=120.0).contains(seconds)).ok_or("a live page: seconds 0.1 … 120")?;
            let mut live = Page::new(flow, Source::Live(flow.into()), zones, page_priority, chime);
            live.length = Some((seconds * RATE as f64) as u64);
            live
        } else {
            return Err("page: src (a flow) or message".into());
        };
        page.timeout = timeout;
        // A priority 1 page always gets in: it must not wait for the others to go.
        if paging.router.queue.len() >= MOST_WAITING && page_priority > 1 {
            return Err(format!("{MOST_WAITING} pages wait already"));
        }
        let id = paging.router.request(page);
        return Ok(json!({"id": id}));
    }
    if let Some(id) = body.get("release").and_then(Value::as_u64) {
        paging.router.release(id);
        paging.stations.iter_mut().filter(|station| station.page == Some(id)).for_each(|station| station.page = None);
        drop(paging);
        return Ok(status());
    }
    if let Some(id) = body.get("cancel").and_then(Value::as_u64) {
        paging.router.cancel(id);
        paging.stations.iter_mut().filter(|station| station.page == Some(id)).for_each(|station| station.page = None);
        drop(paging);
        return Ok(status());
    }
    if body.get("clear").and_then(Value::as_bool) == Some(true) {
        let ids: Vec<u64> = paging.router.active.iter().map(|active| active.page.id).chain(paging.router.queue.iter().map(|page| page.id)).collect();
        for id in ids {
            paging.router.cancel(id);
        }
        paging.stations.iter_mut().for_each(|station| station.page = None);
        drop(paging);
        return Ok(status());
    }
    if let Some(Value::Object(group)) = body.get("group") {
        let name = group.get("name").and_then(Value::as_str).map(|name| name.trim().to_uppercase()).filter(|name| !name.is_empty()).ok_or("group: name")?;
        let zones: Vec<usize> = group.get("zones").and_then(Value::as_array).ok_or("group: zones")?.iter().filter_map(Value::as_u64).map(|number| number as usize).collect();
        let zone_bits = bits(&zones);
        if zone_bits == 0 {
            return Err("group: zones 1 … 16".into());
        }
        match paging.groups.iter_mut().find(|existing| existing.0 == name) {
            Some(existing) => existing.1 = zone_bits,
            None => paging.groups.push((name, zone_bits)),
        }
        drop(paging);
        store::save();
        return Ok(status());
    }
    if let Some(name) = body.get("group_remove").and_then(Value::as_str) {
        if name.eq_ignore_ascii_case("ALL") {
            return Err("ALL stays".into());
        }
        paging.groups.retain(|group| !group.0.eq_ignore_ascii_case(name));
        drop(paging);
        store::save();
        return Ok(status());
    }
    if let Some(seconds) = body.get("timeout_s").and_then(Value::as_f64) {
        paging.timeout_seconds = seconds.clamp(5.0, 300.0);
        drop(paging);
        store::save();
        return Ok(status());
    }
    Err("give station, page, release, cancel, clear, group, group_remove or timeout_s".into())
}

/// The devices: the router (its zone flows) and each station. Why: the Tap's device list and the signal map.
pub fn devices() -> Vec<wbs_plugin::Device> {
    // The audio thread waits for this lock: it is held for the copy only.
    let (stations, is_active) = {
        let paging = lock();
        (paging.stations.clone(), !paging.router.active.is_empty())
    };
    let mut devices = vec![wbs_plugin::Device {
        id: "paging".into(),
        label: "M718P PAGING ROUTER".into(),
        kind: "paging-router".into(),
        on: is_active,
        writes: (0..ZONES).map(zone_flow).collect(),
        reads: (0..ZONES).map(|zone| format!("wbs-coms-zone{}", zone + 1)).collect(),
        endpoints: vec!["/api/paging".into()],
        ..Default::default()
    }];
    devices.extend(stations.iter().enumerate().map(|(index, station)| wbs_plugin::Device {
        id: format!("paging-station-{}", index + 1),
        label: format!("PAGE {} {}", index + 1, station.name),
        kind: "page-station".into(),
        on: station.page.is_some(),
        reads: if station.source.is_empty() { vec![] } else { vec![station.source.clone()] },
        // only while it pages: the zones are the router's, a station borrows them (its board's OUT meter)
        writes: if station.page.is_some() { numbers(station.zones).into_iter().map(|zone| zone_flow(zone - 1)).collect() } else { vec![] },
        endpoints: vec![format!("/api/paging#station{}", index + 1)],
        // `input_places`: one input place, listed also while nothing is connected (XTM (Ward-Beck XTM console) issue 260)
        extra: json!({"input_places": 1, "priority": station.priority, "zones": numbers(station.zones)}),
    }));
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stations_groups_and_pages_by_the_api() {
        let _alone = state_in_use();
        let object = |value: Value| value.as_object().unwrap().clone();
        post(&object(json!({"group": {"name": "bowl", "zones": [1, 2, 3]}}))).unwrap();
        post(&object(json!({"station": 2, "set": {"src": "wbs-gen-1k", "group": "BOWL", "priority": 2, "name": "pa desk"}}))).unwrap();
        let current = status();
        assert_eq!(current["stations"][1]["zones"], json!([1, 2, 3]));
        assert_eq!(current["stations"][1]["name"], "PA DESK");
        assert_eq!(current["stations"][7]["priority"], 1);
        post(&object(json!({"station": 2, "talk": true}))).unwrap();
        assert_eq!(status()["queue"][0]["priority"], 2);
        assert_eq!(devices()[2].writes, ["wbs-paging-zone-1", "wbs-paging-zone-2", "wbs-paging-zone-3"]);
        assert!(devices()[1].writes.is_empty(), "no page: no zone");
        post(&object(json!({"station": 2, "talk": false}))).unwrap();
        assert!(status()["queue"].as_array().unwrap().is_empty());
        assert!(post(&object(json!({"page": {"src": "x", "zones": [1]}}))).is_err(), "a live page needs seconds");
        assert!(post(&object(json!({"page": {"src": "x", "zones": [1], "seconds": 1, "priority": 5}}))).is_err());
        assert!(post(&object(json!({"station": 1, "talk": true}))).is_err(), "no microphone yet");
        assert!(post(&object(json!({"group_remove": "all"}))).is_err());
        // The queue has an end, and a life safety page still gets in.
        let ask = |priority: u8| post(&object(json!({"page": {"src": "x", "zones": [9], "seconds": 1, "priority": priority}})));
        let taken = (0..MOST_WAITING + 5).filter(|_| ask(3).is_ok()).count();
        assert!(taken <= MOST_WAITING && ask(2).is_err(), "{taken}");
        assert!(ask(1).is_ok());
        lock().router.queue.clear();
    }
}
