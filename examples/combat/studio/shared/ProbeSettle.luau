--!strict
-- When is a client "settled", and if it is not, what is blocking it?
--
-- This is extracted from `StudioProbe.client.luau` so the answer can be tested on
-- Lune. It is not a style preference: the Studio session-A failure was a *policy*
-- bug -- a 0.1 s hitch threshold against a window that genuinely froze for 31 s and
-- 62 s -- and the loop that encoded the policy lived in a LocalScript that only
-- Studio can run. The symptom was `worst_frame_ms=31882` followed by a settle loop
-- that never ended and a server that waited forever. None of that was reachable
-- from a test, so it shipped.
--
-- The seam is the whole point: the caller owns the clock, the frame feed and the
-- four observations, and this module owns the rule.
--
-- The rule, in order:
--   1. `loaded`     -- the DataModel finished loading.
--   2. `mint`       -- Mint's startup phases ran, so client code's handlers exist.
--   3. `snapshot`   -- the first replication snapshot is done.
--   4. quiet        -- SETTLE_MINIMUM wall-clock seconds since (snapshot done).
--   5. healthy      -- HEALTHY_STREAK seconds of frames with no gap over HITCH.
--
-- (4) is measured from *snapshot done*, not from script start. Measured from start,
-- a client that spent 30 s receiving a 520-object world was judged slow for a
-- reason that had already resolved, and the minimum restarted on every retry.

local ProbeSettle = {}

--- Wall-clock seconds of quiet required after (snapshot done).
ProbeSettle.MINIMUM = 15
--- Seconds of clean frames required after the minimum.
ProbeSettle.STREAK = 10
--- A frame gap this long is a hitch. 0.5 s, not 0.1 s.
---
--- 100 ms is the right budget for a focused window at 60 fps. It is the wrong
--- budget for two clients on four cores with Studio in the background: that
--- configuration produces honest multi-second stalls, so a 0.1 s threshold made the
--- healthy streak unreachable and the client never sent Ready. 0.5 s still catches
--- a stall a person would notice.
ProbeSettle.HITCH = 0.5

export type Observations = {
    loaded: boolean,
    mint: boolean,
    snapshot: boolean,
    --- Wall clock when (snapshot done) first became true, or nil.
    snapshotAt: number?,
    now: number,
    --- Accumulated clean seconds since (snapshot done).
    healthyFor: number,
    --- Worst frame gap seen since (snapshot done), in seconds.
    worstFrame: number,
}

export type Progress = {
    --- The criterion currently blocking, or nil when settled.
    blockedOn: string?,
    --- Whether the client is settled (blockedOn == nil and all four are true).
    settled: boolean,
}

--- Which criterion is blocking, in the order the caller must satisfy them.
---
--- The string is what the client prints and what it sends to the server, so it has
--- to name the thing a reader can act on (`snapshot`, `settle 4s/15s`,
--- `healthy 2.1s/10s`) rather than a bitmask.
function ProbeSettle.blocking(o: Observations): string?
    if not o.loaded then
        return "loaded"
    end
    if not o.mint then
        return "mint.started"
    end
    if not o.snapshot then
        return "snapshot"
    end
    -- Past this point (snapshot done) happened, and the clock has a base.
    local base = o.snapshotAt or o.now
    local quiet = o.now - base
    if quiet < ProbeSettle.MINIMUM then
        return string.format("settle %.0fs/%.0fs", quiet, ProbeSettle.MINIMUM)
    end
    if o.healthyFor < ProbeSettle.STREAK then
        return string.format(
            "healthy %.1fs/%.0fs (worst_frame_ms=%.0f)",
            o.healthyFor,
            ProbeSettle.STREAK,
            o.worstFrame * 1000
        )
    end
    return nil
end

--- The full verdict for one poll.
function ProbeSettle.evaluate(o: Observations): Progress
    local blocked = ProbeSettle.blocking(o)
    return { blockedOn = blocked, settled = blocked == nil }
end

--- Fold one frame gap into the running state.
---
--- `gap` is the larger of the engine's `dt` and the wall-clock delta between
--- heartbeats. Taking the max matters: a suspended process can be handed a normal
--- `dt` on resume while the wall clock shows it was gone for 60 s.
function ProbeSettle.frame(state: { healthyFor: number, worstFrame: number }, gap: number): ()
    if gap > state.worstFrame then
        state.worstFrame = gap
    end
    if gap > ProbeSettle.HITCH then
        state.healthyFor = 0
    else
        state.healthyFor += gap
    end
end

--- Is this player's build the one that produced the running runtime?
---
--- Split out from the probe so the mismatch wording has a test. `outMode` is what
--- `mint build` wrote into `MintBuildInfo`; `runtimeDebug` is the flag the loaded
--- `Replication` module carries. They come from different files, which is what makes
--- a disagreement evidence of a stale or mixed `out/` rather than a tautology.
function ProbeSettle.buildMismatch(outMode: string, runtimeDebug: boolean): string?
    local outDebug = outMode == "debug"
    if outDebug == runtimeDebug then
        return nil
    end
    return string.format(
        "BUILD MISMATCH: out/ says mode=%s but the loaded runtime has debug=%s. "
            .. "Studio is serving a stale or mixed build; rebuild and let Rojo resync.",
        outMode,
        tostring(runtimeDebug)
    )
end

return ProbeSettle
