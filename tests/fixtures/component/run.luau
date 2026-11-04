local fs = require("@lune/fs")
local task = require("@lune/task")
local function signal()
    local listeners = {}
    return { Connect = function(_, callback)
        local item = { callback = callback, active = true }; table.insert(listeners, item)
        return { Disconnect = function() item.active = false end }
    end, Fire = function(_, ...)
        for _, item in listeners do if item.active then item.callback(...) end end
    end }
end
local added, removed = signal(), signal()
local tagged = {}
local collection = {
    GetInstanceAddedSignal = function(_, tag) assert(tag == "Enemy"); return added end,
    GetInstanceRemovedSignal = function(_, tag) assert(tag == "Enemy"); return removed end,
    GetTagged = function(_, tag) assert(tag == "Enemy"); local result = {}; for instance in tagged do table.insert(result, instance) end; return result end,
    HasTag = function(_, instance, tag) return tag == "Enemy" and tagged[instance] == true end,
    AddTag = function(_, instance, tag) assert(tag == "Enemy"); if not tagged[instance] then tagged[instance] = true; added:Fire(instance) end end,
    RemoveTag = function(_, instance, tag) assert(tag == "Enemy"); if tagged[instance] then tagged[instance] = nil; removed:Fire(instance) end end,
}
local function instance(removeOnInit)
    local attributes = { RemoveOnInit = removeOnInit }
    return { Destroying = signal(), SetAttribute = function(_, name, value) attributes[name] = value end, GetAttribute = function(_, name) return attributes[name] end }
end
local game = { GetService = function(_, service) if service == "CollectionService" then return collection elseif service == "RunService" then return {} else error(service) end end }
local loaded = {}
local function load(name)
    if loaded[name] then return loaded[name] end
    local path = if name == "EnemyComponent" then "out/shared/EnemyComponent.luau" else "out/shared/Mint/" .. name .. ".luau"
    local chunk = assert(loadstring(fs.readFile(path), "@" .. name))
    setfenv(chunk, setmetatable({ task = task, game = game, script = { GetAttribute = function() return false end }, require = function(path)
        local dependency = string.match(path, "Mint/(.+)$") or string.match(path, "^%./(.+)$")
        assert(dependency, path); return load(dependency)
    end }, { __index = getfenv() }))
    local result = chunk(); loaded[name] = result; return result
end
local Services = load("Services")
Services.set("CollectionService", collection)
local existing = instance(false); tagged[existing] = true
local Class, ComponentService, Mint = load("EnemyComponent"), load("ComponentService"), load("Mint")
assert(ComponentService.get(Class, existing) == nil)
Mint.runPhases(2)
local first = ComponentService.get(Class, existing)
assert(first and first.Instance == existing)
collection:AddTag(existing, "Enemy"); assert(ComponentService.get(Class, existing) == first)
collection:RemoveTag(existing, "Enemy")
assert(ComponentService.get(Class, existing) == nil and existing:GetAttribute("Cleaned") == true and rawget(first, "__destroyed"))
local fresh = instance(false); collection:AddTag(fresh, "Enemy")
local second = ComponentService.get(Class, fresh); assert(second and second.Instance == fresh)
tagged[fresh] = nil; fresh.Destroying:Fire()
assert(ComponentService.get(Class, fresh) == nil and fresh:GetAttribute("Cleaned"))
local raced = instance(true); collection:AddTag(raced, "Enemy")
assert(ComponentService.get(Class, raced) == nil and raced:GetAttribute("Cleaned") and not tagged[raced])
local delayed = instance(false); delayed:SetAttribute("DelayInit", true)
task.spawn(function() collection:AddTag(delayed, "Enemy") end)
task.wait()
collection:RemoveTag(delayed, "Enemy")
task.wait(0.06)
assert(ComponentService.get(Class, delayed) == nil and delayed:GetAttribute("Cleaned"))
local last = instance(false); collection:AddTag(last, "Enemy"); assert(ComponentService.get(Class, last))
ComponentService.stop(); assert(last:GetAttribute("Cleaned"))
ComponentService.register(Class, "Enemy", "late")
assert(ComponentService.get(Class, last), "late registration should start immediately")
ComponentService.stop()
print("component startup, tag changes, destroy and reentrancy passed")
