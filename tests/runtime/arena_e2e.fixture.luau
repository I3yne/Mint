-- Run generated arena modules against one server and independent mock clients.
local fs = require("@lune/fs")
local process = require("@lune/process")
local task = require("@lune/task")
local Vector3 = require("@lune/roblox").Vector3
local createdParts = {}
local Instance = { new = function(className)
    local part = { ClassName = className, Destroyed = false, Destroy = function(self) self.Destroyed = true end }
    table.insert(createdParts, part)
    return part
end }
local DefaultPlayerGui = {}
local DefaultLocalPlayer = { PlayerGui = DefaultPlayerGui }
function DefaultLocalPlayer:WaitForChild(name) assert(name == "PlayerGui"); return self.PlayerGui end
local DefaultPlayers = { LocalPlayer = DefaultLocalPlayer }
local DefaultEnum = { PartType = { Ball = "Ball" }, TextXAlignment = { Left = "Left" }, UserInputType = { MouseButton1 = "mouse" }, KeyCode = { ButtonR2 = "r2", R = "r", ButtonY = "y" } }
local root = assert(process.env.MINT_ARENA_ROOT) .. "/out/"
local function load(path, imports, extras)
    local env = extras or {}
    env.Vector3 = Vector3
    env.Instance = Instance
    env.workspace = env.workspace or {}
    env.Enum = env.Enum or DefaultEnum
    env.UDim2 = env.UDim2 or { new = function(...) return table.pack(...) end }
    env.Color3 = env.Color3 or { new = function(...) return table.pack(...) end }
    env.game = env.game or { GetService = function(_, name) if name == "Players" then return DefaultPlayers end; return {} end }
    env.require = function(name) return assert(imports[name], tostring(name)) end
    env.task = env.task or { spawn = function(fn, ...) local co = coroutine.create(fn); assert(coroutine.resume(co, ...)); return co end, wait = function() coroutine.yield() end }
    env.task.delay = env.task.delay or function(_, fn) fn() end
    local source = fs.readFile(path)
    local control = process.env.MINT_ARENA_CONTROL
    local replacements = {
        unit = { "if not WaveSystem.playing or not ArenaMath.IsValidDirection(shot.direction, 0.02) then return end", "if not WaveSystem.playing then return end", "server/ArenaRemote.luau" },
        dead = { "enemy.hp > 0 and ArenaMath.RaySphere", "ArenaMath.RaySphere", "server/ArenaRemote.luau" },
        range = { "enemy.position, 2, 100)", "enemy.position, 2, 1000)", "server/ArenaRemote.luau" },
        nan = { "if direction.X ~= direction.X or direction.Y ~= direction.Y or direction.Z ~= direction.Z then return false end", "if false then return false end", "shared/ArenaMath.luau" },
        origin = { 'hasExactFields(shot, { "direction" })', 'hasExactFields(shot, { "direction", "origin" })', "shared/ArenaRemoteRemotes.luau" },
        spam = { "rate = 5,", "rate = 6,", "shared/ArenaRemoteRemotes.luau" },
        score = { "ScoreSystem.score += amount", "ScoreSystem.score += 0", "server/ScoreSystem.luau" },
        ["restart-open"] = { "if ScoreSystem.phase ~= MatchPhase.Won and ScoreSystem.phase ~= MatchPhase.Lost then return end", "if false then return end", "server/WaveSystem.luau" },
        ["restart-stale"] = { "function WaveSystem.RestartMatch()\n    if ScoreSystem.phase ~= MatchPhase.Won and ScoreSystem.phase ~= MatchPhase.Lost then return end\n    WaveSystem.Reset()\n    PlayerStateSystem.ResetMatchStats()\n    WaveSystem.playing = true\n    WaveSystem.elapsed = 0\n    ScoreSystem.BeginMatch()\n    WaveSystem.StartNextWave()\nend", "function WaveSystem.RestartMatch()\n    if ScoreSystem.phase ~= MatchPhase.Won and ScoreSystem.phase ~= MatchPhase.Lost then return end\n    WaveSystem.Reset()\n    PlayerStateSystem.ResetMatchStats()\n    WaveSystem.playing = true\n    WaveSystem.elapsed = 0\n    ScoreSystem.BeginMatch()\n    WaveSystem.StartNextWave()\n    WaveSystem.enemies[1]:SetPosition(Vector3.new(0, 0, 0))\nend", "server/WaveSystem.luau" },
        ["restart-reset"] = { "state:Reset()", "state.alive = state.alive", "server/PlayerStateSystem.luau" },
        ["no-loss"] = { "if math.sqrt(x * x + z * z) <= 1.5 then", "if false then", "server/WaveSystem.luau" },
    }
    local mutation = replacements[control]
    if mutation and string.find(path, mutation[3], 1, true) then
        local i, j = string.find(source, mutation[1], 1, true)
        assert(i, "control mutation target missing: " .. control)
        source = string.sub(source, 1, i - 1) .. mutation[2] .. string.sub(source, j + 1)
    end
    local chunk = assert(loadstring(source))
    setfenv(chunk, setmetatable(env, { __index = getfenv() }))
    return chunk()
