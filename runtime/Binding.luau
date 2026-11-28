--!strict
-- One view per replica and registration. Registration is safe before startup;
-- start is idempotent and onEach includes objects already in the snapshot.
local registrations: {any} = {}
local started = false
local Binding = {}

-- Reports an error this module caught: true when a report was printed. This
-- line is the release form and reports nothing; a debug build replaces it by
-- a require of `Mint/Explain` (Round 9 M3, D163).
local caught: (print: (string) -> (), code: string, what: string, message: any, traceback: string?) -> boolean = function() return false end -- [mint:explain-hook]

local raisedAt = ""
local function capture(message: any): any
    raisedAt = debug.traceback(nil, 2)
    return message
end
local function destroyView(view: any, className: string)
    local ok, message = (xpcall :: any)(function() view:Destroy() end, capture)
    if ok or caught(warn, "MINT2006", "Mint binding: Destroy of a " .. className .. " raised an error", message, raisedAt) then return end
    warn("Mint binding destroy failed: " .. tostring(message))
end

local function activate(registration: any)
    if registration.connection then return end
    registration.connection = registration.replicaClass.onEach(function(replica: any)
        if registration.entries[replica] then return end
        local entry: any = { view = nil, removed = false, connection = nil }
        registration.entries[replica] = entry
        entry.connection = replica.Destroyed:Connect(function()
            if entry.removed then return end
            entry.removed = true
            registration.entries[replica] = nil
            if entry.connection then entry.connection:Disconnect(); entry.connection = nil end
            if entry.view then
                destroyView(entry.view, registration.className)
                entry.view = nil
            end
        end)
        local ok, view = (xpcall :: any)(registration.viewClass.new, capture, replica)
        if not ok then
            registration.entries[replica] = nil
            if entry.connection then entry.connection:Disconnect(); entry.connection = nil end
            if not caught(warn, "MINT2006", "Mint binding: the constructor of a " .. registration.className .. " raised an error", view, raisedAt) then
                warn("Mint binding constructor failed: " .. tostring(view))
            end
        elseif entry.removed then
            -- A yielding constructor can finish after its replica is removed.
            destroyView(view, registration.className)
        else
            entry.view = view
        end
    end)
end

function Binding.register(viewClass: any, replicaClass: any, className: string?)
    for _, registration in registrations do
        if registration.viewClass == viewClass and registration.replicaClass == replicaClass then return end
    end
    local registration = { viewClass = viewClass, replicaClass = replicaClass, className = className or "binding view", entries = {}, connection = nil }
    table.insert(registrations, registration)
    if started then activate(registration) end
end

function Binding.start()
    if started then return end
    started = true
    for _, registration in registrations do activate(registration) end
end

function Binding.liveViews(): {any}
    local views = {}
    for _, registration in registrations do
        for _, entry in registration.entries do
            if entry.view then table.insert(views, entry.view) end
        end
    end
    return views
end

function Binding.leakReport(): {{ object: any, class: string, trace: string }}
    local result = {}
    for _, registration in registrations do
        for _, entry in registration.entries do
            if entry.view then
                local view = entry.view
                table.insert(result, { object = view, class = registration.className, trace = tostring(rawget(view, "__creationTrace") or "") })
            end
        end
    end
    return result
end

return Binding
