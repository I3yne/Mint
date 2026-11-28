local Enemy = require("../shared/EnemyReplica"); type Enemy = Enemy.EnemyReplica; local __mint_Object = require("../shared/Mint/Object"); local __mint_Maid = require("../shared/Mint/Maid"); local __mint_Binding = require("../shared/Mint/Binding"); local View = {} :: any; View.__index = View; View.__mint = true; View.Destroy = __mint_Object.Destroy; View.HasTag = __mint_Object.HasTag;


function View._init(self: ViewInternal)
 print("init", self.target.Id)
end
function View.__on_target_HpChanged_0(self: ViewInternal, new: any, old: any)
 print("changed", new, old)
end
function View._destroy(self: ViewInternal) if rawget(self :: any, "__destroying") and (getmetatable(self :: any) :: any)._destroy ~= View._destroy then rawset(self :: any, "__parentDestroyCalled", true) end;
 print("destroy", self.target.Id)
end
-- [mint] generated
export type View = { target: Enemy, Destroy: (self: View) -> (), HasTag: (self: View, tag: string) -> boolean, _init: (self: View) -> (), _destroy: (self: View) -> () }
type ViewInternal = View & { maid: __mint_Maid.Maid }
-- [mint:debug]
View.__debug = true
function View.new(__mint_target: Enemy): View
    local self = (setmetatable({ target = nil } :: any, View) :: any) :: ViewInternal
    self.target = __mint_target;
    self.maid = __mint_Maid.new() :: any
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    self:_init()
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        self.maid:Connect((self.target.HpChanged :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; View.__on_target_HpChanged_0(self, ...) end)
    end)
    return self
end
function View.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == View or (type(mt) == "table" and mt.__parent == View)
end
function View.cast(obj: any): View?
    if View.is(obj) then return obj :: View end
    return nil
end
__mint_Binding.register(View, Enemy, "View")
type ViewClass = { new: (__mint_target: Enemy) -> View, is: (obj: any) -> boolean, cast: (obj: any) -> View?, Destroy: (self: View) -> (), HasTag: (self: View, tag: string) -> boolean, _init: (self: View) -> (), _destroy: (self: View) -> () }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="View",file="src/View.mint",side="client",lines=12,parent=nil,fields={target=""},methods={{"_init","4","6"},{"target.HpChanged","7","9","a","new","","a","old",""},{"_destroy","10","12"}}} end end
return View :: ViewClass
