# Roblox `RunService` events

Extracted from the Roblox API dump downloaded from `https://raw.githubusercontent.com/MaximumADHD/Roblox-Client-Tracker/roblox/API-Dump.json` (snapshot commit `84e5cc5fd8405e75c9f8c70116e450aef327ff56`, committer date `2026-10-27T10:54:28Z`). The JSON says `Version: 1`; that is the dump/schema version. It does **not** include an engine/client build number or Luau language release, so the exact Roblox/Luau version corresponding to the dump is **not encoded and cannot be established from this file**.

The official Creator Hub page downloaded to [`spikes/roblox/RunService.md`](../spikes/roblox/RunService.md) has frontmatter `last_updated: 2026-10-30T19:55:53Z`. The API dump contains 10 `RunService` members of type `Event`. Reproduce the extracted signatures/security/thread-safety/tags with:

```sh
python3 spikes/roblox/extract_runservice.py
```

## Studio verification (2026-11-05, Studio 0.745.0.7451137)

Connecting each event from a server Script and from a client LocalScript settled the open questions:

| Event | Studio result | Exposed by Mint? |
|---|---|---|
| `Heartbeat`, `PreAnimation`, `PreSimulation`, `PostSimulation`, `Stepped` | connect on **both** sides, documented parameter arity | yes |
| `PreRender`, `RenderStepped` | connect **only on the client**; a server connect errors | yes (client-only in `data/events.json`) |
| `Misprediction` | **cannot connect at all** — capability `PluginOrOpenCloud`, even from a plugin-less game script. Never fires for user code. | **no, permanently** |
| `Rollback` | connects on **both** sides, but was **never observed firing** (including ordinary Play with movement) | **no, for now** |
| `RobloxGuiFocusedChanged` | not attempted (Roblox-internal security) | no |

Consequences: `Misprediction` must never be exposed — emitting `on Misprediction()` would compile and then fail at connect time in Studio. `Rollback` has the opposite problem: it connects but has no observed producer, so exposing it would hand users an event that never fires. Both stay out of `data/events.json` and the generated surface; revisiting `Rollback` requires a reproduction that shows it firing.

The table below includes all 10 events, not only the seven requested examples. “Tags” is the API-dump `Tags` array; an em dash means the member has no tags there. Security and thread-safety are also read from the dump. Availability is interpreted from the Creator Hub descriptions; the API dump itself has no client-only/server-only event tag.

| Event | Parameters (dump names and types) | Security | Thread safety | API tags | Client/server use (docs-based) |
|---|---|---|---|---|---|
| `Heartbeat` | `deltaTime: double` | `None` | `Unsafe` | — | Usable on client and server; standard frame event after physics. |
| `Misprediction` | `time: double`, `instances: Array`, `stats: Dictionary` | `None` | `Unsafe` | — | **Studio: connect fails** with capability `PluginOrOpenCloud`. Not usable from game code and never exposed by Mint. |
| `PostSimulation` | `deltaTimeSim: double` | `None` | `Unsafe` | — | Usable on client and server; standard simulation phase after physics. |
| `PreAnimation` | `deltaTimeSim: double` | `None` | `Unsafe` | — | Usable on client and server; no client-only restriction in the public description. |
| `PreRender` | `deltaTimeRender: double` | `None` | `Unsafe` | — | **Client-only, confirmed in Studio (0.745.0.7451137):** a server connect errors; Creator Hub also documents it as client-side. |
| `PreSimulation` | `deltaTimeSim: double` | `None` | `Unsafe` | — | Usable on client and server; standard simulation phase before physics. |
| `RenderStepped` | `deltaTime: double` | `None` | `Unsafe` | — | Client render event; replaced by `PreRender`. **Studio: client-only confirmed** (server connect errors). |
| `RobloxGuiFocusedChanged` | `isRobloxGuiFocused: bool` | `RobloxScriptSecurity` | `Unsafe` | — | Roblox-internal/client GUI event; unavailable to ordinary game scripts due to security. |
| `Rollback` | `time: double` | `None` | `Unsafe` | — | **Studio: connects on both sides but was never observed firing.** Not exposed until a reproduction shows a firing event. |
| `Stepped` | `time: double`, `deltaTime: double` | `None` | `Unsafe` | — | Usable on client and server; legacy pre-physics event, superseded by `PreSimulation`. |

## Documentation excerpts used for availability

- `PreRender`: the Creator Hub page states “As `PreRender` is client-side” and lists supported client script contexts.
- `RenderStepped`: fires before rendering and is superseded by `PreRender`; the classification as client-only follows its render-bound role and replacement event.
- `Heartbeat`, `PreAnimation`, `PreSimulation`, `PostSimulation`, and `Stepped`: documented as frame/simulation phases with no client-only restriction on their event descriptions. The API dump also gives them ordinary `Security: None` and no tags. Studio execution remains the final confirmation.
- `Misprediction` / `Rollback`: **settled by Studio**, not by docs. `Misprediction` cannot be connected (capability `PluginOrOpenCloud`); `Rollback` connects on both sides but no firing was ever observed. Neither is exposed.

Source links:

- API dump: <https://raw.githubusercontent.com/MaximumADHD/Roblox-Client-Tracker/roblox/API-Dump.json>
- Creator Hub reference: <https://create.roblox.com/docs/reference/engine/classes/RunService.md>
- Creator Hub reference update stamp: `2026-10-30T19:55:53Z`
