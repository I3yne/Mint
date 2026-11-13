-- The settle policy, tested against the numbers Studio session A actually printed.
--
-- This exists because the bug was unreachable from a test: the rule lived inline
-- in `StudioProbe.client.luau`, so the only way to exercise it was to open Studio
-- with two clients on four cores and wait. `ProbeSettle` is that rule extracted,
-- with the clock and the frame feed injected.
--
-- The scenarios, in the order the session showed them:
--   session A    -- worst_frame_ms=31882 / 62092. Under the old 0.1 s threshold the
--                   streak reset forever and Ready never fired. Must settle here.
--   old policy   -- the same frames judged by the 0.1 s rule must NOT settle. This
--                   is the negative control: if it passes, the test proves nothing.
--   pre-snapshot -- 30 s of stalls *before* (snapshot done) must not count against
--                   the client, and must not be used as the minimum's start.
--   blocking     -- every blocked state names the criterion in the order that
--                   matters, which is what the server prints.
--   build        -- out/ and the runtime disagreeing is a mismatch, agreeing is not.
local fs = require("@lune/fs")

local failures = 0
local checks = 0
local function check(condition: boolean, message: string)
    checks += 1
    if not condition then
        failures += 1
        print("FAIL: " .. message)
    end
end

local function equal(actual: any, expected: any, message: string)
    check(actual == expected, string.format("%s (expected %s, got %s)", message, tostring(expected), tostring(actual)))
end

local function loadModule(path: string, env: { [string]: any }?)
    local chunk = assert(loadstring(fs.readFile(path), "@" .. path))
    setfenv(chunk, setmetatable(env or {}, { __index = getfenv() }))
    return chunk()
end

local ProbeSettle = loadModule("studio/shared/ProbeSettle.luau")

local function observations(overrides: { [string]: any })
    local base = {
        loaded = true,
        mint = true,
        snapshot = true,
        snapshotAt = 100,
        now = 130,
        healthyFor = 20,
        worstFrame = 0.05,
    }
    for key, value in overrides do
        base[key] = value
    end
    return base
end

-- ---------------------------------------------------------------------------
-- The threshold itself
-- ---------------------------------------------------------------------------
print("[scenario] the threshold is 0.5 s")
equal(ProbeSettle.HITCH, 0.5, "HITCH is 0.5 s")
equal(ProbeSettle.MINIMUM, 15, "MINIMUM is 15 s")
equal(ProbeSettle.STREAK, 10, "STREAK is 10 s")

-- ---------------------------------------------------------------------------
-- The negative control: session A's full trajectory, judged both ways
-- ---------------------------------------------------------------------------
-- The first version of this scenario used only *clean* 60 fps frames after the two
-- freezes, which both thresholds tolerate -- so it passed under the old 0.1 s rule
-- and proved nothing. Session A's frames were not clean: a throttled window delivers
-- 60 fps with regular 200-400 ms stalls, and that is exactly the shape the 0.1 s
-- threshold cannot survive and the 0.5 s one can.
--
-- `sessionAFrames` is that trajectory. Apply it through a rule and ask whether the
-- 10 s streak is ever reachable.
local function sessionAFrames(apply: (gap: number) -> ())
    -- The two freezes the session reported as worst_frame_ms.
    apply(31.882)
    apply(62.092)
    -- Eight seconds of throttled frames: 60 fps with a 300 ms stall every second.
    -- A stall that size is a dropped frame a person sees; it is not a freeze.
    for _ = 1, 8 do
        for _ = 1, 60 do
            apply(1 / 60)
        end
        apply(0.3)
    end
end

print("[scenario] control -- the old 0.1 s threshold cannot settle these frames")
do
    local OLD_HITCH = 0.1
    local healthyFor = 0
    local function oldRule(gap: number)
        if gap > OLD_HITCH then
            healthyFor = 0
        else
            healthyFor += gap
        end
    end
    sessionAFrames(oldRule)
    check(
        healthyFor < ProbeSettle.STREAK,
        "the old rule never reaches the 10 s streak, got " .. healthyFor
    )
end

print("[scenario] session A's frames do settle under the current rule")
do
    local state = { healthyFor = 0, worstFrame = 0 }
    sessionAFrames(function(gap)
        ProbeSettle.frame(state, gap)
    end)
    check(
        state.healthyFor >= ProbeSettle.STREAK,
        "the current rule does reach the streak on the same frames, got " .. state.healthyFor
    )
    check(
        state.worstFrame >= 62,
        "and still records the 62 s freeze as the worst frame, got " .. state.worstFrame
    )
    -- The verdict at the end of that trajectory, 16 s after (snapshot done).
    local verdict = ProbeSettle.evaluate(observations({
        snapshotAt = 0,
        now = 16,
        healthyFor = state.healthyFor,
        worstFrame = state.worstFrame,
    }))
    check(verdict.settled, "so the client settles, blocked_on=" .. tostring(verdict.blockedOn))
