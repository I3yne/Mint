--!strict
local State = table.freeze({
    Idle = "Idle" :: "Idle",
    Run = "Run" :: "Run",
    Jump = "Jump" :: "Jump",
})
-- [mint] generated
export type State = "Idle" | "Run" | "Jump"
return State
