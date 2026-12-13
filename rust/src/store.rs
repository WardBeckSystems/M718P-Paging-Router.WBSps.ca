// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The paging router's settings in paging.json, beside the Tap log: the stations, the groups, the timeout. The pages
//! are not saved.
//!
//! Why a separate file: the settings file is one job. lib.rs calls `load` once and `save` after a change. A test run
//! neither reads nor writes the file (cfg(test)), so the tests never touch a running Tap's settings.

use crate::{Paging, STATIONS};
use serde_json::{json, Value};

/// Gives the path of paging.json. Why: each Tap setting file is beside the log.
fn path() -> std::path::PathBuf {
    wbs_log::log_path().with_file_name("paging.json")
}

/// Reads the settings; a missing or bad file gives the defaults. Why: the stations and groups stay after a restart.
pub(crate) fn load() -> Paging {
    let mut p = Paging::new();
    if cfg!(test) {
        return p;
    }
    let Some(v) = std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { return p };
    for (i, s) in v["stations"].as_array().into_iter().flatten().enumerate().take(STATIONS) {
        let st = &mut p.stations[i];
        st.name = s["name"].as_str().unwrap_or(&st.name).to_string();
        st.src = s["src"].as_str().unwrap_or("").to_string();
        st.group = s["group"].as_str().unwrap_or("").to_string();
        st.zones = s["zones"].as_u64().map(|z| z as u16).filter(|z| *z != 0).unwrap_or(st.zones);
        st.priority = s["priority"].as_u64().unwrap_or(st.priority as u64).clamp(1, 4) as u8;
        st.chime = s["chime"].as_bool().unwrap_or(true);
    }
    for g in v["groups"].as_array().into_iter().flatten() {
        if let (Some(n), Some(z)) = (g["name"].as_str(), g["zones"].as_u64().map(|z| z as u16).filter(|z| *z != 0)) {
            match p.groups.iter_mut().find(|x| x.0 == n) {
                Some(x) => x.1 = z,
                None => p.groups.push((n.to_string(), z)),
            }
        }
    }
    p.timeout_s = v["timeout_s"].as_f64().unwrap_or(p.timeout_s).clamp(5.0, 300.0);
    p
}

/// Writes the settings. A write error is ignored. Why: `load` reads them back after a restart.
pub(crate) fn save() {
    if cfg!(test) {
        return;
    }
    let s = crate::lock();
    let v = json!({
        "stations": s.stations.iter().map(|st| json!({"name": st.name, "src": st.src, "group": st.group, "zones": st.zones, "priority": st.priority, "chime": st.chime})).collect::<Vec<_>>(),
        "groups": s.groups.iter().map(|(n, z)| json!({"name": n, "zones": z})).collect::<Vec<_>>(),
        "timeout_s": s.timeout_s,
    });
    drop(s);
    let _ = std::fs::write(path(), v.to_string());
}
