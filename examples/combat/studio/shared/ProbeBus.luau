--!strict
-- The probe's own wire, deliberately separate from Mint's.
--
-- Two reasons it must not reuse Mint's remotes. The Ready handshake is one of the
-- things under test, so a probe that depended on it could not tell "the probe is
-- not synchronised yet" from "replication is broken". And the probe outlives any
-- single check: `Prepare`/`Armed`/`Collect`/`Result` is a conversation the runtime
-- knows nothing about, and adding it to the runtime would make the runtime larger
-- to serve a test.
--
-- One RemoteEvent carries every message as `(kind, checkId, step, payload)`.
-- `step` is the per-check sequence number: a straggler from the previous check
-- arrives with an older step and is dropped, so a slow client cannot make check N
-- report check N-1's numbers.

local ReplicatedStorage = game:GetService("ReplicatedStorage")

local FOLDER_NAME = "MintStudioProbe"
local REMOTE_NAME = "ProbeBus"

--- Every message kind on the bus.
---
--- `Ready` client->server settled; `Prepare` server->client connect listeners;
--- `Armed` client->server; `Collect` server->client, the server has done its part;
--- `Result` client->server measured values; `Abort` server->client, this check is
--- over. A client's first message is `Ready` -- there is no separate hello, because
--- Ready carries everything the server needs to know. There is no goodbye either:
--- `Players.PlayerRemoving` is the authoritative signal, and a client that crashes
--- cannot send one anyway, so the server must not depend on a courtesy message.
---
--- `Progress` client->server is the "still settling, blocked on X" heartbeat, sent
--- only while a client is slow to settle. It exists because the server's job is to
--- wait forever for a client that never becomes ready -- but a person watching
--- Output needs to know *which* criterion is stuck. Without it the server can only
--- say "a client has not reported", which names no cause.
export type Kind =
    "Ready"
    | "Prepare"
    | "Armed"
    | "Collect"
    | "Result"
    | "Abort"
    | "Progress"

--- What a client sends when it reports: the numbers, already formatted.
export type Payload = { [string]: any }

export type Message = {
    kind: Kind,
    check: string,
    step: number,
    payload: Payload?,
}

local ProbeBus = {}

--- The folder the probe owns. Created on first use by whoever asks first.
function ProbeBus.folder(create: boolean): Instance?
    local folder = ReplicatedStorage:FindFirstChild(FOLDER_NAME)
    if folder == nil and create then
        folder = Instance.new("Folder")
        folder.Name = FOLDER_NAME
        folder.Parent = ReplicatedStorage
    end
    return folder
end

--- The single RemoteEvent. Server creates it; a client waits for it.
function ProbeBus.remote(create: boolean): RemoteEvent?
    local folder = ProbeBus.folder(create)
    if folder == nil then
        return nil
    end
    local found = folder:FindFirstChild(REMOTE_NAME)
    local remote: RemoteEvent? = found :: RemoteEvent?
    if remote == nil and create then
        local created = Instance.new("RemoteEvent")
        created.Name = REMOTE_NAME
        created.Parent = folder
        remote = created
    end
    return remote
end

--- A fresh message. `payload` must be flat: every value crosses the wire, so a
--- nested table costs a clone and a function would not arrive at all.
function ProbeBus.message(kind: Kind, check: string, step: number, payload: Payload?): Message
    return { kind = kind, check = check, step = step, payload = payload }
end

--- Validate before trusting: a malformed message is ignored rather than indexed.
--- A probe that crashes on its own bus cannot report the failure it was built for.
function ProbeBus.accept(raw: any): Message?
    if type(raw) ~= "table" then
        return nil
    end
    local kind = raw.kind
    if type(kind) ~= "string" then
        return nil
    end
    local check = raw.check
    local step = raw.step
    if type(check) ~= "string" or type(step) ~= "number" then
        return nil
    end
    local payload = raw.payload
    if payload ~= nil and type(payload) ~= "table" then
        return nil
    end
    return { kind = kind :: Kind, check = check, step = step, payload = payload }
end

--- Format a payload as `k=v k=v`, keys sorted so two runs diff cleanly.
function ProbeBus.format(payload: Payload): string
    local keys = {}
    for key in pairs(payload) do
        table.insert(keys, key)
    end
    table.sort(keys)
    local parts = {}
    for _, key in ipairs(keys) do
        -- `tail` is the client's last lines for a failed check, sent for the server to
        -- print under that check. It is long, so it stays out of the one-line RESULT.
        if key ~= "tail" then
            table.insert(parts, string.format("%s=%s", key, tostring(payload[key])))
        end
    end
    return table.concat(parts, " ")
end

return ProbeBus
