# Roblox `RunService` events

Extracted from the Roblox API dump downloaded from `https://raw.githubusercontent.com/MaximumADHD/Roblox-Client-Tracker/roblox/API-Dump.json` (snapshot commit `84e5cc5fd8405e75c9f8c70116e450aef327ff56`, committer date `2026-10-27T10:54:28Z`). The JSON says `Version: 1`; that is the dump/schema version. It does **not** include an engine/client build number or Luau language release, so the exact Roblox/Luau version corresponding to the dump is **not encoded and cannot be established from this file**.

The official Creator Hub page downloaded to [`spikes/roblox/RunService.md`](../spikes/roblox/RunService.md) has frontmatter `last_updated: 2026-10-30T19:55:53Z`. The API dump contains 10 `RunService` members of type `Event`. Reproduce the extracted signatures/security/thread-safety/tags with:

```sh
python3 spikes/roblox/extract_runservice.py
```

The table below includes all 10 events, not only the seven requested examples. “Tags” is the API-dump `Tags` array; an em dash means the member has no tags there. Security and thread-safety are also read from the dump. Availability is interpreted from the Creator Hub descriptions; the API dump itself has no client-only/server-only event tag.

| Event | Parameters (dump names and types) | Security | Thread safety | API tags | Client/server use (docs-based) |
|---|---|---|---|---|---|
| `Heartbeat` | `deltaTime: double` | `None` | `Unsafe` | — | Usable on client and server; standard frame event after physics. |
| `Misprediction` | `time: double`, `instances: Array`, `stats: Dictionary` | `None` | `Unsafe` | — | Client-oriented: docs describe a received server state diverging from the client’s predicted state. The public page does not explicitly state server availability; treat as client-only pending Studio verification. |
| `PostSimulation` | `deltaTimeSim: double` | `None` | `Unsafe` | — | Usable on client and server; standard simulation phase after physics. |
| `PreAnimation` | `deltaTimeSim: double` | `None` | `Unsafe` | — | Usable on client and server; no client-only restriction in the public description. |
| `PreRender` | `deltaTimeRender: double` | `None` | `Unsafe` | — | **Client-only (explicit):** Creator Hub says it is client-side and usable from a `LocalScript`, client-required `ModuleScript`, or client `RunContext`. |
| `PreSimulation` | `deltaTimeSim: double` | `None` | `Unsafe` | — | Usable on client and server; standard simulation phase before physics. |
| `RenderStepped` | `deltaTime: double` | `None` | `Unsafe` | — | Client render event; replaced by `PreRender`. Treat as client-only. |
| `RobloxGuiFocusedChanged` | `isRobloxGuiFocused: bool` | `RobloxScriptSecurity` | `Unsafe` | — | Roblox-internal/client GUI event; unavailable to ordinary game scripts due to security. |
| `Rollback` | `time: double` | `None` | `Unsafe` | — | Client-oriented server-authority resimulation/rollback event; official page does not explicitly state server availability. Treat as client-only pending Studio verification. |
| `Stepped` | `time: double`, `deltaTime: double` | `None` | `Unsafe` | — | Usable on client and server; legacy pre-physics event, superseded by `PreSimulation`. |

## Documentation excerpts used for availability

- `PreRender`: the Creator Hub page states “As `PreRender` is client-side” and lists supported client script contexts.
- `RenderStepped`: fires before rendering and is superseded by `PreRender`; the classification as client-only follows its render-bound role and replacement event.
- `Heartbeat`, `PreAnimation`, `PreSimulation`, `PostSimulation`, and `Stepped`: documented as frame/simulation phases with no client-only restriction on their event descriptions. The API dump also gives them ordinary `Security: None` and no tags. Studio execution remains the final confirmation.
- `Misprediction` / `Rollback`: docs describe server-authority client prediction/rollback but do not explicitly mark the event side; this is intentionally called out as an uncertainty instead of claiming the API dump proves it.

Source links:

- API dump: <https://raw.githubusercontent.com/MaximumADHD/Roblox-Client-Tracker/roblox/API-Dump.json>
- Creator Hub reference: <https://create.roblox.com/docs/reference/engine/classes/RunService.md>
- Creator Hub reference update stamp: `2026-10-30T19:55:53Z`
