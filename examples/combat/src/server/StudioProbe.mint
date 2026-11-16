--!strict
-- The server half of the Studio probe: every *replicated write* the probe needs
-- lives here, so the writes are compiled and therefore instrumented.
--
-- Why this class exists at all. `alias.hp = 5` in a plain Luau script is
-- deliberately not instrumented -- that is exactly what S41 checks. But the
-- opposite case, "an ordinary write must NOT warn", can only be proved with a
-- write the compiler saw. A probe that did `e.hp -= 1` from a Luau Script would
-- not prove anything: it is a second aliased write and the auditor would be right
-- to warn. So every check that must *not* warn goes through `Damage`, `Churn` or
-- `Loop`, and the plain Luau probe only ever performs the alias on purpose.
@server
@replicated
className StudioProbe

-- What the server is doing, readable from a client without a remote. A client
-- knows which check is running instead of guessing from timing.
@replicated var phase: string = "idle"
-- The server's own count of live enemies. The client compares its
-- `Enemy.count()` against this: two numbers arrived at independently, rather than
-- one number printed twice.
@replicated var live: number = 0
-- Bumped on every server tick, so a client can tell a stalled server from a quiet one.
@replicated var ticks: number = 0

-- Objects this probe owns. Static because `on Startup` and `on Heartbeat` are
-- static handlers and cannot touch instance fields (MINT0313), and because there
-- is one probe per server.
static var roster: { Enemy } = {}
static var self_record: StudioProbe? = nil

--- The probe's own replicated instance.
static func instance(): StudioProbe
    if self_record == nil then
        self_record = StudioProbe.new()
    end
    return self_record :: StudioProbe
end

--- The real enemy instances the probe owns, for the plain-Luau script that must
--- perform an aliased write. Holding a server class from a server script is
--- ordinary; only the *write* has to be deliberate.
static func Roster(): { Enemy }
    return roster
end

static func Count(): number
    return #roster
end

--- Create `count` enemies at full hp and return the new live count.
static func Spawn(count: number): number
    for _ = 1, count do
        local enemy = Enemy.new()
        enemy:ResetHealth(100)
        roster[#roster + 1] = enemy
    end
    return #roster
end

--- Destroy the `count` oldest entries and return what is left.
static func Despawn(count: number): number
    for _ = 1, count do
        local enemy = table.remove(roster, 1)
        if enemy then
            enemy:Destroy()
        end
    end
    return #roster
end

--- Destroy everything the probe owns, leaving any other code's enemies alone.
static func Clear(): number
    for _, enemy in roster do
        enemy:Destroy()
    end
    roster = {}
    return 0
end

--- An ordinary instrumented write: `enemy.hp` falls by `amount` on the first
--- `count` enemies. Must never produce an auditor warning.
static func Damage(count: number, amount: number): number
    local touched = 0
    for index = 1, math.min(count, #roster) do
        local enemy = roster[index]
        enemy:Damage(amount)
        touched += 1
    end
    return touched
end

--- Mass churn: create `count`, then destroy `count`, `rounds` times over. Enemy is
--- `pooled 16`, so the tables come back round -- which is what S42 is about.
static func Churn(count: number, rounds: number): number
    local created = 0
    for _ = 1, rounds do
        for _ = 1, count do
            local enemy = Enemy.new()
            enemy:ResetHealth(100)
            roster[#roster + 1] = enemy
        end
        created += count
        for _ = 1, count do
            local enemy = table.remove(roster, 1)
            if enemy then
                enemy:Destroy()
            end
        end
    end
    return created
end

--- `count` enemies damaged by 1, `rounds` times. This is S46's load: every write
--- is an instrumented `self.hp -= 1` inside `Enemy.Tick` in compiled code.
---
--- Deliberately not `enemy.hp -= 1` here. A write through a loop local is the
--- aliased form the collector cannot see, so the load test would generate a
--- desync warning per object per pass -- and the warning would be correct. The
--- loop has to drive the instrumented unit of work, not replicate the bug.
static func Loop(count: number, rounds: number): number
    local wrote = 0
    for _ = 1, rounds do
        for index = 1, math.min(count, #roster) do
            roster[index]:Tick()
            wrote += 1
        end
    end
    return wrote
end

--- Publish the phase and the live count. Called by the probe's Luau script from a
--- server loop; the replicated *writes* are here, in compiled code.
---
--- The instance form is deliberate. `local record = StudioProbe.instance()` followed
--- by `record.phase = ...` is the aliased-write case: the collector only recognises
--- `self.<field>`, so that spelling would emit no marker and the auditor would
--- (correctly) report a desync on the probe's own state. Instance methods write
--- `self.<field>`, which is the form that is instrumented.
func Publish(phaseName: string)
    self.phase = phaseName
    self.live = StudioProbe.Count()
    self.ticks += 1
end

--- Total ticks so far, for the client's stall detection.
func Ticks(): number
    return self.ticks
end

on Startup()
    StudioProbe.instance()
end
