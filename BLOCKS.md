# Block diagrams: Paging-Router.WBSps.ca

Written from `blocks.json` by `tools/block_diagrams.py`; do not edit by hand. Solid lines: audio or data. Dotted lines: side chain or control.

## M718P STATION Page Station (eight)

Read from: [rust/src/lib.rs](rust/src/lib.rs), [rust/src/engine.rs](rust/src/engine.rs), [rust/src/router.rs](rust/src/router.rs)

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

| Block | Role | What it does | Parameters |
|---|---|---|---|
| MIC | input | The picked flow, its channels averaged to mono, 48 kHz | – |
| TALK KEY | control | Asks a page for the station's zones at priority 1 to 4 | `paging/station1/talk` `paging/station2/talk` `paging/station3/talk` `paging/station4/talk` `paging/station5/talk` `paging/station6/talk` `paging/station7/talk` `paging/station8/talk` |
| LIVE LIMIT | switch | The voice passes while the page is live, at most 120 s | – |

## M718P MESSAGES Stored Messages

Read from: [rust/src/message.rs](rust/src/message.rs), [rust/src/router.rs](rust/src/router.rs)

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

| Block | Role | What it does | Parameters |
|---|---|---|---|
| MESSAGE FILES | store | Sound files under Music/Paging | – |
| DECODE MONO | processor | Channels averaged | – |
| RESAMPLE | processor | To 48 kHz by linear interpolation | – |
| PLAY KEY | control | Asks a page for a zone group at priority 1 to 4 | – |

## M718P ZONES Paging Zones (sixteen) and queue

Read from: [rust/src/router.rs](rust/src/router.rs), [rust/src/engine.rs](rust/src/engine.rs)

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

| Block | Role | What it does | Parameters |
|---|---|---|---|
| PRIORITY QUEUE | control | By priority then time; priority 1 cuts lower pages; others wait for free zones, dropped after 30 s | – |
| CHIME | generator | 783.99 Hz then 523.25 Hz, 450 ms each, -12 dBFS, 5 ms attack, exponential decay; then the page | – |
| FADE IN | gain | First 96 samples (2 ms) of a page | – |
| INTERCOM ZONE KEY | input | Flows wbs-coms-zone1 to 16 | – |
| ZONE SWITCH | switch | A zone takes its page, else its intercom flow | – |
| ZONE 1-16 OUT | output | Sixteen mono flows; busy lamps as tallies | – |
