--!strict
-- Generated replicated System facade.
local Replication = require(game:GetService("ReplicatedStorage").Shared.Mint.Replication)
export type WorldReplica = {
    score: number,
    ScoreChanged: { Connect: (self: any, fn: (number, number) -> ()) -> any },
    items: { number },
    ItemsChanged: { Connect: (self: any, fn: ({ number }, { number }) -> ()) -> any },
    onReady: (fn: () -> ()) -> any,
    isReady: () -> boolean,
}
local CLASS = 3714116915
Replication.describe(CLASS, "World", { "score", "items" }, 20)
local World = Replication.singleton(CLASS, { ["score"] = 1 }, false)
return World :: WorldReplica
