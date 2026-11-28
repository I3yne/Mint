--!strict
local World = require("./World"); type World = World.World; local Helper = {} :: any; 


function Helper.Run()
    do local __mint_old = World.score; do local __mint_repold0 = World.score; World.score += 3; if World.score ~= __mint_repold0 then (World :: any).__mint_repmark(World, 0) end end; if World.score ~= __mint_old then if rawget(World :: any, "__reactive_score") then warn("[MINT2103] Mint: suppressed reentrant ScoreChanged") else World.ScoreChanged:Fire(World.score, __mint_old) end end end
end

export type Helper = { Run: () -> () }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Helper",file="src/Helper.mint",side="server",lines=7,parent=nil,fields={},methods={{"Run","5","7"}}} end end
return Helper :: Helper
