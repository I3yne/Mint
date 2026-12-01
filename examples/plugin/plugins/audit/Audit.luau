--!strict
-- The runtime half of the `audit` plugin: a plain Luau module, copied
-- verbatim to out/shared/Mint/Audit.luau when a class references it
-- (it is emitted only then). The marker below is replaced, at build time,
-- with a require of the TableUtil runtime module that ships with Mint.
-- It is one of the eleven modules a provides-file may ask for with a
-- __MINT_REQUIRE_<Name>__ marker.
local TableUtil = __MINT_REQUIRE_TableUtil__

export type AuditEntry = { category: string, event: string, className: string }

local Audit = {}

local log: { AuditEntry } = {}

function Audit.record(category: string, event: string, className: string)
	table.insert(log, { category = category, event = event, className = className })
end

function Audit.entries(): { AuditEntry }
	return TableUtil.deepClone(log)
end

function Audit.count(): number
	return #log
end

function Audit.clear()
	table.clear(log)
end

return Audit
