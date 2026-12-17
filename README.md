# M718P Paging Router

The **M718P Paging Router** of the Ward-Beck XTM: eight page stations to the sixteen PA zones of a venue, by priority.
It has a queue, a chime before the page, and stored messages. The Ward-Beck Audio Tap runs it (`/api/paging`).

## How to use

Open **PLAYOUT ▸ PAGING** in the XTM.

1. On a PAGE STATION, pick your microphone at MIC.
2. Pick a group at ZONES. ALL is every zone.
3. Push a PRIORITY key: 1 for life safety, 2 to 4 for the rest.
4. Hold TALK and speak after the chime. LIVE turns green, and the zone lamps light on PAGING ZONES.
5. Let TALK go. The page ends.

When QUEUE is amber, another page has your zones. Keep TALK down: yours starts when they are free.

To play a recorded message, put the file in `~/Music/Paging`. It shows on STORED MESSAGES. Push PLAY. CLEAR ends every
page.

## Controls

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

## Build with it

The rules (`router.rs`) run alone, with no Tap and no sound card:

```rust
use wbs_paging::router::{bits, Page, Router, Source};

let mut router = Router::default();
let id = router.request(Page::new("DESK", Source::Live("mic".into()), bits(&[1, 2]), 2, false));
// One block of 10 ms. The closure gives the next samples of a flow.
let zones = router.block(480, |_flow, n| vec![0.5; n]);
assert!(zones[0].is_some() && zones[1].is_some());
assert!(zones[2].is_none(), "zone 3 has no page");
router.release(id);
```

The same example is the documentation test of `Router`. The crate uses the workspace of the
[Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap), so build it there:

```sh
cargo test -p wbs-paging
```

## Reuse it

- **From any program**: send `POST /api/paging` to the Tap (see API). A script can play a message or page from a flow.
- **As a crate**: `router.rs` needs only a source of samples. It gives the sound of each zone, block by block.
- **As a sound source**: each zone is a mono MXL flow, `wbs-paging-zone-1` … `-16`.
- **In a Tap of your own**: add the crate to `[dependencies]` of `host/Cargo.toml`. The build finds its `plug()`, which
  registers the route, the devices and the parameters.
- **As a face**: `new PagingView(element).build()` in `web/index.ts` draws the bucket. It needs the XTM around it.

## Licence

Apache License 2.0, see LICENSE and NOTICE. © 2016 Tony Kuzub, contributor and maintainer.
