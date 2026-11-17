--!strict
-- Base behavior copied into generated class method tables.
export type Object = { Destroy: (self: any) -> (), HasTag: (self: any, tag: string) -> boolean }
local Object = { __name = "Object", __mint = true }
Object.__index = Object
function Object._init(_self: any) end
function Object._ready(_self: any) end
function Object._destroy(_self: any) end

function Object.is(value: any): boolean
    if type(value) ~= "table" then return false end
    local class = getmetatable(value)
    return type(class) == "table" and class.__mint == true
end

function Object.cast(value: any): Object?
    return if Object.is(value) then value :: Object else nil
end

function Object.HasTag(self: any, tag: string): boolean
    local tags: any = rawget(self, "__tags")
    if not tags then
        local class = getmetatable(self) :: any
        tags = if type(class) == "table" then rawget(class, "__tags") else nil
    end
    return if tags then tags[tag] == true else false
end

local function instanceTags(self: any): {[string]: boolean}
    local tags: any = rawget(self, "__tags")
    if not tags then
        local class = getmetatable(self) :: any
        tags = table.clone(if type(class) == "table" then rawget(class, "__tags") or {} else {})
        rawset(self, "__tags", tags)
    end
    return tags
end

function Object.AddTag(self: any, tag: string)
    local tags = instanceTags(self)
    if tags[tag] then return end
    tags[tag] = true
    local update: any = rawget(self, "__tagUpdate")
    if type(update) == "function" then (update :: (any, string, boolean) -> ())(self, tag, true) end
end

function Object.RemoveTag(self: any, tag: string)
    local tags = instanceTags(self)
    if not tags[tag] then return end
    tags[tag] = nil
    local update: any = rawget(self, "__tagUpdate")
    if type(update) == "function" then (update :: (any, string, boolean) -> ())(self, tag, false) end
end

function Object.Destroy(self: any)
    if rawget(self, "__destroyed") or rawget(self, "__destroying") then return end
    self.__destroying = true
    local class = getmetatable(self) :: any
    local hook: any = if type(class) == "table" then rawget(class :: any, "_destroy") else nil
    if type(hook) == "function" then (hook :: (any) -> ())(self) end
    local parent: any = if type(class) == "table" then rawget(class :: any, "__parent") else nil
    local parentHook: any = if type(parent) == "table" then rawget(parent :: any, "_destroy") else nil
    if type(parentHook) == "function" and parentHook ~= hook and not rawget(self, "__parentDestroyCalled") then (parentHook :: (any) -> ())(self) end
    rawset(self, "__parentDestroyCalled", nil)
    -- Owned objects are destroyed after all class hooks, before signal/maid cleanup.
    -- Clear each slot before invoking user code, so reentrant Destroy is safe.
    local ownerClass: any = class
    while type(ownerClass) == "table" do
        local fields: any = rawget(ownerClass, "__ownedFields")
        if fields then
            for index = #fields, 1, -1 do
                local field = fields[index]
                local value: any = rawget(self, field)
                rawset(self, field, nil)
                if value ~= nil then value:Destroy() end
            end
        end
        ownerClass = rawget(ownerClass, "__parent")
    end
    local untrack: any = rawget(self, "__tagUnregister")
    if type(untrack) == "function" then (untrack :: (any) -> ())(self) end
    local unregister: any = rawget(self, "__unregister")
    if type(unregister) == "function" then (unregister :: (any) -> ())(self) end
    local signals: any = rawget(self, "__signals")
    if signals then for _, signal in signals do signal:Destroy() end end
    local maid: any = rawget(self, "maid")
    if maid then maid:Clean() end
    self.__destroyed = true
    self.__destroying = nil
    if type(class) == "table" and rawget(class, "__debug") and not rawget(class, "__pool") then
        local trace = rawget(self, "__creationTrace") or "creation traceback unavailable"
        table.clear(self)
        setmetatable(self, {
            __index = function(_, key)
                if key == "Destroy" then return function() end end
                error("use after Destroy\n" .. trace, 2)
            end,
            __newindex = function() error("use after Destroy\n" .. trace, 2) end,
        })
    end
end

Object.__methods = { Destroy = Object.Destroy, HasTag = Object.HasTag }
return Object