end
local function signal()
    local callbacks = {}
    return { Connect = function(_, fn) local h = { fn = fn }; table.insert(callbacks, h); return { Disconnect = function() h.fn = nil end } end,
        Fire = function(_, ...) for _, h in callbacks do if h.fn then h.fn(...) end end end,
        Destroy = function() table.clear(callbacks) end }
end
local Signal = { new = signal }
local Maid = { new = function() local connections = {}; return {
    Connect = function(_, event, fn) table.insert(connections, event:Connect(fn)) end,
        Clean = function() for _, c in connections do c:Disconnect() end end,
        Destroy = function(self) self:Clean() end,
    } end }
local Object = load("runtime/Object.luau", {})
local Pool = load("runtime/Pool.luau", {})
local Phase = load(root .. "shared/MatchPhase.luau", {})
local callbacks, serverReady = {}, nil
local remote = { OnServerEvent = { Connect = function(_, fn) serverReady = fn; return { Disconnect = function() end } end } }
function remote:FireClient(player, ops) assert(callbacks[player])(ops) end
local folder = { FindFirstChild = function() return remote end }
local storage = { FindFirstChild = function() return folder end }
local heartbeat = { Connect = function() return { Disconnect = function() end } end }
local serverServices = { get = function(name)
    if name == "RunService" then return { IsServer = function() return true end, Heartbeat = heartbeat } end
    if name == "ReplicatedStorage" then return storage end
    return {}
end }
local function replication(services)
    return load("runtime/Replication.luau", { Services = services, Signal = Signal }, { script = { Parent = { Services = "Services", Signal = "Signal" } }, warn = function() end })
end
local server = replication(serverServices)
local Mint = load("runtime/Mint.luau", { Signal = Signal }, { script = { Parent = { Signal = "Signal" } } })
local scheduledBatches = {}
local Scheduler = { configure = function() end, leakReport = function() end,
    register = function(event, _, host, method) local batch = { event = event, host = host, method = method, instances = {} }; table.insert(scheduledBatches, batch); return batch end,
    add = function(batch, instance) batch.host[batch.method](instance, 0.1); table.insert(batch.instances, instance) end,
    tick = function(event, dt) for _, batch in scheduledBatches do if batch.event == event then for _, instance in batch.instances do if Object.is(instance) then batch.host[batch.method](instance, dt) end end end end end }
local ArenaMath = load(root .. "shared/ArenaMath.luau", { ["./Mint/Object"] = Object })
local nan = 0 / 0
assert(not ArenaMath.IsValidDirection({ X = nan, Y = 0, Z = -1, Magnitude = 1 }, 0.02), "NaN direction is rejected")
local PlayerPositions = load(root .. "server/PlayerPositions.luau", { ["../shared/Mint/Object"] = Object })
local shared = { ["../shared/ArenaMath"] = ArenaMath, ["./PlayerPositions"] = PlayerPositions,
    ["../shared/Mint/Object"] = Object, ["../shared/Mint/Pool"] = Pool,
    ["../shared/Mint/Mint"] = Mint, ["../shared/Mint/Replication"] = server,
    ["../shared/Mint/Signal"] = Signal, ["../shared/Mint/Scheduler"] = Scheduler,
    ["../shared/Mint/MintSchedule"] = {}, ["../shared/MatchPhase"] = Phase }
