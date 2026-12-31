# M718P Paging Router

<!-- made:blocks -->
## Block diagrams

Solid lines: audio or data. Dotted lines: side chain or control. What each block does: [BLOCKS.md](BLOCKS.md).

### M718P STATION Page Station (eight)

```mermaid
flowchart LR
    M718P_STATION__microphone(["MIC"])
    M718P_STATION__talk[["TALK KEY"]]
    M718P_STATION__limit{{"LIVE LIMIT"}}
    M718P_STATION__microphone --> M718P_STATION__limit
    M718P_STATION__limit --> M718P_ZONES__chime
    M718P_STATION__talk -.-> M718P_ZONES__queue
    M718P_ZONES__chime["M718P ZONES · CHIME"]:::outside
    M718P_ZONES__queue["M718P ZONES · PRIORITY QUEUE"]:::outside
    classDef outside stroke-dasharray: 4 4
```

### M718P MESSAGES Stored Messages

```mermaid
flowchart LR
    M718P_MESSAGES__files[("MESSAGE FILES")]
    M718P_MESSAGES__decode["DECODE MONO"]
    M718P_MESSAGES__resample["RESAMPLE"]
    M718P_MESSAGES__play[["PLAY KEY"]]
    M718P_MESSAGES__files --> M718P_MESSAGES__decode
    M718P_MESSAGES__decode --> M718P_MESSAGES__resample
    M718P_MESSAGES__resample --> M718P_ZONES__chime
    M718P_MESSAGES__play -.-> M718P_ZONES__queue
    M718P_ZONES__chime["M718P ZONES · CHIME"]:::outside
    M718P_ZONES__queue["M718P ZONES · PRIORITY QUEUE"]:::outside
    classDef outside stroke-dasharray: 4 4
```

### M718P ZONES Paging Zones (sixteen) and queue

```mermaid
flowchart LR
    M718P_ZONES__queue[["PRIORITY QUEUE"]]
    M718P_ZONES__chime(["CHIME"])
    M718P_ZONES__fade[/"FADE IN"\]
    M718P_ZONES__talkback(["INTERCOM ZONE KEY"])
    M718P_ZONES__switch{{"ZONE SWITCH"}}
    M718P_ZONES__output(["ZONE 1-16 OUT"])
    M718P_ZONES__chime --> M718P_ZONES__fade
    M718P_ZONES__fade --> M718P_ZONES__switch
    M718P_ZONES__switch --> M718P_ZONES__output
    M718P_ZONES__talkback --> M718P_ZONES__switch
    M718P_ZONES__queue -.-> M718P_ZONES__chime
```

<!-- /made:blocks -->

