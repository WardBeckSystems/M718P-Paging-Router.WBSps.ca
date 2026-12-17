// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The M718P Paging Router (the M718 Talkback Address Module family; DSP Modules Audit 2026-12-13, 2026|59, item 1.7,
//! XTM.WBSps.ca#122; user, 2026-12-13: "use WBS catalogue model numbers", "each deserves its own repo"). The XTM shows
//! it as PLAYOUT ▸ PAGING, beside the venue PA zones.
//!
//! Stadium and arena announcements, a safety call over everything, a pre-announce chime, a recorded message to chosen
//! zones, a queue when two pages arrive at once:
//! - Eight STATIONS: each a source flow (a turret's microphone, any flow), its zones (a GROUP or a list of zones), its
//!   PRIORITY (1 life safety … 4) and its CHIME. TALK held: a live page. Station 8 starts as LIFE SAFETY, priority 1.
//! - GROUPS: named sets of the sixteen zones (ALL to start).
//! - MESSAGES: the files of the messages folder (message.rs), played once to the zones asked for.
//! - The rules (router.rs): one page a zone, priority order, a queue with a timeout, priority 1 cuts in within 10 ms.
//! - The output (engine.rs): one mono flow a zone, `wbs-paging-zone-<n>`, the talkback of the venue PA zone n; a free
//!   zone passes on its intercom key. IS-07 tallies `paging/zone<n>/busy`.
//!
//! API:
//! - GET  /api/paging: {zones: [{n, flow, busy, priority, page}], active: [page], queue: [page], stations: [{n, name,
//!   src, zones, group, priority, chime, talk, page}], groups: [{name, zones}], messages: [name], events: [{t, what}],
//!   timeout_s}. A page: {id, name, zones, priority, chime, kind: live|message, waited_s, played_s}.
//! - POST /api/paging {station: n, talk: true|false}: a live page while held.
//! - POST /api/paging {station: n, set: {name?, src?, zones?: [n], group?, priority?, chime?}}
//! - POST /api/paging {page: {src?: flow | message?: name, zones?: [n] | group?, priority?, chime?, seconds?}}: gives
//!   {id}. A live page of `seconds`, or a message once.
//! - POST /api/paging {release: id} | {cancel: id} | {clear: true}
//! - POST /api/paging {group: {name, zones: [n]}} | {group_remove: name}
//! - POST /api/paging {timeout_s: 5 … 300}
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
    /// its microphone: a flow id (or flow#n)
    pub src: String,
    /// its zones: a group's name, else the list
    pub group: String,
    pub zones: u16,
    pub priority: u8,
    pub chime: bool,
    /// the page its TALK holds now
    pub page: Option<u64>,
}

impl Station {
    /// Station `n` (0 …) as it starts: STN n, all zones, priority 3, chime; station 8 LIFE SAFETY at priority 1.
    /// Why: a fresh Tap pages at once, and one station is the safety call.
    fn new(n: usize) -> Station {
        let safety = n == STATIONS - 1;
        Station { name: if safety { "SAFETY".into() } else { format!("STN {}", n + 1) }, src: String::new(), group: "ALL".into(), zones: u16::MAX, priority: if safety { 1 } else { 3 }, chime: true, page: None }
    }
}

/// The paging router's state: the router, the stations, the groups.
pub struct Paging {
    pub router: Router,
    pub stations: Vec<Station>,
    pub groups: Vec<(String, u16)>,
    pub timeout_s: f64,
}

impl Paging {
    fn new() -> Paging {
        Paging { router: Router::default(), stations: (0..STATIONS).map(Station::new).collect(), groups: vec![("ALL".into(), u16::MAX)], timeout_s: router::TIMEOUT_S }
    }
    /// Gives the zones of a group, if it exists. Why: a station or a page names a group.
    fn group(&self, name: &str) -> Option<u16> {
        self.groups.iter().find(|g| g.0.eq_ignore_ascii_case(name)).map(|g| g.1)
    }
}

