--!strict
-- One binding per class/tag. Listeners are installed before the initial scan.
local Services = __MINT_REQUIRE_Services__
local Mint = __MINT_REQUIRE_Mint__
type Entry = { object: any?, destroying: any?, removed: boolean }
type Binding = { class: any, tag: string, entries: {[any]: Entry}, connections: {any}, started: boolean, enabled: boolean }
local bindings: {Binding} = {}
local ComponentService = {}

local function detach(binding: Binding, instance: any)
    local entry = binding.entries[instance]
    if not entry then return end
    binding.entries[instance] = nil
    entry.removed = true
    if entry.destroying then entry.destroying:Disconnect(); entry.destroying = nil end
    if entry.object then entry.object:Destroy(); entry.object = nil end
end

local function start(binding: Binding)
    if binding.started or not binding.enabled then return end
    binding.started = true
    local collection = Services.get("CollectionService")
    local function attach(instance: any)
        if binding.entries[instance] or not collection:HasTag(instance, binding.tag) then return end
        local entry: Entry = { object = nil, destroying = nil, removed = false }
        binding.entries[instance] = entry
        entry.destroying = instance.Destroying:Connect(function() detach(binding, instance) end)
        local ok, object = pcall(binding.class.new, instance)
        if not ok then
            detach(binding, instance)
            error(object, 0)
        end
        if entry.removed or binding.entries[instance] ~= entry or not collection:HasTag(instance, binding.tag) or rawget(object, "__destroyed") then
            if binding.entries[instance] == entry then detach(binding, instance) end
            object:Destroy()
        else
            entry.object = object
        end
    end
    table.insert(binding.connections, (collection:GetInstanceAddedSignal(binding.tag):Connect(attach) :: any))
    table.insert(binding.connections, (collection:GetInstanceRemovedSignal(binding.tag):Connect(function(instance: any) detach(binding, instance) end) :: any))
    for _, instance in collection:GetTagged(binding.tag) do attach(instance) end
end

function ComponentService.register(class: any, tag: string, name: string)
    assert(type(tag) == "string" and tag ~= "", "component tag must be a non-empty string")
    local binding: Binding = { class = class, tag = tag, entries = {}, connections = {}, started = false, enabled = true }
    table.insert(bindings, binding)
    if Mint.started then start(binding) else Mint.registerPhase("Startup", "__component_" .. name, function() start(binding) end) end
end

function ComponentService.get(class: any, instance: any): any?
    for _, binding in bindings do
        if binding.class == class then
            local entry = binding.entries[instance]
            if entry then return entry.object end
        end
    end
    return nil
end

function ComponentService.stop()
    for _, binding in bindings do
        binding.enabled = false
        for _, connection in binding.connections do connection:Disconnect() end
        table.clear(binding.connections)
        local instances = {}
        for instance in binding.entries do table.insert(instances, instance) end
        for _, instance in instances do detach(binding, instance) end
        binding.started = false
    end
    table.clear(bindings)
end
return ComponentService
