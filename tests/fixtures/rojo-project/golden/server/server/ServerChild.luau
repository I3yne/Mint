--!strict
local __mint_parent = require(game:GetService("ReplicatedStorage").SharedContent.common.ScoreCard); type __MintParent = __mint_parent.ScoreCard; local __mint_Object = require(game:GetService("ReplicatedStorage").SharedContent.Mint.Object); local ServerChild = {} :: any; ServerChild.__index = ServerChild; ServerChild.__parent = __mint_parent; for __k, __v in pairs((__mint_parent :: any).__methods) do ServerChild[__k] = __v end; ServerChild.__mint = true; ServerChild.Destroy = __mint_Object.Destroy; ServerChild.HasTag = __mint_Object.HasTag; ServerChild.__tags = (__mint_parent :: any).__tags;



function ServerChild.Get(self: ServerChildInternal): number
    return __mint_parent.Get(self) + self.bonus
end
-- [mint] generated
export type ServerChild = __MintParent & { bonus: number, Get: (self: ServerChild) -> number }
type ServerChildInternal = ServerChild & {  }
-- [mint:debug]
ServerChild.__debug = true
function ServerChild.new(): ServerChild
    local __mint_fields = (__mint_parent :: any).__fields()
    __mint_fields.bonus = 2
    local self = (setmetatable(__mint_fields, ServerChild) :: any) :: ServerChildInternal
    -- [mint:debug]
    (self :: any).__creationTrace = debug.traceback("Mint instance created", 2)
    return self
end
function ServerChild.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == ServerChild or (type(mt) == "table" and mt.__parent == ServerChild)
end
function ServerChild.cast(obj: any): ServerChild?
    if ServerChild.is(obj) then return obj :: ServerChild end
    return nil
end
type ServerChildClass = { new: () -> ServerChild, is: (obj: any) -> boolean, cast: (obj: any) -> ServerChild?, Destroy: (self: ServerChild) -> (), HasTag: (self: ServerChild, tag: string) -> boolean, Get: (self: ServerChild) -> number }
return ServerChild :: ServerChildClass