/// Gives the one state (paging.json read on the first call). Why: the API, the thread and the devices share it.
fn state() -> &'static Mutex<Paging> {
    static S: OnceLock<Mutex<Paging>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(store::load()))
}
/// Locks the state; a poisoned lock still gives it. Why: a panic in one thread must not stop paging.
fn lock() -> MutexGuard<'static, Paging> {
    state().lock().unwrap_or_else(|e| e.into_inner())
}

/// Gives the flow of zone `k` (0 …): wbs-paging-zone-<n>. Why: the venue zones take it as their talkback.
pub fn zone_flow(k: usize) -> String {
    format!("wbs-paging-zone-{}", k + 1)
}

static STARTED: AtomicBool = AtomicBool::new(false);

/// Starts the thread once. Why: the host may call start more than once.
pub fn start() {
    if !STARTED.swap(true, Ordering::SeqCst) {
        let _ = std::thread::Builder::new().name("paging".into()).spawn(engine::run);
    }
}

/// Gives a page as JSON. Why: GET shows the queue and the pages that play alike.
fn page_json(p: &Page, now: u64, played: Option<u64>) -> Value {
    json!({"id": p.id, "name": p.name, "zones": numbers(p.zones), "priority": p.priority, "chime": p.chime,
           "kind": match p.src { Source::Live(_) => "live", Source::Message(_) => "message" },
           "waited_s": ((now.saturating_sub(p.queued)) as f64 / RATE as f64 * 10.0).round() / 10.0,
           "played_s": played.map(|s| (s as f64 / RATE as f64 * 10.0).round() / 10.0)})
}

/// GET /api/paging. Why: the faces, the tallies' readers and the tests read it.
pub fn status() -> Value {
    let s = lock();
    let r = &s.router;
    let zones: Vec<Value> = (0..ZONES)
        .map(|k| json!({"n": k + 1, "flow": zone_flow(k), "busy": r.busy() & (1 << k) != 0, "priority": r.zone_priority(k),
                        "page": r.active.iter().find(|a| a.page.zones & (1 << k) != 0).map(|a| a.page.id)}))
        .collect();
    json!({
        "zones": zones,
        "active": r.active.iter().map(|a| page_json(&a.page, r.now, Some(a.pos))).collect::<Vec<_>>(),
        "queue": r.queue.iter().map(|p| page_json(p, r.now, None)).collect::<Vec<_>>(),
        "stations": s.stations.iter().enumerate().map(|(i, st)| json!({"n": i + 1, "name": st.name, "src": st.src, "group": st.group,
            "zones": numbers(st.zones), "priority": st.priority, "chime": st.chime, "talk": st.page.is_some(), "page": st.page})).collect::<Vec<_>>(),
        "groups": s.groups.iter().map(|(n, z)| json!({"name": n, "zones": numbers(*z)})).collect::<Vec<_>>(),
        "messages": message::list(),
        "events": r.events.iter().rev().take(16).map(|(t, e)| json!({"t": (*t as f64 / RATE as f64 * 10.0).round() / 10.0, "what": format!("{e:?}")})).collect::<Vec<_>>(),
        "timeout_s": s.timeout_s,
    })
}

/// Reads zones from `d`: `group` (a name) or `zones` ([n]). Why: a station and a page name their zones the same way.
fn zones_of(s: &Paging, d: &Map<String, Value>) -> Result<Option<(String, u16)>, String> {
    if let Some(g) = d.get("group").and_then(Value::as_str) {
        return s.group(g).map(|z| Some((g.to_uppercase(), z))).ok_or(format!("no group '{g}'"));
    }
    if let Some(a) = d.get("zones").and_then(Value::as_array) {
        let z: Vec<usize> = a.iter().filter_map(Value::as_u64).map(|n| n as usize).collect();
        let b = bits(&z);
        return if b == 0 { Err("zones: 1 … 16".into()) } else { Ok(Some((String::new(), b))) };
    }
    Ok(None)
}

/// Reads a priority 1 … 4. Why: every page and station has one.
fn priority(v: &Value) -> Result<u8, String> {
    v.as_u64().filter(|p| (1..=4).contains(p)).map(|p| p as u8).ok_or_else(|| "priority: 1 (life safety) … 4".into())
}

