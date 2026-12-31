// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The paging router's settings in paging.json, beside the Tap log: the stations, the groups, the timeout. The pages
//! are not saved.
//!
//! Why a separate file: the settings file is one job. lib.rs calls `load` once and `save` after a change. A test run
//! neither reads nor writes the file (a test build), so the tests never touch a running Tap's settings.

use crate::{Paging, STATIONS};
use serde_json::{json, Value};

/// Gives the path of paging.json. Why: each Tap setting file is beside the log.
fn path() -> std::path::PathBuf {
    wbs_log::log_path().with_file_name("paging.json")
}

/// Reads the settings; a missing or bad file gives the defaults. Why: the stations and groups stay after a restart.
pub(crate) fn load() -> Paging {
    let mut paging = Paging::new();
    if cfg!(test) {
        return paging;
    }
    let Some(saved) = std::fs::read_to_string(path()).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok()) else { return paging };
    for (index, stored) in saved["stations"].as_array().into_iter().flatten().enumerate().take(STATIONS) {
        let station = &mut paging.stations[index];
        station.name = stored["name"].as_str().unwrap_or(&station.name).to_string();
        station.source = stored["src"].as_str().unwrap_or("").to_string();
        station.group = stored["group"].as_str().unwrap_or("").to_string();
        station.zones = stored["zones"].as_u64().map(|zones| zones as u16).filter(|zones| *zones != 0).unwrap_or(station.zones);
        station.priority = stored["priority"].as_u64().unwrap_or(station.priority as u64).clamp(1, 4) as u8;
        station.chime = stored["chime"].as_bool().unwrap_or(true);
    }
    for group in saved["groups"].as_array().into_iter().flatten() {
        if let (Some(name), Some(zones)) = (group["name"].as_str(), group["zones"].as_u64().map(|zones| zones as u16).filter(|zones| *zones != 0)) {
            match paging.groups.iter_mut().find(|existing| existing.0 == name) {
                Some(existing) => existing.1 = zones,
                None => paging.groups.push((name.to_string(), zones)),
            }
        }
    }
    paging.timeout_seconds = saved["timeout_s"].as_f64().unwrap_or(paging.timeout_seconds).clamp(5.0, 300.0);
    paging
}

/// Writes the settings. A write error is ignored. Why: `load` reads them back after a restart.
pub(crate) fn save() {
    if cfg!(test) {
        return;
    }
    // The audio thread waits for this lock: it is held for the copy only.
    let paging = crate::Snapshot::of(&crate::lock());
    let settings = json!({
        "stations": paging.stations.iter().map(|station| json!({"name": station.name, "src": station.source, "group": station.group, "zones": station.zones, "priority": station.priority, "chime": station.chime})).collect::<Vec<_>>(),
        "groups": paging.groups.iter().map(|(name, zones)| json!({"name": name, "zones": zones})).collect::<Vec<_>>(),
        "timeout_s": paging.timeout_seconds,
    });
    let _ = std::fs::write(path(), settings.to_string());
}