<!-- made:top -->
| Module | What it does | Live module | Archive document | Core code |
|---|---|---|---|---|
| **M718P Page Station** | ONE MICROPHONE TO THE PA ZONES, BY PRIORITY | [#paging](https://xtm.wbsps.ca/#paging) | new; from [M718](https://github.com/WardBeckSystems/MODULES.COMMUNICATION.M718-Talkback-Address-Module) | [wbs-paging](https://github.com/WardBeckSystems/M718P-Paging-Router.WBSps.ca/tree/main/rust/src) |
| **M718P Paging Zones** | THE SIXTEEN ZONES AND THE QUEUE | [#paging](https://xtm.wbsps.ca/#paging) | new; from [M718](https://github.com/WardBeckSystems/MODULES.COMMUNICATION.M718-Talkback-Address-Module) | [wbs-paging](https://github.com/WardBeckSystems/M718P-Paging-Router.WBSps.ca/tree/main/rust/src) |
| **M718P Stored Messages** | A RECORDED MESSAGE TO THE PA ZONES | [#paging](https://xtm.wbsps.ca/#paging) | new; from [M718](https://github.com/WardBeckSystems/MODULES.COMMUNICATION.M718-Talkback-Address-Module) | [wbs-paging](https://github.com/WardBeckSystems/M718P-Paging-Router.WBSps.ca/tree/main/rust/src) |
<!-- /made:top -->

The **M718P Paging Router** of the Ward-Beck XTM: eight page stations to the sixteen PA zones of a venue, by priority.
It has a queue, a chime before the page, and stored messages. The Ward-Beck Audio Tap runs it (`/api/paging`).

## Manual

<!-- made:manual -->
The same manual is in the console: put the pointer on the module and press **?**.

- M718P Page Station
- M718P Paging Zones
- M718P Stored Messages

### M718P Page Station

#### What it is for

The Page Station speaks into loudspeaker zones. Hold one key and your voice goes to all zones of the picked group. There are eight stations; station 8 is SAFETY and has priority 1.

#### How it works

A zone plays one page at a time. Your page waits until all its zones are free, then the chime plays and you speak. When more pages wait, the highest priority goes first, then the oldest. A page that waits more than 30 s is dropped. A live page stops after 120 s. Each of the 16 zones is a flow that you send to its loudspeakers.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **Name** | Shows the name of the station, 8 characters at most. Click it to write a name. |
| 2 | **ZONES** | Shows the group of zones that this station speaks to. It starts at ALL. Click it to pick a group. |
| 3 | **MIC** | Shows the flow that the station takes as its microphone. Click it to pick a flow, or NONE. |
| 4 | **PRIORITY** | Sets how important the page is: 1 is the highest and is red, 4 is the lowest. It starts at 3. |
| 5 | **LIVE** | Lights green while the zones hear this station. |
| 6 | **QUEUE** | Lights amber while the page waits for its zones. |
| 7 | **CHIME** | Plays two notes before the voice. It is on at the start. |
| 8 | **TALK** | Sends the page while you hold it. |

#### How to make a live page

1. Click MIC and pick your microphone.
2. Click ZONES and pick the group.
3. Push PRIORITY 3.
4. Hold TALK.
5. Wait for the two notes and the green LIVE lamp.
6. Speak.
7. Release TALK.

**Result:** The zones hear the chime and your words, and LIVE goes out.

#### How to send an emergency page

1. Go to the SAFETY station, or push PRIORITY 1.
2. Pick ALL at ZONES.
3. Hold TALK and speak after the chime.

**Result:** Every lower page in these zones stops at once and your page is heard.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| QUEUE is lit and LIVE stays dark. | Another page uses one of your zones. | Keep TALK held. The page starts when the zones are free, or is dropped after 30 s. |
| LIVE is green, but no voice comes out. | MIC is empty, or the flow is silent. | Click MIC and pick the flow of your microphone. |
| Your page stopped in the middle. | A page of priority 1 cut it, or it was longer than 120 s. | Keep TALK held to wait again, or push TALK again. |

#### Good to know

- Keep priority 1 for life safety, because it cuts every lower page in its zones.

### M718P Paging Zones

#### What it is for

This module shows which loudspeaker zones have a page now, and how many pages wait. It can also end all pages.

#### How it works

Each lamp is one zone. A green lamp has a normal page and a red lamp has a page of priority 1. The module only watches the stations and the stored messages, apart from its CLEAR key.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **QUEUE** | Shows how many pages wait and how many are live. It shows IDLE when there are none. |
| 2 | **Zone lamps** | Show zones 1 to 16: green for a page, red for priority 1, dark for a free zone. |
| 3 | **CLEAR** | Ends every page, live or waiting. |

#### How to stop all pages

1. Look at the lamps to see which zones have a page.
2. Push CLEAR.
3. Make sure that all lamps are dark.

**Result:** All zones are free and QUEUE shows IDLE.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| A lamp is lit, but the zone is silent. | The flow of the zone does not go to its loudspeakers. | Send the flow wbs-paging-zone with the number of the zone to the loudspeakers. |
| A page starts again after CLEAR. | Somebody pushed TALK or PLAY again. | Look at the LIVE lamps to find the station. |
| CLEAR also ended a safety page. | CLEAR ends all priorities. | Make the safety page again at once. |

### M718P Stored Messages

#### What it is for

This module plays recorded messages into the loudspeaker zones, for example a closing message. The words are the same each time and nobody needs a microphone.

#### How it works

The messages are sound files in the folder Music/Paging of your home folder. You step to a file, pick the zones and the priority, and push PLAY. The chime always plays first, then the message plays once. The same waiting rules apply as for a page station. A message that is cut by priority 1 starts again from its beginning.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **MESSAGE** | Shows the name of the picked message. NO MSG means that the folder has no files. |
| 2 | **BACK** | Goes to the message before. |
| 3 | **NEXT** | Goes to the next message. |
| 4 | **ZONES** | Shows the group of zones. It starts at ALL. Click it to pick a group. |
| 5 | **PRIORITY** | Sets how important the message is, from 1 to 4. It starts at 3. |
| 6 | **PLAY** | Plays the message once, after the chime. |

#### How to add a message and play it

1. Put the sound file in the folder Music/Paging.
2. Push NEXT until MESSAGE shows its name.
3. Click ZONES and pick the group.
4. Push PRIORITY 3.
5. Push PLAY.

**Result:** The zones play the chime and the message, and their lamps light at PAGING ZONES.

#### How to stop a message

1. Go to the PAGING ZONES module.
2. Push CLEAR.

**Result:** The message stops. All other pages stop too.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| MESSAGE shows NO MSG. | The folder Music/Paging is empty or does not exist. | Make the folder and put a sound file in it. |
| PLAY does not start the message. | The zones have another page, so the message waits. | Look at QUEUE on PAGING ZONES and wait. |
| The message starts again by itself. | A page of priority 1 cut it. | Wait, or push CLEAR to end it. |

#### Good to know

- Keep priority 1 for life safety, because it cuts every lower page in its zones.
<!-- /made:manual -->

## Front

<!-- made:front -->
<img src="docs/front.png" alt="The front of the M718P Page Station" height="420">
<img src="docs/front-m718p-paging-zones.png" alt="The front of the M718P Paging Zones" height="420">
<img src="docs/front-m718p-stored-messages.png" alt="The front of the M718P Stored Messages" height="420">
<!-- /made:front -->

## In its bucket

<!-- made:bucket -->
<img src="docs/bucket.png" alt="The whole bucket: PAGING in the XTM" width="100%">
<!-- /made:bucket -->

## Its board

<!-- made:board -->
Hold the model number M718P for 0.6 s: the board opens.

<img src="docs/pcb.png" alt="The board: IN, GUIDE, CIRCUIT, SETTINGS, OUT" width="100%">
<!-- /made:board -->

## How to use

<!-- made:use -->
Open the XTM at [#paging](https://xtm.wbsps.ca/#paging). The [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) must run on the same computer.

**M718P Page Station**

1. PICK the microphone at MIC.
2. PICK a group at ZONES.
3. PUSH PRIORITY 3. Keep 1 for life safety.
4. WATCH CHIME. Lit: two notes play before you.
5. HOLD TALK. Speak after the chime.
6. WATCH LIVE turn green. QUEUE means wait.

**M718P Paging Zones**

1. HOLD the talk key of a page station.
2. WATCH ZONES. A lit lamp has a page.
3. WATCH QUEUE count the pages that wait.
4. PUSH CLEAR to end every page.
5. WATCH every zone lamp go out.

**M718P Stored Messages**

1. PUSH NEXT to find the MESSAGE.
2. PICK a group at ZONES.
3. PUSH PRIORITY 3. Keep 1 for life safety.
4. PUSH PLAY. The chime comes first.
5. WATCH the lamps at PAGING ZONES light up.
<!-- /made:use -->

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

## Ins and outs

<!-- made:io -->
| Module |  | Flow | Channels | Rate |
|---|---|---|---|---|
| M718P | in | the MXL flow that you pick | – | – |
| M718P | in | `wbs-coms-zone1`, `wbs-coms-zone2`, `wbs-coms-zone3`, `wbs-coms-zone4`, `wbs-coms-zone5`, `wbs-coms-zone6`, `wbs-coms-zone7`, `wbs-coms-zone8`, … 8 more | – | – |
| M718P | out | `wbs-paging-zone-<n>` | – | – |

Control by a protocol: each line of [Parameters](#parameters) has the same path in NMOS IS-12, NMOS IS-07 (a tally), Ember+ and SMPTE ST 2138. By RPC, `paging/station1/talk` is `GetPagingStation1Talk` and `SetPagingStation1Talk`; by OSC, the address `/paging/station1/talk`.
<!-- /made:io -->

## API

<!-- made:api -->
The Tap answers on `http://localhost:8467`. The answers below are from a Tap with no settings, cut where "…" stands. Send a body with `curl -s localhost:8467/<route> -d '<body>'`.

**`GET /api/paging`**

```json
{
  "zones": [
    { "n": 1, "flow": "wbs-paging-zone-1", "busy": false, "priority": null, "page": null },
    "… 15 more"
  ],
  "active": [],
  "queue": [],
  "stations": [
    {
      "n": 1,
      "name": "STN 1",
      "src": "",
      "group": "ALL",
      "zones": [1, 2, "… 14 more"],
      "…": "4 more keys"
    },
    "… 7 more"
  ],
  "groups": [{ "name": "ALL", "zones": [1, 2, "… 14 more"] }],
  "messages": [],
  "events": [],
  "timeout_s": 30
}
```

**`POST /api/paging`**. The answer is the new state, as `GET` gives it.

```jsonc
{"station":1,"set":{"src":"wbs-flow-ref-tone","group":"ALL"}}
{"station":1,"talk":true}
{"station":1,"talk":false}
```
<!-- /made:api -->

```
GET  /api/paging
POST /api/paging {"station": 2, "talk": true}
POST /api/paging {"station": 2, "set": {"name": "PA DESK", "src": "<flow>", "group": "BOWL", "priority": 2, "chime": true}}
POST /api/paging {"page": {"message": "doors.wav", "group": "ALL", "priority": 4}}
POST /api/paging {"page": {"src": "<flow>", "zones": [1, 2], "seconds": 10, "priority": 3}}
POST /api/paging {"release": 7} | {"cancel": 7} | {"clear": true}
POST /api/paging {"group": {"name": "BOWL", "zones": [1, 2, 3]}} | {"group_remove": "BOWL"} | {"timeout_s": 60}
```

| Field | Limits |
|---|---|
| `station` | 1 … 8 |
| `set.name` | The Tap keeps 8 characters, in capitals. |
| `zones` | Zone numbers 1 … 16. Give `zones` or `group`. |
| `priority` | 1 (life safety) … 4. The default of a `page` is 3. |
| `page.src` | A flow. Also give `seconds`, 0.1 … 120. |
| `page.message` | A file name in the messages folder. |
| `timeout_s` | The Tap limits it to 5 … 300 seconds. |

A `page` body gives `{"id": …}`. Use that number for `release` or `cancel`. All other bodies give the state, as `GET`
does. A wrong body gives an error text, for example `station 3 has no microphone (set its src)`. The group `ALL` cannot
be removed. The Tap keeps the stations, the groups and the timeout in `paging.json` beside its log.

## Parameters

<!-- made:params -->
| Path | Label | Kind | Range | Unit | Step |  |
|---|---|---|---|---|---|---|
| `paging/station<n>/talk`, n = 1 … 8 | PAGE STATION 1 · TALK | bool | true, false | – | – | get, set |

All of them, with their values now: `GET /api/params`.
<!-- /made:params -->

## Hooks and handles

<!-- made:hooks -->
### DSP and engine

Crate [`wbs-paging`](https://github.com/WardBeckSystems/M718P-Paging-Router.WBSps.ca/tree/main/rust/src)

<details>
<summary>35 public items</summary>

| Public item | What it does |
|---|---|
| `fn messages_folder() -> PathBuf` (`message`) | Gives the messages folder. |
| `fn list() -> Vec<String>` (`message`) | Gives the names of the messages (their file names), sorted. |
| `fn load(name: &str, rate: u32) -> Result<Vec<f32>, String>` (`message`) | Decodes message `name` (a file name in the folder, no path) to mono at `rate`. |
| `fn decode(path: &Path, rate: u32) -> Result<Vec<f32>, String>` (`message`) | Decodes a whole file into mono f32 at `rate` (the channels averaged). |
| `fn plug()` | Registers the plugin, the signal path and the parameters. |
| `const ZONES: usize = 16` (`router`) | The number of zones. |
| `const RATE: u32 = 48_000` (`router`) | The sample rate. |
| `const CHIME_HERTZ: [f64; 2] = [783.99, 523.25]` (`router`) | The chime: two notes (G5 then C5) of 0.45 seconds each, −12 decibels full scale, each falling away. |
| `const CHIME_NOTE: u64 = RATE as u64 * 45 / 100` (`router`) | The length of one chime note, samples. |
| `const CHIME_DECIBELS: f64 = -12.0` (`router`) | The level of the chime, decibels full scale. |
| `const LONGEST_LIVE: u64 = RATE as u64 * 120` (`router`) | The longest live page, in samples (120 seconds). |
| `const TIMEOUT_SECONDS: f64 = 30.0` (`router`) | The default time a page waits in the queue (30 seconds). |
| `enum Source` (`router`) | Where a page's sound comes from. |
| `struct Page` (`router`) | One page: what, where, how urgent. |
| `fn new(name: &str, source: Source, zones: u16, priority: u8, chime: bool) -> Page` (`router`, `Page`) | Makes a page. |
| `struct Active` (`router`) | A page that plays: its place in its sound and its two chime tones. |
| `enum Event` (`router`) | What happened, for the log and the faces. |
| `struct Router` (`router`) | The router: the queue, the pages that play, the clock. |
| `fn bits(zones: &[usize]) -> u16` (`router`) | Gives the zones of a list of zone numbers (1 … 16) as bits. |
| `fn numbers(bits: u16) -> Vec<usize>` (`router`) | Gives the zone numbers of bits. |
| `fn request(&mut self, mut page: Page) -> u64` (`router`, `Router`) | Queues a page. |
| `fn release(&mut self, id: u64)` (`router`, `Router`) | Lets go of a live page's key: it ends (or leaves the queue). |
| `fn cancel(&mut self, id: u64)` (`router`, `Router`) | Takes a page away, queued or playing. |
| `fn busy(&self) -> u16` (`router`, `Router`) | The zones that play a page now, as bits. |
| `fn zone_priority(&self, zone: usize) -> Option<u8>` (`router`, `Router`) | Gives the priority that zone `zone` (0 …) plays now, if any. |
| `fn schedule(&mut self)` (`router`, `Router`) | The queue's turn: old pages dropped, priority 1 cuts in, then each waiting page that finds its zones free starts. |
| `fn block(&mut self, sample_count: usize, mut read: impl FnMut(&str, usize) -> Vec<f64>) -> Vec<Option<Vec<f64>>>` (`router`, `Router`) | Plays `sample_count` samples: each zone's sound (None: no page, the zone is free), after `schedule`. |
| `const STATIONS: usize = 8` | The number of stations. |
| `struct Station` | One page station. |
| `struct Paging` | The paging router's state: the router, the stations, the groups. |
| `fn zone_flow(zone: usize) -> String` | Gives the flow of zone `zone` (0 …): wbs-paging-zone-&lt;n>. |
| `fn start()` | Starts the thread once. |
| `fn status() -> Value` | GET /api/paging. |
| `fn post(body: &Map<String, Value>) -> Result<Value, String>` | POST /api/paging (the grammar above). |
| `fn devices() -> Vec<wbs_plugin::Device>` | The devices: the router (its zone flows) and each station. |

</details>

### Face

| Export | File | What it is |
|---|---|---|
| `class PagingView` | [web/index.ts](web/index.ts) | The view of the PAGING bucket. |

`data-*` handles (the code looks for them): `data-pg-chime`, `data-pg-clear`, `data-pg-mp`, `data-pg-msg`, `data-pg-name`, `data-pg-p`, `data-pg-play`, `data-pg-src`, `data-pg-talk`, `data-pg-zones`.

`data-*` marks (the face writes them; the XTM's shell or CSS reads them): `data-pg-pri`, `data-pg-station`.
<!-- /made:hooks -->

## Build with it

<!-- made:build -->
The crate `wbs-paging` is a member of the workspace of the [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap), where this repo is `modules/Paging-Router.WBSps.ca`. It builds there, not alone. Another crate of the workspace uses it with:

```toml
[dependencies]
wbs-paging = { path = "../../Paging-Router.WBSps.ca/rust" }
```

Build and test:

```sh
git clone --recurse-submodules https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap && cd Ward-Beck-Audio-Tap
cargo test -p wbs-paging

# the face, in the XTM
git clone --recurse-submodules https://github.com/WardBeckSystems/XTM.WBSps.ca && cd XTM.WBSps.ca
npm install && npx vite
```
<!-- /made:build -->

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

<!-- made:reuse -->
- **As a Tap plugin**: `wbs-paging` plugs into the Audio Tap. Put it in the dependencies of `host/`; the host finds its `plug()`. Leave it out, and the Tap runs without it.
- **As a face**: the XTM mounts this repo as `Paging-Router.WBSps.ca/`. The face imports the parts that it shares (the module shell, the dot screens) from the `src/` of the XTM, so it runs inside the XTM or a page with that folder. The XTM uses it so (`src/app.ts`):

  ```ts
  ['pagingStage', () => import('../Paging-Router.WBSps.ca/web').then((loaded) => loaded.PagingView)],
  ```
- **Licence**: Apache 2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)). Keep the notices. Ward-Beck Systems is a trademark; the licence does not cover the name.
<!-- /made:reuse -->

- **From any program**: send `POST /api/paging` to the Tap (see API). A script can play a message or page from a flow.
- **As a crate**: `router.rs` needs only a source of samples. It gives the sound of each zone, block by block.
- **As a sound source**: each zone is a mono MXL flow, `wbs-paging-zone-1` … `-16`.
- **In a Tap of your own**: add the crate to `[dependencies]` of `host/Cargo.toml`. The build finds its `plug()`, which
  registers the route, the devices and the parameters.
- **As a face**: `new PagingView(element).build()` in `web/index.ts` draws the bucket. It needs the XTM around it.

## Test

<!-- made:test -->
The tests and the procedure by hand: [TEST.md](TEST.md). From the XTM's folder:

```sh
node tools/module-test.mjs Paging-Router.WBSps.ca
```
<!-- /made:test -->

## Layout

- `rust/`: the crate `wbs-paging`, a Tap plugin. `router.rs` holds the rules (tested alone), `engine.rs` the 10 ms thread and the MXL flows, `message.rs` the decoder of the stored messages, `store.rs` the settings (`paging.json`), `plugin.rs` the host connection. `tests/paging.rs` drives the router with the Generators' tones.
- `web/`: the face, ten modules one unit wide (`index.ts`, `paging.css`).

## MIDI 2.0

The MIDI (Musical Instrument Digital Interface) 2.0 profile is a draft. It is not registered with the MIDI Association.
Read [midi/README.md](midi/README.md) and [midi/profile.json](midi/profile.json). The tool `tools/midi2_profiles.py`
(WBSps.ca) writes them. Do not edit them by hand.

Device `paging`: bucket PLAYOUT (15), profile `7D 00 00 0F 01`, parameters `paging/station<n>/talk` for n = 1 … 8.

## Install and deploy

1. Install the Ward-Beck Audio Tap on your computer. On Linux, get the download from the
   [Tap README](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap#-quick-start) and run `bash install.sh`.
2. Open the XTM (Ward-Beck XTM console) at https://xtm.wbsps.ca.
3. Open **PLAYOUT ▸ PAGING**.
4. For stored messages, put the audio files in `~/Music/Paging`, or set `WBS_PAGING_DIR` to your folder.

To install the Tap from source on Linux, do these steps. The default build of the Tap includes this plugin.

```sh
git clone --recursive https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap && cd Ward-Beck-Audio-Tap
linux/install.sh
```

For a developer: the XTM builds the face. In the XTM folder, run `npm install`, then `npm run dev` for a local page or
`npm run build` to write `dist/`. The maintainer deploys the site with `python3 deploy.py` from the XTM folder. This
repo has no deploy step of its own.

## Test this repository alone

A clone of this repository is enough: the shared crates come from git. On Linux, first install `libasound2-dev libudev-dev pkg-config`.

```sh
cargo test --locked --manifest-path rust/Cargo.toml
```

## Licence

Apache License 2.0, see LICENSE and NOTICE. © 2016 Tony Kuzub, contributor and maintainer.