end

-- ---------------------------------------------------------------------------
-- Pre-snapshot stalls are not the client's fault and not the clock's start
-- ---------------------------------------------------------------------------
print("[scenario] the minimum starts at (snapshot done)")
do
    -- Snapshot only completes at t=40; at t=45 the client is 5 s into the minimum,
    -- not 45. This is the second half of the session-A bug: the old loop timed from
    -- script start, so a slow snapshot made the minimum look satisfied while the
    -- client had done no quiet time at all.
    local verdict = ProbeSettle.evaluate(observations({
        snapshotAt = 40,
        now = 45,
        healthyFor = 5,
        worstFrame = 0.02,
    }))
    check(not verdict.settled, "5 s after the snapshot is not long enough")
    check(
        verdict.blockedOn ~= nil and verdict.blockedOn:find("settle", 1, true) ~= nil,
        "and the blocker is the settle minimum, got " .. tostring(verdict.blockedOn)
    )
    check(
        verdict.blockedOn == "settle 5s/15s",
        "with the numbers a reader needs, got " .. tostring(verdict.blockedOn)
    )
end

-- ---------------------------------------------------------------------------
-- Every blocked state names its criterion, in the order that matters
-- ---------------------------------------------------------------------------
print("[scenario] blocking names the criterion")
do
    equal(
        ProbeSettle.blocking(observations({ loaded = false, mint = false, snapshot = false })),
        "loaded",
        "not loaded comes first"
    )
    equal(
        ProbeSettle.blocking(observations({ mint = false, snapshot = false })),
        "mint.started",
        "then mint.started"
    )
    equal(
        ProbeSettle.blocking(observations({ snapshot = false })),
        "snapshot",
        "then the snapshot"
    )
    local healthy = ProbeSettle.blocking(observations({ healthyFor = 2.1, worstFrame = 0.5 }))
    check(
        healthy ~= nil and healthy:find("healthy", 1, true) ~= nil,
        "then the healthy streak, got " .. tostring(healthy)
    )
    check(
        healthy:find("worst_frame_ms=500", 1, true) ~= nil,
        "and it carries the worst frame that broke the streak, got " .. healthy
    )
    equal(ProbeSettle.blocking(observations({})), nil, "and nothing blocks a settled client")
end

-- ---------------------------------------------------------------------------
-- A hitch that is under the threshold does not break the streak
-- ---------------------------------------------------------------------------
print("[scenario] sub-threshold hitches are tolerated")
do
    local state = { healthyFor = 0, worstFrame = 0 }
    for _ = 1, 600 do
        ProbeSettle.frame(state, 1 / 60)
    end
    -- A 400 ms frame: noticeable, but not a stall. It must not reset.
    local before = state.healthyFor
    ProbeSettle.frame(state, 0.4)
    check(
        state.healthyFor > before,
        "a 0.4 s frame adds to the streak instead of resetting it, got "
            .. state.healthyFor
            .. " from "
            .. before
    )
    -- ...and a 0.6 s frame must reset it.
    ProbeSettle.frame(state, 0.6)
    equal(state.healthyFor, 0, "a 0.6 s frame resets the streak")
end

-- ---------------------------------------------------------------------------
-- Build identity: out/ versus the loaded runtime
-- ---------------------------------------------------------------------------
print("[scenario] build mismatch is caught")
do
    equal(
        ProbeSettle.buildMismatch("debug", true),
        nil,
        "a consistent debug build has no mismatch"
    )
    equal(
        ProbeSettle.buildMismatch("release", false),
        nil,
        "a consistent release build has no mismatch"
    )
    -- The session-A line: out/ said release (because it was a release build) while
    -- the probe believed it was in debug mode.
    local mismatch = ProbeSettle.buildMismatch("release", true)
    check(mismatch ~= nil, "out/=release with a debug runtime is a mismatch")
    if mismatch then
        check(
            mismatch:find("BUILD MISMATCH", 1, true) ~= nil,
            "and the line starts with the words a reader greps for: " .. mismatch
        )
        check(
            mismatch:find("release", 1, true) ~= nil,
            "naming the mode out/ has: " .. mismatch
        )
    end
    local reverse = ProbeSettle.buildMismatch("debug", false)
    check(reverse ~= nil, "out/=debug with a release runtime is also a mismatch")
end

print(string.format("settle harness: %d failed (%d assertions)", failures, checks))
if failures > 0 then
    error("settle harness failed")
end