/// POST /api/paging (the grammar above). Gives GET's reply, or {id} for a page.
pub fn post(d: &Map<String, Value>) -> Result<Value, String> {
    let mut s = lock();
    let timeout = (s.timeout_s * RATE as f64) as u64;
    if let Some(n) = d.get("station").and_then(Value::as_u64) {
        let k = (n as usize).checked_sub(1).filter(|k| *k < STATIONS).ok_or("station: 1 … 8")?;
        if let Some(Value::Object(set)) = d.get("set") {
            let z = zones_of(&s, set)?;
            let pr = set.get("priority").map(priority).transpose()?;
            let st = &mut s.stations[k];
            if let Some(v) = set.get("name").and_then(Value::as_str) {
                st.name = v.trim().to_uppercase().chars().take(8).collect();
            }
            if let Some(v) = set.get("src").and_then(Value::as_str) {
                st.src = v.to_string();
            }
            if let Some((g, b)) = z {
                (st.group, st.zones) = (g, b);
            }
            if let Some(p) = pr {
                st.priority = p;
            }
            if let Some(c) = set.get("chime").and_then(Value::as_bool) {
                st.chime = c;
            }
            drop(s);
            store::save();
            return Ok(status());
        }
        if let Some(talk) = d.get("talk").and_then(Value::as_bool) {
            let st = s.stations[k].clone();
            if talk && st.page.is_none() {
                if st.src.is_empty() {
                    return Err(format!("station {n} has no microphone (set its src)"));
                }
                let mut p = Page::new(&st.name, Source::Live(st.src.clone()), st.zones, st.priority, st.chime);
                p.timeout = timeout;
                let id = s.router.request(p);
                s.stations[k].page = Some(id);
            } else if !talk {
                if let Some(id) = s.stations[k].page.take() {
                    s.router.release(id);
                }
            }
            drop(s);
            return Ok(status());
        }
        return Err("station: give talk or set".into());
    }
    if let Some(Value::Object(p)) = d.get("page") {
        let (_, z) = zones_of(&s, p)?.ok_or("page: zones or group")?;
        let pr = p.get("priority").map(priority).transpose()?.unwrap_or(3);
        let chime = p.get("chime").and_then(Value::as_bool).unwrap_or(true);
        let mut page = if let Some(m) = p.get("message").and_then(Value::as_str) {
            let audio = message::load(m, RATE)?;
            Page::new(m, Source::Message(Arc::new(audio)), z, pr, chime)
        } else if let Some(f) = p.get("src").and_then(Value::as_str).filter(|f| !f.is_empty()) {
            let secs = p.get("seconds").and_then(Value::as_f64).filter(|x| (0.1..=120.0).contains(x)).ok_or("a live page: seconds 0.1 … 120")?;
            let mut pg = Page::new(f, Source::Live(f.into()), z, pr, chime);
            pg.length = Some((secs * RATE as f64) as u64);
            pg
        } else {
            return Err("page: src (a flow) or message".into());
        };
        page.timeout = timeout;
        let id = s.router.request(page);
        return Ok(json!({"id": id}));
    }
    if let Some(id) = d.get("release").and_then(Value::as_u64) {
        s.router.release(id);
        s.stations.iter_mut().filter(|st| st.page == Some(id)).for_each(|st| st.page = None);
        drop(s);
        return Ok(status());
    }
    if let Some(id) = d.get("cancel").and_then(Value::as_u64) {
        s.router.cancel(id);
        s.stations.iter_mut().filter(|st| st.page == Some(id)).for_each(|st| st.page = None);
        drop(s);
        return Ok(status());
    }
    if d.get("clear").and_then(Value::as_bool) == Some(true) {
        let ids: Vec<u64> = s.router.active.iter().map(|a| a.page.id).chain(s.router.queue.iter().map(|p| p.id)).collect();
        for id in ids {
            s.router.cancel(id);
        }
        s.stations.iter_mut().for_each(|st| st.page = None);
        drop(s);
        return Ok(status());
    }
    if let Some(Value::Object(g)) = d.get("group") {
        let name = g.get("name").and_then(Value::as_str).map(|n| n.trim().to_uppercase()).filter(|n| !n.is_empty()).ok_or("group: name")?;
        let z: Vec<usize> = g.get("zones").and_then(Value::as_array).ok_or("group: zones")?.iter().filter_map(Value::as_u64).map(|n| n as usize).collect();
        let b = bits(&z);
        if b == 0 {
            return Err("group: zones 1 … 16".into());
        }
        match s.groups.iter_mut().find(|x| x.0 == name) {
            Some(x) => x.1 = b,
            None => s.groups.push((name, b)),
        }
        drop(s);
        store::save();
        return Ok(status());
    }
    if let Some(name) = d.get("group_remove").and_then(Value::as_str) {
        if name.eq_ignore_ascii_case("ALL") {
            return Err("ALL stays".into());
        }
        s.groups.retain(|g| !g.0.eq_ignore_ascii_case(name));
        drop(s);
        store::save();
        return Ok(status());
    }
    if let Some(t) = d.get("timeout_s").and_then(Value::as_f64) {
        s.timeout_s = t.clamp(5.0, 300.0);
        drop(s);
        store::save();
        return Ok(status());
    }
    Err("give station, page, release, cancel, clear, group, group_remove or timeout_s".into())
}

