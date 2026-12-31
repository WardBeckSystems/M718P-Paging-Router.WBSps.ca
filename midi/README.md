# MIDI 2.0 profile: Paging-Router.WBSps.ca

Draft, under the development manufacturer identifier 7D. Written by `midi2_profiles.py` of the site building tools; do not edit by hand.

## Profile messages (universal System Exclusive sub-ID 2)

| Sub-ID | Message |
|---|---|
| `20` | Profile Inquiry |
| `21` | Reply to Profile Inquiry |
| `22` | Set Profile On |
| `23` | Set Profile Off |
| `24` | Profile Enabled Report |
| `25` | Profile Disabled Report |

## paging (bucket PLAYOUT, 15)

Profile `7D 00 00 0F 01`. Resources: ResourceList, DeviceInfo, X-State, X-ParameterList, X-Blocks, X-Blocks.

Blocks and connections: [BLOCKS.md](../BLOCKS.md).

The order is that of every control protocol of the Tap: the inputs, then the named parameters, then bare numbered controls.

### Inputs (source connected, signal state, level)

| Parameter | Kind |
|---|---|
| `inputs/paging/paging-read-N/source` | text |
| `inputs/paging/paging-read-N/state` | enum |
| `inputs/paging/paging-read-N/level_db` | number |
| `inputs/paging/paging-station-N-read-N/source` | text |
| `inputs/paging/paging-station-N-read-N/state` | enum |
| `inputs/paging/paging-station-N-read-N/level_db` | number |

### Parameters

| Parameter | Kind |
|---|---|
| `paging/station1/talk` | bool |
| `paging/station2/talk` | bool |
| `paging/station3/talk` | bool |
| `paging/station4/talk` | bool |
| `paging/station5/talk` | bool |
| `paging/station6/talk` | bool |
| `paging/station7/talk` | bool |
| `paging/station8/talk` | bool |

An input reads `null` when nothing is connected, `connected` when the Tap does not measure it, `silent` or `active` when it does. A level is given only while the state is `active`.
