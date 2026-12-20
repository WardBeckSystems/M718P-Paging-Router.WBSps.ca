// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The paging router's plugin for the Tap host: the route /api/paging, the devices, the parameters and the signal path
//! of the sixteen zone flows.
//!
//! Why a separate file: the connection to the host is one job, apart from the router. The host calls `plug`.

use wbs_plugin::reply::loads_obj;
use wbs_plugin::{json_reply, Plugin, RouteResult};

/// The paging router's plugin. Why: the host finds the routes, the devices and the start through `Plugin`.
struct PagingPlugin;

impl Plugin for PagingPlugin {
    wbs_plugin::endpoints!();
    fn name(&self) -> &'static str {
        "paging"
    }
    fn devices(&self) -> Vec<wbs_plugin::Device> {
        crate::devices()
    }
    fn start(&self) {
        crate::start();
    }
    fn get(&self, path: &str, _query: &str) -> Option<RouteResult> {
        (path == "/api/paging").then(|| Ok(json_reply(&crate::status())))
    }
    fn post(&self, path: &str, body: &str) -> Option<RouteResult> {
        (path == "/api/paging").then(|| loads_obj(body).and_then(|d| crate::post(&d)).map(|v| json_reply(&v)))
    }
}

/// The application, as it declares itself (wbs_plugin::shape). Why: the paging zones are its flows.
static APP: wbs_plugin::shape::App = wbs_plugin::shape::App { name: "PAGING", model: "M718P", domain: wbs_plugin::shape::Domain::Intercom, flows: &["wbs-paging-zone-"] };

/// Registers the plugin, the signal path and the parameters. Why: without it /api/paging and the zone flows do not exist.
pub fn plug() {
    wbs_plugin::register(&PagingPlugin);
    wbs_plugin::path::provide(hop);
    wbs_plugin::shape::declare(&APP);
    wbs_plugin::params::declare(params());
}

/// Gives the signal-path step of a zone flow (None for other flows). Why: the signal map shows what feeds a PA zone.
fn hop(flow: &str) -> Option<wbs_plugin::path::Hop> {
    let k = (0..crate::router::ZONES).find(|k| crate::zone_flow(*k) == flow)?;
    Some(hop_of(&crate::lock().router, k))
}

/// Gives the hop of zone `k` (0 …) from `router`: the live page that plays on the zone now is its input, and its step
/// names it. Why: the SDP path (a=x-wbs-path) must change when a page starts on the zone and when it ends.
fn hop_of(router: &crate::router::Router, k: usize) -> wbs_plugin::path::Hop {
    let mut h = wbs_plugin::path::Hop::new();
    let mut now = Vec::new();
    for a in router.active.iter().filter(|a| a.page.zones & (1 << k) != 0) {
        if let crate::router::Source::Live(f) = &a.page.src {
            h = h.flow(f.clone());
        }
        now.push(format!("{} (priority {})", a.page.name, a.page.priority));
    }
    let now = if now.is_empty() { "no page now".to_string() } else { format!("now {}", now.join(", ")) };
    h.step(format!(
        "M718P PAGING ZONE {}: the pages to zone {} by priority, a chime first; no page: COMS ZONE{} (wbs-coms-zone{}); {now}",
        k + 1,
        k + 1,
        k + 1,
        k + 1
    ))
}

/// Gives TALK of each station (paging/station<n>/talk). Why: IS-07, IS-12, LOGIC and a STREAM DECK key page by them.
pub fn params() -> Vec<wbs_plugin::params::Param> {
    use wbs_plugin::params::Param;
    (1..=crate::STATIONS)
        .map(|n| {
            Param::boolean("paging", format!("paging/station{n}/talk"), format!("PAGE STATION {n} · TALK"))
                .read("/api/paging", format!("/stations/{}/talk", n - 1))
                .write("/api/paging", format!(r#"{{"station": {n}, "talk": $v}}"#))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use wbs_plugin::Plugin;

    /// Checks the devices and that each parameter reads a value. Why: the host lists them from these.
    #[test]
    fn devices_and_parameters() {
        let d = super::PagingPlugin.devices();
        assert_eq!(d[0].writes.len(), 16);
        assert_eq!(d[0].writes[15], "wbs-paging-zone-16");
        assert_eq!(d.len(), 1 + crate::STATIONS);
        let st = crate::status();
        for p in super::params() {
            let (_, ptr) = p.get.as_ref().unwrap();
            assert!(st.pointer(ptr).is_some(), "{} reads nothing at {ptr}", p.path);
        }
    }

    /// A page on zone 16 is the zone's input while it plays; when it ends the path is as before. Why: the SDP
    /// contract (host/tests/sdp_paths.rs): the path follows what is added to the zone and what is taken from it.
    #[test]
    fn the_path_follows_what_is_added_and_taken() {
        use crate::router::{bits, Page, Router, Source};
        use wbs_plugin::path::Input;
        assert!(super::hop(&crate::zone_flow(15)).is_some(), "a zone flow has a hop");
        assert!(super::hop("wbs-not-a-zone").is_none());
        let mut r = Router::default();
        let before = super::hop_of(&r, 15);
        let id = r.request(Page::new("DESK", Source::Live("wbs-path-test-page".into()), bits(&[16]), 3, false));
        r.schedule();
        let during = super::hop_of(&r, 15);
        assert_ne!(during, before, "a page added to the zone changes its path");
        assert!(during.inputs.contains(&Input::Flow("wbs-path-test-page".into())));
        assert!(during.steps[0].contains("DESK"));
        assert_eq!(super::hop_of(&r, 0), super::hop_of(&Router::default(), 0), "zone 1 has no page");
        r.cancel(id);
        assert_eq!(super::hop_of(&r, 15), before, "the page taken: the path as before");
    }

    #[test]
    fn the_app_declares_itself() {
        wbs_plugin::shape::declare(&super::APP);
        let a = wbs_plugin::shape::app_of("wbs-paging-zone-16").unwrap();
        assert_eq!((a.name, a.domain.name()), ("PAGING", "INTERCOM"), "wbs-paging-zone-16");
    }
}
