--!strict
local Hit = require(script.Parent.Hit); type Hit = Hit.Hit; local State = require(script.Parent.State); type State = State.State; export type Snapshot = {
    state: State,
    hit: Hit,
}
-- [mint] generated
local Snapshot = {}
function Snapshot.new(state: (State)?, hit: (Hit)?): Snapshot
    if state == nil then state = State.Idle end
    if hit == nil then hit = Hit.new("damage") end
    return { state = state :: State, hit = hit :: Hit }
end
function Snapshot.clone(value: Snapshot): Snapshot
    return table.clone(value)
end
return Snapshot
