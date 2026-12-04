# Your first project

From nothing to a class that runs in Roblox Studio. You need `mint` on your `PATH` ([Install](./index)); the last two steps also need Rojo and luau-lsp.

This page is tested: the project's gate runs the commands below in an empty directory, writes the files exactly as shown, and compares the results with what the page says. If a step here stops working, the gate fails.

## 1. Create the project

```sh firstrun
mint init my-game
cd my-game
```

`mint init` writes a small project and never overwrites an existing file:

| File | What it is |
|---|---|
| `mint.config` | the project's settings: every key at its default, except `analyzer`, `definitions` and `typeStrict = true` |
| `default.project.json` | the Rojo project: where each output directory goes in the game |
| `src/Hello.mint` | a first class |
| `out/.luaurc` | makes luau-lsp check the output in strict mode; a build writes it again when it is missing |
| `definitions/globalTypes.d.luau` | Roblox's type definitions, for luau-lsp |
| `.gitignore` | ignores the output and the cache |

The [mint init in detail](./init) page covers the questions it asked, the flags and everything on disk; [Install the tools](./tools) explains the tools the steps below need and how to get them.

The class it wrote:

```mint check name=Hello project=first firstrun-same=src/Hello.mint
--!strict
className Hello

var message := "Hello, Mint!"

func GetMessage(): string
    return message
end
```

A `.mint` file is one class. This one has a field, `message`, and a method, `GetMessage`. Inside the method, `message` means the field of this object.

## 2. Build

```sh firstrun
mint build
```

```text firstrun-output
Compiled 1 class(es); reused 0 cached class(es); wrote 15 file(s).
out/shared/Mint/Explain.luau
out/shared/Mint/Mint.luau
out/shared/Mint/Object.luau
out/shared/Mint/Signal.luau
out/shared/Mint/vendor/LICENSE-SignalPlus.txt
out/shared/Mint/vendor/SignalPlus.luau
out/shared/Hello.luau
out/shared/Classes.luau
out/server/Classes.luau
out/client/Classes.luau
out/server/MintBootstrap.server.luau
out/client/MintBootstrap.client.luau
out/shared/MintBuildInfo.luau
Built 13 file(s).
```

Your class became `out/shared/Hello.luau`. It is in `shared` because it names no side, so both the server and the clients can use it. The rest is what a Mint project needs to run: the runtime modules it uses (`out/shared/Mint/`), a registry of the classes per side (`Classes.luau`) and the two scripts that start everything (`MintBootstrap`).

Open `out/shared/Hello.luau`. It is ordinary Luau, and `func GetMessage()` is on the same line as in your source. [How Mint compiles](../concepts/compilation) explains why.

## 3. Add a class of your own

Create `src/Greeter.mint`:

```mint check name=Greeter project=first firstrun=src/Greeter.mint
--!strict
@server
extends System
className Greeter
service Players

var Greeted: number = 0

on Startup()
    local hello = Hello.new()
    print(hello:GetMessage())
end

on Players.PlayerAdded(player: Player)
    Greeted += 1
    print("Welcome,", player.Name, "you are visitor", Greeted)
end
```

What is new here:

- `@server` puts the class on the server.
- `extends System` makes it a singleton: there is one `Greeter`, created at start-up, and you never call `new` on it.
- `service Players` lets the file use the Players service by name.
- `on Startup()` runs once when the game has started. `on Players.PlayerAdded(...)` runs for every player who joins.
- `Hello.new()` uses the other class. There is no import line: Mint finds classes by name.

Build again:

```sh firstrun
mint build
```

```text firstrun-tree=out
out/.luaurc
out/client/Classes.luau
out/client/MintBootstrap.client.luau
out/client/MintSchedule.luau
out/server/Classes.luau
out/server/Greeter.luau
out/server/MintBootstrap.server.luau
out/server/MintSchedule.luau
out/shared/Classes.luau
out/shared/Hello.luau
out/shared/Mint/Explain.luau
out/shared/Mint/Maid.luau
out/shared/Mint/Mint.luau
out/shared/Mint/MintSchedule.luau
out/shared/Mint/Object.luau
out/shared/Mint/Services.luau
out/shared/Mint/Signal.luau
out/shared/Mint/vendor/LICENSE-SignalPlus.txt
out/shared/Mint/vendor/LICENSE-Trove.txt
out/shared/Mint/vendor/SignalPlus.luau
out/shared/Mint/vendor/Trove.luau
out/shared/MintBuildInfo.luau
```

`Greeter.luau` is under `out/server`. The other new files are runtime modules the new class needs: a System handles events and owns a `maid`, so the build added the service access (`Services`), the cleanup container (`Maid`, with the Trove library it wraps and that library's license) and the schedule of start-up phases (`MintSchedule`). A build copies only the runtime modules a project uses.

If a build finds errors it prints all of them, each with the file, the line and what to do, and writes nothing. Try it: change `Hello.new()` to `Helo.new()` and build.

## 4. Check the types

Mint does not check types itself. `mint check` builds and then runs luau-lsp on the generated Luau, and reports what it finds at your `.mint` lines:

```sh firstrun needs=luau-lsp,rojo
mint check
```

```text firstrun-output
Mint check passed.
note: 15 known type errors in the unmodified vendored SignalPlus (out/shared/Mint/vendor/SignalPlus.luau) are not reported; see decisions D018 and D021
```

In a new project this prints no warning and no error. The `note:` line is about `SignalPlus`, the signal library Mint ships unchanged: luau-lsp finds 15 type errors in it at lines the project has on record. They are not about your code and you cannot fix them, so Mint counts them in that one line and reports none of them. The command exits with 0, also with `--deny-warnings`. A finding in your own code names your `.mint` file.

## 5. Into Roblox Studio

The quickest look: build a place file and open it.

```sh firstrun needs=rojo
rojo build default.project.json -o my-game.rbxlx
```

Open `my-game.rbxlx` in Roblox Studio and press Play. The Output window should show:

```text
Hello, Mint!
Welcome, YourName you are visitor 1
```

This last step, opening the file and reading the Output, is the one thing on this page that the gate cannot do, and this exact project has not been opened in Studio by anyone. The same mechanism (a bootstrap script that runs the start-up phases) was run in Studio with the project's examples; see the [verification status](../project/verification). For day-to-day work you would not rebuild a place file each time; see [Into Roblox Studio](./studio) for live sync.

## Where to go next

- [Project layout and builds](./layout): what is in the project and how to rebuild automatically.
- [Classes](../guide/classes): the first guide.
- [Coming from Luau](../guide/from-luau), if you already write Luau.
