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

/// Registers the plugin, the signal path and the parameters. Why: without it /api/paging and the zone flows do not exist.
pub fn plug() {
    wbs_plugin::register(&PagingPlugin);
    wbs_plugin::path::provide(hop);
    wbs_plugin::params::declare(params());
}

/// Gives the signal-path step of a zone flow (None for other flows). Why: the signal map shows what feeds a PA zone.
fn hop(flow: &str) -> Option<wbs_plugin::path::Hop> {
    let k = (0..crate::router::ZONES).find(|k| crate::zone_flow(*k) == flow)?;
    Some(wbs_plugin::path::Hop::new().step(format!(
        "M718P PAGING ZONE {}: the pages to zone {} by priority, a chime first; no page: COMS ZONE{} (wbs-coms-zone{})",
        k + 1,
        k + 1,
        k + 1,
        k + 1
    )))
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
}
