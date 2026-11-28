--!strict
local __mint_Object = require("./Mint/Object"); local Base = {} :: any; Base.__index = Base; Base.__mint = true; Base.Destroy = __mint_Object.Destroy; Base.HasTag = __mint_Object.HasTag;
local DEFAULT = 20
Base.count = 7
local function __def_hp() return DEFAULT end
local function __def_stats() return { score = 3 } end

function Base._init(self: BaseInternal, start: number)
    self.hp = start
end
function Base.Move(self: BaseInternal, amount: number): number
    self.hp += amount
    return self.hp + self.secret
end
function Base.Twice(x: number): number
    return x * 2
end
-- [mint] generated
export type Base = { hp: number, stats: { score: number }, Destroy: (self: Base) -> (), HasTag: (self: Base, tag: string) -> boolean, _init: (self: Base, start: number) -> (), Move: (self: Base, amount: number) -> number }
type BaseInternal = Base & { secret: number }
-- [mint:debug]
Base.__debug = true
function Base.__fields(): any
    return { hp = __def_hp(), stats = __def_stats(), secret = 2 }
end
Base.__methods = { _init = Base._init, Move = Base.Move, Twice = Base.Twice, Destroy = Base.Destroy, HasTag = Base.HasTag }
function Base.new(start: number): Base
    local self = (setmetatable(Base.__fields(), Base) :: any) :: BaseInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    self:_init(start)
    return self
end
function Base.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Base or (type(mt) == "table" and mt.__parent == Base)
end
function Base.cast(obj: any): Base?
    if Base.is(obj) then return obj :: Base end
    return nil
end
type BaseClass = { new: (start: number) -> Base, is: (obj: any) -> boolean, cast: (obj: any) -> Base?, Destroy: (self: Base) -> (), HasTag: (self: Base, tag: string) -> boolean, count: number, _init: (self: Base, start: number) -> (), Move: (self: Base, amount: number) -> number, Twice: (x: number) -> number }
-- [mint:explain]
do local g: any = _G; if type(g) == "table" then local facts = g.__mintFacts or {}; g.__mintFacts = facts; facts[debug.info(1, "s")] = {class="Base",file="src/Base.mint",side="shared",lines=17,parent=nil,fields={count="",hp="",secret="",stats=""},methods={{"_init","8","10"},{"Move","11","14"},{"Twice","15","17"}}} end end
return Base :: BaseClass
