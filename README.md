# M718P Paging Router

The **M718P Paging Router** of the Ward-Beck XTM: page stations to the sixteen PA zones of a venue, by priority, with a queue, a pre-announce chime and stored messages. The XTM shows it as **PLACEMENT ▸ PAGING**; the Ward-Beck Audio Tap runs it (`/api/paging`).

- **Stations** (M718P 1 … 8): each pages from a flow (an announcer turret's microphone, or any flow) to its zones (a group), at its priority, with or without the chime. Hold TALK to page. Station 8 starts as SAFETY, priority 1.
- **Priority**: 1 is life safety and cuts every other page in its zones within one 10 ms block; 2 … 4 wait their turn. A zone plays one page at a time, never two.
- **Queue**: a page waits until all of its zones are free, in priority order, then in the order it came; a waiting page is not passed by a lower or later one. It waits at most the timeout (30 s), then it is dropped.
- **Chime**: two notes (G5, C5) of the Generators' tone before a page.
- **Stored messages**: the audio files in `~/Music/Paging` (or `WBS_PAGING_DIR`), played once to the zones asked for.
- **Zones**: one mono flow each, `wbs-paging-zone-1` … `-16`. Each is the talkback of the venue PA zone of the same number (PLACE.STAGE: the M495's TALK input), so the zone dips its programme under a page. A free zone passes on its intercom key (COMS ZONE n).
- **Tallies**: IS-07 `paging/zone<n>/busy`; parameters `paging/station<n>/talk`.

## Layout

- `rust/`: the crate `wbs-paging`, a Tap plugin. `router.rs` holds the rules (tested alone), `engine.rs` the 10 ms thread and the MXL flows, `message.rs` the decoder of the stored messages, `store.rs` the settings (`paging.json`), `plugin.rs` the host connection. `tests/paging.rs` drives the router with the Generators' tones.
- `web/`: the face, ten modules one unit wide (`index.ts`, `paging.css`).

## API

```
GET  /api/paging
POST /api/paging {"station": 2, "talk": true}
POST /api/paging {"station": 2, "set": {"name": "PA DESK", "src": "<flow>", "group": "BOWL", "priority": 2, "chime": true}}
POST /api/paging {"page": {"message": "doors.wav", "group": "ALL", "priority": 4}}
POST /api/paging {"page": {"src": "<flow>", "zones": [1, 2], "seconds": 10, "priority": 3}}
POST /api/paging {"release": 7} | {"cancel": 7} | {"clear": true}
POST /api/paging {"group": {"name": "BOWL", "zones": [1, 2, 3]}} | {"group_remove": "BOWL"} | {"timeout_s": 60}
```

## Licence

Apache License 2.0, see LICENSE and NOTICE. © 2016 Tony Kuzub, contributor and maintainer.
