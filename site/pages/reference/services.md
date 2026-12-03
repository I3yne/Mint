---
title: Roblox services
outline: [2, 3]
---

# Roblox services

A `service` header tells the compiler which Roblox services this class uses by name. What it gives you:

- the names become local variables bound with `game:GetService("Name")` at the top of the generated module, so the generated Luau needs no `GetService` calls inside your code;
- the names are checked **at build time** against the list the compiler embeds (see [Which names are accepted](#accepted-names)) — a misspelled or unknown name is a build error, not a run-time surprise;
- the class's side is checked against each name's side — a client class may not declare a server-only service ([MINT0901](./errors#MINT0901)) and the reverse ([MINT0902](./errors#MINT0902));
- the language server offers the names in the declaration through completion.

A service is an engine singleton of the game. It is not downloaded, synced or declared anywhere else in your project, and it is never listed in `mint-packages.json` — that is what [packages](../concepts/packages) are for. See [Services vs packages](#services-vs-packages).

## Declaring services {#declaring-services}

One per line is the usual form; names may be separated by commas:

```mint check id=services-one-name
--!strict
@server
className FrontDesk

service Players, RunService

func Ping()
    print("ok")
end
```

The block form declares the same names inside braces. A trailing comma is allowed, comments may sit next to an entry, and an empty block declares nothing:

```mint check id=services-block
--!strict
@server
className LobbyHud

service {
    Players, -- the roster
    RunService,
}

func Ping()
    print("ok")
end
```

The order does not matter and the declaration is per class: two classes in two files each declare the services they use. The generated module binds each declared name, for example `Players = game:GetService("Players")`, before the class body.

Mint's keywords are contextual: `service` only has this meaning on a top-level line of a class. `local service = 1` inside a method is ordinary Luau. See [Keywords and annotations](./keywords#service).

## Which names are accepted {#accepted-names}

Mint does not ask Roblox at build time. The compiler consults a fixed list that is embedded in the binary (`crates/mint-core/src/sides.rs` reading `data/sides.json` of the repository), generated from one snapshot of Roblox's API dump (`spikes/roblox/API-Dump.json`; snapshot commit `84e5cc5fd8405e75c9f8c70116e450aef327ff56`, 2026-10-27, schema version 1, status `initial, revisit`).

- **344 service names** are listed as acceptable.
- **335 of them are marked available on both sides**; **5 are server-only** — `DataStoreService`, `MemoryStoreService`, `MessagingService`, `ServerScriptService`, `ServerStorage` — and **4 are client-only** — `ContextActionService`, `GuiService`, `StarterGui`, `UserInputService`.
- Only **6** entries were verified in Roblox Studio for lookup on both sides — `RunService`, `Players`, `UserInputService`, `ContextActionService`, `ServerStorage` and `ReplicatedStorage` (GetService succeeded; Studio `0.745.0.7451137`). The side assignment of the other 338 entries comes from the API dump alone and is marked unverified.
- The list is the whole story for Mint's build checks. A service that Roblox added after the snapshot, or one this snapshot omitted, is rejected as unknown even though it may exist — regenerate `data/sides.json` from a current API dump rather than argue with the error message.
- The build checks **existence of the name** and **the name's side**. It does not and cannot check that the service is usable for your purpose (permissions, `DataStoreService` being API-enabled, network access, and so on). Those failures appear when the game runs.

## Side rules {#side-rules}

A class's side comes from its first lines: `@server` or `@client`; a class without either takes `defaultSide` from `mint.config` (`shared` by default). See [Sides](./language#sides) and [mint.config](./config).

Using a server-only service from a client or shared class:

```mint error=MINT0901 id=services-server-only
--!strict
@client
className DataVault

service DataStoreService

func Nothing()
end
```

```text diagnostic=services-server-only
error[MINT0901]: service 'DataStoreService' requires the server side
 --> src/DataVault.mint:5:9
  |
5 | service DataStoreService
  |         ^^^^^^^^^^^^^^^^
  |
  = help: move this class to the required side

error: 1 error reported
```

Using a client-only service from a server or shared class:

```mint error=MINT0902 id=services-client-only
--!strict
@server
className Controls

service UserInputService

func Nothing()
end
```

```text diagnostic=services-client-only
error[MINT0902]: service 'UserInputService' requires the client side
 --> src/Controls.mint:5:9
  |
5 | service UserInputService
  |         ^^^^^^^^^^^^^^^^
  |
  = help: move this class to the required side

error: 1 error reported
```

`shared` classes follow the same rule as the producing side: a shared class may declare shared services only; a server-only service declaration is rejected in a shared class exactly as in a client class, and likewise for client-only names.

## When Mint rejects a declaration {#rejections}

**Unknown name.** The name is not in the list — most often a typo:

```mint error=MINT0320 id=services-unknown
--!strict
@server
className FrontDesk

service Playerss

func Ping()
end
```

```text diagnostic=services-unknown
error[MINT0320]: unknown Roblox service 'Playerss'
 --> src/FrontDesk.mint:5:9
  |
5 | service Playerss
  |         ^^^^^^^^
  |
  = possible causes (Mint cannot tell which applies; check each):
    - the name is misspelled
    - the local, member or class has not been declared
    - the class exists but is not visible from this side
    - it is a Roblox global or service that Mint's data does not list

error: 1 error reported
```

`MINT0320` is a *probable* diagnostic: Mint cannot tell whether the name is misspelled, belongs to a class declared elsewhere, is invisible from this side, or is simply not in Mint's snapshot of Roblox's data. There is no auto-fix; the possible causes are printed so you can check each.

**A file-local binding of the same name.** A top-level `local` with the same name in the same file would shadow the service inside the class:

```mint error=MINT0311 id=services-conflict
--!strict
@server
className FrontDesk

service Players

local Players = 42

func Ping()
end
```

```text diagnostic=services-conflict
error[MINT0311]: service 'Players' conflicts with a file-local binding
 --> src/FrontDesk.mint:5:9
  |
5 | service Players
  |         ^^^^^^^
  |
  = help: rename the local or remove the explicit service declaration

error: 1 error reported
```

`MINT0311` is *definite*: rename one of the two, or remove the declaration and call `GetService` yourself inside the body.

## Services vs packages {#services-vs-packages}

| | Roblox service | Mint package |
|---|---|---|
| What it is | Singleton owned by the engine, reached with `game:GetService` | Ordinary Luau module in your project, reached with a mapping |
| Declared in | The `service` header (this page) | `mint-packages.json`, declared in code with `package` |
| Availability | Every place, no install step | Files on disk; synced from Wally or placed by hand |
| Names Mint knows | The embedded list (`data/sides.json`) | Whatever the mapping declares (readers are strict) |
| Build-time check | Name exists and side matches | Entry exists, file exists, side matches |
| Cross-talk | A package alias that equals a service name is rejected ([MINT1603](./errors#MINT1603)) | A service name in the alias position is rejected ([MINT1603](./errors#MINT1603)) |

They are both declared in the header area of a class, in any order, one line each or in block form. See [Packages](../concepts/packages) and the [packages reference](./packages).

## How completion behaves {#completion}

In the mint language server, after `service ` and on every line inside a `service { }` block (including after a comma on the same line and on an empty line), completion offers the Roblox services valid for the class's side: the shared services plus the side's own set, with the class's side deciding (client class → client set, server class → server set; shared → the shared set). A name already declared in the file is not offered again, and names that cannot be valid services (for example `ClassName`) are never offered. This is covered by the LSP's protocol tests, not by an editor session recorded in Studio; treat the exact wording of the menu entries as editor-specific.

## What has been verified {#verified}

- The six services named above: `GetService` succeeded on both sides in Roblox Studio `0.745.0.7451137` (recorded as S13 in the repository's records). Source: `data/sides.json`, `notes.services`.
- The build-time side check and the two error messages on this page were reproduced with the compiler this site is built with; the example blocks above are checked by the docs gate.
- The other 338 service entries, and all side assignments other than the six above: unverified; from the API dump snapshot only.

See [What is verified](../project/verification) for the overall picture.