shared["./Health"] = load(root .. "server/Health.luau", {})
shared["./Movement"] = load(root .. "server/Movement.luau", {})
shared["../shared/Damageable"] = load(root .. "shared/Damageable.luau", {})
shared["./PlayerState"] = load(root .. "server/PlayerState.luau", shared)
local preexistingPlayer = { UserId = 9001 }
local playerList = { preexistingPlayer }
local players = { GetPlayers = function() return playerList end, PlayerAdded = signal(), PlayerRemoving = signal() }
local playerStateSystem = load(root .. "server/PlayerStateSystem.luau", {
    ["./PlayerState"] = shared["./PlayerState"], ["../shared/Mint/Maid"] = Maid,
}, { game = { GetService = function(_, name) assert(name == "Players"); return players end } })
shared["./PlayerStateSystem"] = playerStateSystem
shared["./Enemy"] = load(root .. "server/Enemy.luau", shared)
shared["./Projectile"] = load(root .. "server/Projectile.luau", shared)
shared["./ScoreSystem"] = load(root .. "server/ScoreSystem.luau", shared)
shared["./WaveSystem"] = load(root .. "server/WaveSystem.luau", shared)
shared["../shared/Shot"] = load(root .. "shared/Shot.luau", {})
local lobby = load(root .. "server/LobbySystem.luau", shared, { game = { GetService = function(_, name) assert(name == "Players"); return players end } })
local controls = load(root .. "server/ArenaRemote.luau", shared)
server.start({ folder = "MintRemotes", audit = 0 })
playerStateSystem.__mint_phase_Startup()
assert(playerStateSystem.Find(preexistingPlayer.UserId) ~= nil, "startup snapshots players already connected before System startup")
playerList = {}
players.PlayerAdded:Fire(preexistingPlayer)
assert(#playerStateSystem.states == 1, "duplicate PlayerAdded is idempotent")
table.remove(playerList, 1)
players.PlayerRemoving:Fire(preexistingPlayer)
assert(#playerStateSystem.states == 0, "preexisting player cleanup is symmetric")
local function connect(userId)
    local player = { UserId = userId or (#playerList + 1), Character = { FindFirstChild = function(_, name)
        assert(name == "HumanoidRootPart")
        return { Position = Vector3.new(0, 0, 0) }
    end } }
    table.insert(playerList, player)
    players.PlayerAdded:Fire(player)
    local clientRemote = { OnClientEvent = { Connect = function(_, fn) callbacks[player] = fn; return { Disconnect = function() callbacks[player] = nil end } end }, FireServer = function() serverReady(player) end }
    local clientFolder = { FindFirstChild = function() return clientRemote end }
    local clientStorage = { FindFirstChild = function() return clientFolder end }
    local services = { get = function(name)
        if name == "RunService" then return { IsServer = function() return false end } end
        if name == "ReplicatedStorage" then return clientStorage end
        return {}
    end }
    local rep = replication(services)
    local binding = load("runtime/Binding.luau", {})
    local tree = { SharedContent = { Mint = { Replication = "rep" }, MatchPhase = "phase" } }
    local facadeEnv = { game = { GetService = function() return tree end } }
    local enemy = load(root .. "shared/EnemyReplica.luau", { rep = rep }, facadeEnv)
    local score = load(root .. "shared/ScoreSystemReplica.luau", { rep = rep, phase = Phase }, facadeEnv)
    local playerState = load(root .. "shared/PlayerStateReplica.luau", { rep = rep }, facadeEnv)
    local imports = { ["../shared/EnemyReplica"] = enemy, ["../shared/ScoreSystemReplica"] = score, ["../shared/MatchPhase"] = Phase,
        ["../shared/PlayerStateReplica"] = playerState,
        ["../shared/Mint/Object"] = Object, ["../shared/Mint/Maid"] = Maid, ["../shared/Mint/Binding"] = binding,
        ["../shared/Mint/Scheduler"] = Scheduler, ["../shared/Mint/MintSchedule"] = {}, ["../shared/Mint/Mint"] = Mint,
        ["../shared/Mint/Pool"] = Pool }
    local enemyViewClass = load(root .. "client/EnemyView.luau", imports)
    imports["./EnemyView"] = enemyViewClass
    imports["./PlayerStateView"] = load(root .. "client/PlayerStateView.luau", imports)
    local clientEffectClass = load(root .. "client/ClientEffect.luau", imports)
    imports["./ClientEffect"] = clientEffectClass
    local hud = load(root .. "client/Hud.luau", imports)
    local input = { Shoot = signal(), Restart = signal(), Respawn = signal(), bind = function() end }
    imports["./Mint/Input"] = input
    -- Exercise the generated remote spec and validator through a mock transport.
    -- Net's actual transport/rate implementation is covered separately by its runtime suite.
    local handlers, counts = {}, {}
    local network = { currentPlayer = player }
    function network.handle(spec, handler, arity) handlers[spec.name] = { spec = spec, handler = handler, arity = arity } end
    function network.fireServer(spec, ...)
        local args = table.pack(...)
        local entry = assert(handlers[spec.name])
        if args.n ~= entry.arity or not spec.validate(args) then return false end
        counts[spec.name] = (counts[spec.name] or 0) + 1
        if counts[spec.name] > spec.rate then return false end
        entry.handler(network.currentPlayer, ...)
        return true
    end
    function network.nextWindow() table.clear(counts) end
    local remoteTree = { SharedContent = { Mint = { Net = "net" }, Shot = "shot" } }
    local remotes = load(root .. "shared/ArenaRemoteRemotes.luau", { net = network, shot = shared["../shared/Shot"] }, { game = { GetService = function() return remoteTree end } })
    remotes.register(controls)
    imports["../shared/ArenaRemoteRemotes"] = remotes
    local inputSystem = load(root .. "client/ArenaInput.luau", imports, {
        Enum = { UserInputType = { MouseButton1 = "mouse" }, KeyCode = { ButtonR2 = "r2", R = "r", ButtonY = "y" } },
        workspace = { CurrentCamera = { CFrame = { LookVector = Vector3.new(0, 0, -1), Position = Vector3.new(0, 0, 0) } } },
    })
    inputSystem.__mint_phase_Startup()
    hud.__mint_phase_Startup()
    binding.start()
    rep.start({ folder = "MintRemotes" })
    return { player = player, rep = rep, binding = binding, enemy = enemy, score = score, playerState = playerState, enemyViewClass = enemyViewClass, clientEffectClass = clientEffectClass, hud = hud, input = input, network = network, remotes = remotes }
end
local alice = connect()
local function enemyViews(client)
    local result = {}
    for _, view in ipairs(client.binding.liveViews()) do if client.enemyViewClass.is(view) then table.insert(result, view) end end
    return result
end
local function playerStateViews(client)
    local result = {}
    for _, view in ipairs(client.binding.liveViews()) do if not client.enemyViewClass.is(view) then table.insert(result, view) end end
    return result
end
lobby.__mint_static_handlers[1].run(0.1)
assert(not shared["./WaveSystem"].playing and shared["./ScoreSystem"].phase == "Lobby" and alice.score.phase == "Lobby", "one player stays in lobby")
local bob = connect()
lobby.__mint_static_handlers[1].run(0.1)
server.flush()
assert(alice.playerState.count() == 2 and bob.playerState.count() == 2, "join creates one replicated player state per player")
for _, client in { alice, bob } do
    assert(client.hud.ready and client.hud.wave == 1 and client.score.phase == "Playing", "match starts after two players")
    assert(client.hud.screen and client.hud.scoreLabel and client.hud.waveLabel and client.hud.phaseLabel and string.find(client.hud.phaseLabel.Text, "Playing", 1, true), "code-built HUD displays match state")
    assert(client.enemy.count() == 1 and #enemyViews(client) == 1 and #playerStateViews(client) == 2, "enemy Part view and per-player state views created")
    assert(enemyViews(client)[1].visual and enemyViews(client)[1].visual.ClassName == "Part", "enemy binding constructs a Part")
end
local playingEnemyId = alice.enemy.getAll()[1].Id
alice.network.nextWindow()
alice.input.Restart:Fire(true)
shared["./WaveSystem"].RestartMatch()
server.flush()
assert(shared["./ScoreSystem"].phase == "Playing" and shared["./ScoreSystem"].wave == 1 and alice.enemy.getAll()[1].Id == playingEnemyId, "Restart is rejected while Playing")
local enemy = shared["./WaveSystem"].enemies[1]
local firstView = enemyViews(alice)[1]
local firstPart = firstView.visual
local startX = firstPart.Position.X
enemy:SetPosition(Vector3.new(10, 0, -5))
task.wait(0.08)
server.flush()
Scheduler.tick("Heartbeat", 0.01)
assert(firstPart.Position.X > startX and firstPart.Position.X < 10, "client Part interpolates toward replicated position")
enemy:SetPosition(Vector3.new(0, 0, -5))
task.wait(0.08)
server.flush()
Scheduler.tick("Heartbeat", 0.01)
local beforeEffectEnemyHp = enemy.hp
local beforeEffectScore = shared["./ScoreSystem"].score
local isolatedEffect = alice.clientEffectClass.new()
isolatedEffect:Play(Vector3.new(0, 0, 0), Vector3.new(0, 0, -1))
assert(enemy.hp == beforeEffectEnemyHp and shared["./ScoreSystem"].score == beforeEffectScore, "client effect cannot mutate replicated server state")
assert(#alice.enemy.getAll() == 1 and firstPart and firstPart.ClassName == "Part", "client effect is local-only while view remains")
assert(alice.clientEffectClass.__pool:Available() >= 1, "client effect object returns to its pool")
assert(not alice.remotes.Shoot({ direction = "bad" }), "generated validator rejects invalid shot")
assert(not alice.remotes.Shoot({ direction = Vector3.new(0, 0, -1), origin = Vector3.new(0, 0, 0) }), "origin is not an accepted client field")
alice.network.nextWindow()
alice.remotes.Shoot({ direction = Vector3.new(0, 0, -2) })
assert(enemy.hp == 100, "non-unit direction rejected by server")
alice.network.nextWindow()
alice.remotes.Shoot({ direction = Vector3.new(0 / 0, 0, -1) })
assert(enemy.hp == 100, "NaN direction rejected by server")
-- Out-of-range origin comes from the server's PlayerPositions seam, never the shot.
alice.player.Character = { FindFirstChild = function() return { Position = Vector3.new(0, 0, 200) } end }
alice.network.nextWindow()
alice.remotes.Shoot({ direction = Vector3.new(0, 0, -1) })
assert(enemy.hp == 100, "out-of-range shot rejected")
alice.player.Character = { FindFirstChild = function() return { Position = Vector3.new(0, 0, 0) } end }
enemy:SetHp(0)
alice.network.nextWindow()
alice.remotes.Shoot({ direction = Vector3.new(0, 0, -1) })
assert(enemy.hp == 0, "dead enemy hp changed: " .. tostring(enemy.hp))
assert(alice.hud.score == 0, "dead enemy awarded score: " .. tostring(alice.hud.score))
enemy:SetHp(100)
alice.network.nextWindow()
for _ = 1, 5 do alice.input.Shoot:Fire(true) end
alice.input.Shoot:Fire(true) -- exceeds five shots per window
assert(shared["./WaveSystem"].enemies[1].hp == 50, "shot rate limit blocks excess")
alice.network.nextWindow()
for _ = 1, 5 do alice.input.Shoot:Fire(true) end
server.flush()
for _, client in { alice, bob } do
    assert(client.hud.score == 1 and client.hud.wave == 2 and client.enemy.count() == 1 and #enemyViews(client) == 1 and #playerStateViews(client) == 2, "wave clear starts next wave and replicates score")
    assert(firstPart.Destroyed, "destroying enemy cleans its client Part")
end
shared["./WaveSystem"].__mint_static_handlers[1].run(0.01)
server.flush()
local function stateFor(client, id)
    for _, replica in ipairs(client.playerState.getAll()) do
        if replica.userId == id then return replica end
    end
    return nil
end
local function stateViewFor(client, id)
    for _, view in ipairs(playerStateViews(client)) do
        if view.target.userId == id then return view end
    end
    return nil
end
local oldReplica = assert(stateFor(alice, bob.player.UserId), "B state exists on A")
local oldReplicaId = oldReplica.Id
players.PlayerRemoving:Fire(bob.player)
server.flush()
for _, client in { alice, bob } do
    assert(client.playerState.count() == 1 and client.playerState.getById(oldReplicaId) == nil, "B leaving destroys its state on remaining and departed clients")
end
local late = connect()
server.flush()
assert(late.hud.ready and late.hud.score == 1 and late.hud.wave == 2 and late.enemy.count() == 1, "C late join gets current match snapshot")
assert(late.playerState.count() == 2 and #playerStateSystem.states == 2, "C snapshots only current server players")
for _, client in { alice, late } do
    assert(client.playerState.count() == 2 and stateFor(client, alice.player.UserId) and stateFor(client, late.player.UserId), "C state and A state agree on late client and server")
    assert(client.playerState.count() == #playerStateSystem.states, "C's replicated player-state count matches server")
end
local rejoin = connect(bob.player.UserId)
server.flush()
assert(rejoin.playerState.count() == 3, "same UserId rejoin creates fresh state snapshot")
for _, client in { alice, bob, late, rejoin } do
    local replica = assert(stateFor(client, bob.player.UserId), "rejoined B state visible on every client")
    assert(replica.Id ~= oldReplicaId and replica.score == 0 and replica.alive, "rejoin state is a clean new object")
end
local function clearWave()
    alice.network.nextWindow()
    for _ = 1, 5 do alice.input.Shoot:Fire(true) end
    alice.network.nextWindow()
    for _ = 1, 5 do alice.input.Shoot:Fire(true) end
    server.flush()
end
clearWave()
assert(shared["./ScoreSystem"].score == 2 and shared["./ScoreSystem"].phase == "Playing" and shared["./ScoreSystem"].wave == 3, "second clear advances to final wave")
local finalEnemyId = alice.enemy.getAll()[1].Id
clearWave()
assert(shared["./ScoreSystem"].phase == "Won" and shared["./ScoreSystem"].score == 3 and not shared["./WaveSystem"].playing, "all waves cleared wins match")
server.flush()
for _, client in { alice, bob, late, rejoin } do
    assert(client.score.phase == "Won" and client.enemy.count() == 0 and #enemyViews(client) == 0, "win reaches all clients and clears enemy views")
    local stateView = assert(stateViewFor(client, alice.player.UserId), "rejoined player state view remains on each client")
    assert(stateView.displayedScore == stateView.target.score and stateView.target.score == stateFor(client, alice.player.UserId).score, "per-player score view follows authoritative replicated state after B leave/rejoin")
end
alice.network.nextWindow()
alice.input.Restart:Fire(true)
local restartedEnemy = assert(shared["./WaveSystem"].enemies[1], "restart spawns a fresh enemy")
server.flush()
local restartedReplica = assert(alice.enemy.getAll()[1], "fresh enemy reaches client snapshot")
assert(shared["./ScoreSystem"].phase == "Playing" and shared["./ScoreSystem"].wave == 1 and shared["./ScoreSystem"].score == 0, "won match restarts with defined Playing state and reset score")
assert(restartedReplica.Id ~= finalEnemyId and restartedReplica.hp == 100 and #shared["./WaveSystem"].enemies == 1, "restart uses a new full-health enemy")
for _, client in { alice, bob, late, rejoin } do
    for _, userId in { alice.player.UserId, bob.player.UserId, late.player.UserId } do
        local state = assert(stateFor(client, userId), "fresh match retains player-state objects")
        assert(state.score == 0 and state.alive, "restart resets per-player match stats")
    end
end
local resumedId = restartedReplica.Id
local waveHeartbeat = shared["./WaveSystem"].__mint_static_handlers[1].run
waveHeartbeat(1 / 30)
assert(shared["./ScoreSystem"].phase == "Playing" and shared["./WaveSystem"].playing and alice.enemy.getAll()[1].Id == resumedId, "restart survives its first tick without stale-loss state")
local noShotTicks = 0
while shared["./ScoreSystem"].phase == "Playing" and noShotTicks < 120 do
    waveHeartbeat(1 / 30)
    noShotTicks += 1
end
local noShotSeconds = noShotTicks / 30
assert(shared["./ScoreSystem"].phase == "Lost" and not shared["./WaveSystem"].playing, "no-shot match eventually loses")
assert(noShotSeconds > 0 and noShotSeconds <= 2, "no-shot loss is bounded; observed seconds=" .. tostring(noShotSeconds))
print(string.format("arena no-shot loss observed %.3fs (%d ticks)", noShotSeconds, noShotTicks))
alice.network.nextWindow()
alice.input.Restart:Fire(true)
assert(shared["./ScoreSystem"].phase == "Playing" and shared["./ScoreSystem"].wave == 1, "lost match restarts cleanly")
shared["./WaveSystem"].__mint_phase_Shutdown()
playerStateSystem.__mint_phase_Shutdown()
server.flush()
for _, client in { alice, bob, late, rejoin } do assert(client.enemy.count() == 0 and #client.binding.liveViews() == 0, "shutdown cleans views") end
print("arena server, two clients, late join, leave/rejoin, win, loss and restart passed")
