# Test: M718P Paging Router

## Automated

From a clone of this repository alone: `node test/run.mjs` (it fetches the shell that
[module-interface.json](module-interface.json) names and writes `test/results/`; the guide is "Test a module" in the XTM's
[docs/SDK.md](https://github.com/WardBeckSystems/XTM.WBSps.ca/blob/main/docs/SDK.md#test-a-module)).

`cargo test -p wbs-paging` in the Ward-Beck Audio Tap (this repo is its submodule `modules/Paging-Router.WBSps.ca`)
runs

- `tests/paging.rs`, the done-when of XTM.WBSps.ca#122, driven by the Generators' tones (each station's microphone a
  tone of its own, each zone measured block by block):
  - two pages at once to overlapping zones (A priority 3 to zones 1-4, B priority 2 to zones 3-6): B plays first, then
    A; no block of a shared zone carries both; A waits whole, so it is heard in one piece;
  - a priority-1 page cuts a priority-3 page within 50 ms (one 10 ms block); the cut page waits and plays again after;
  - a stored message plays once, after its chime;
- the router's own tests (a waiting page is not passed by a lower one, the timeout, the chime first), the API (stations,
  groups, pages, the errors), the plugin's devices and parameters, the message decoder.

The venue zones take the router's flows as their talkback (`cargo test -p wbs-venues` in the Tap).

From the XTM ([XTM.WBSps.ca](https://github.com/WardBeckSystems/XTM.WBSps.ca), where this repo is a submodule):

```sh
node tools/module-test.mjs Paging-Router.WBSps.ca
```

It runs what [test/module-test.json](test/module-test.json) lists: links, the Rust tests, the PAGING view (ten
modules, eight TALK keys, sixteen zone lamps) and `/api/paging` when the Tap answers.

## By hand

Start the Audio Tap (`http://localhost:8467`) and open the XTM, PLAYOUT → PAGING, and a place with PA zones
(MONITORING → LOUDSPEAKERS).

1. On station 1 click MIC: pick a microphone (an announcer turret's mic). Click ZONES: pick ALL.
2. Hold TALK: LIVE lights green, every zone lamp of the ZONES module lights, and after the chime the microphone is heard
   in every zone with the programme dipped. Let go: the lamps go out.
3. Station 2 on the same zones at priority 3, while station 1 talks: its QUEUE lamp lights amber; it starts when
   station 1 lets go.
4. Station 8 (SAFETY, priority 1) while another talks: it cuts in at once, red zone lamps; the cut station waits.
5. Put a WAV in `~/Music/Paging`: it shows on the MSG module; NEXT / BACK step, PLAY sends it once, chime first.
6. CLEAR ends every page.

## Test this repository alone

A clone of this repository is enough: the shared crates come from git. On Linux, first install `libasound2-dev libudev-dev pkg-config`.

```sh
cargo test --locked --manifest-path rust/Cargo.toml
```
