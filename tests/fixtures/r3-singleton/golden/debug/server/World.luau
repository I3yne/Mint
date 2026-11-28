--!strict
local __mint_Signal = require("../shared/Mint/Signal"); local World = {} :: any; World.ScoreChanged = __mint_Signal.new(); local __mint_Rep = require("../shared/Mint/Replication"); __mint_Rep.setDebug(true); __mint_Rep.describe(3714116915, "World", { "score", "items" }, 20); World.__repId = 3714116915; World.__mint_repmark = __mint_Rep.mark(World); 


World.score = 1
World.items = {}
function World.Add()
    do local __mint_old = World.score; do local __mint_repold0 = World.score; World.score += 1; if World.score ~= __mint_repold0 then (World :: any).__mint_repmark(World, 0) end end; if World.score ~= __mint_old then if rawget(World :: any, "__reactive_score") then warn("[MINT2103] Mint: suppressed reentrant ScoreChanged") else World.ScoreChanged:Fire(World.score, __mint_old) end end end
    do (World :: any).__mint_repmark(World, 1) end; table.insert(World.items, 7)
end
function World._init()
    World.Add()
end
function World.AliasWrite()
    local alias = World.items
    alias[1] = 99
    do (World :: any).__mint_repmark(World, 1) end
end

export type World = { score: number, items: { number }, ScoreChanged: __mint_Signal.Signal<number, number>, Add: () -> (), _init: () -> (), AliasWrite: () -> () }
__mint_Rep.registerSingleton(3714116915, World)
do local __mint_init = coroutine.create(World._init); local __mint_ok, __mint_error = coroutine.resume(__mint_init); if not __mint_ok then error(__mint_error, 0) end; if coroutine.status(__mint_init) ~= "dead" then coroutine.close(__mint_init); error("System World._init must not yield", 0) end end
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="World",file="src/World.mint",side="server",lines=18,parent=nil,fields={items="",score=""},methods={{"Add","7","10"},{"_init","11","13"},{"AliasWrite","14","18"}}} end end
return World :: World