/// The devices: the router (its zone flows) and each station. Why: the Tap's device list and the signal map.
pub fn devices() -> Vec<wbs_plugin::Device> {
    let s = lock();
    let mut v = vec![wbs_plugin::Device {
        id: "paging".into(),
        label: "M718P PAGING ROUTER".into(),
        kind: "paging-router".into(),
        on: !s.router.active.is_empty(),
        writes: (0..ZONES).map(zone_flow).collect(),
        reads: (0..ZONES).map(|k| format!("wbs-coms-zone{}", k + 1)).collect(),
        endpoints: vec!["/api/paging".into()],
        ..Default::default()
    }];
    v.extend(s.stations.iter().enumerate().map(|(i, st)| wbs_plugin::Device {
        id: format!("paging-station-{}", i + 1),
        label: format!("PAGE {} {}", i + 1, st.name),
        kind: "page-station".into(),
        on: st.page.is_some(),
        reads: if st.src.is_empty() { vec![] } else { vec![st.src.clone()] },
        // only while it pages: the zones are the router's, a station borrows them (its board's OUT meter)
        writes: if st.page.is_some() { numbers(st.zones).into_iter().map(|z| zone_flow(z - 1)).collect() } else { vec![] },
        endpoints: vec![format!("/api/paging#station{}", i + 1)],
        extra: json!({"priority": st.priority, "zones": numbers(st.zones)}),
    }));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stations_groups_and_pages_by_the_api() {
        let o = |v: Value| v.as_object().unwrap().clone();
        post(&o(json!({"group": {"name": "bowl", "zones": [1, 2, 3]}}))).unwrap();
        post(&o(json!({"station": 2, "set": {"src": "wbs-gen-1k", "group": "BOWL", "priority": 2, "name": "pa desk"}}))).unwrap();
        let st = status();
        assert_eq!(st["stations"][1]["zones"], json!([1, 2, 3]));
        assert_eq!(st["stations"][1]["name"], "PA DESK");
        assert_eq!(st["stations"][7]["priority"], 1);
        post(&o(json!({"station": 2, "talk": true}))).unwrap();
        assert_eq!(status()["queue"][0]["priority"], 2);
        assert_eq!(devices()[2].writes, ["wbs-paging-zone-1", "wbs-paging-zone-2", "wbs-paging-zone-3"]);
        assert!(devices()[1].writes.is_empty(), "no page: no zone");
        post(&o(json!({"station": 2, "talk": false}))).unwrap();
        assert!(status()["queue"].as_array().unwrap().is_empty());
        assert!(post(&o(json!({"page": {"src": "x", "zones": [1]}}))).is_err(), "a live page needs seconds");
        assert!(post(&o(json!({"page": {"src": "x", "zones": [1], "seconds": 1, "priority": 5}}))).is_err());
        assert!(post(&o(json!({"station": 1, "talk": true}))).is_err(), "no microphone yet");
        assert!(post(&o(json!({"group_remove": "all"}))).is_err());
    }
}
