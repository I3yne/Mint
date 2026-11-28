--!strict
-- Base behavior copied into generated class method tables.
export type Object = { Destroy: (self: any) -> (), HasTag: (self: any, tag: string) -> boolean }
-- A runtime lint (Round 9 M4): a condition the runtime detects while the game
-- runs, with a code and a level from `mint.config`. A debug build binds the
-- line below to the `lint` function of its debug-only engine module, which
-- looks the level up: for `allow` it does nothing, for `warn` it prints
-- `[CODE] message`, and for `deny` and `forbid` it returns that text, which
-- the caller raises. The caller raises, not the engine, so that the error has
-- the position and the traceback it had before the lint had a level.
-- As written here (a release build, and tests that load this file as it is),
-- the message is printed or raised exactly as before Round 9. (The line in
-- this module only raises: its one lint has the default `deny`, and `warn` is
-- not a global of standard Luau.)
local lint: (code: string, default: string, message: string) -> string? = function(_code, _default, message) return message end -- [mint:lint-hook]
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
        -- The fields move to `kept`, so that a read or a write that the lint
        -- lets through (`allow`, `warn`) sees what a release build would.
        local kept: any = table.clone(self)
        local told = false
        local function used()
            if told then return end
            local raised = lint("MINT2102", "deny", "use after Destroy\n" .. trace)
            if raised then error(raised, 3) end
            -- Reached only when the level is `allow` or `warn`: once per object.
            told = true
        end
        table.clear(self)
        setmetatable(self, {
            __index = function(_, key)
                if key == "Destroy" then return function() end end
                used()
                return kept[key]
            end,
            __newindex = function(_, key, value)
                used()
                kept[key] = value
            end,
        })
    end
end

Object.__methods = { Destroy = Object.Destroy, HasTag = Object.HasTag }
return Object
