--!strict
-- A hand-installed (non-package-manager) module: the "manual" kind of entry
-- in mint-packages.json. Hand-made for this example.
local Greeter = {}

function Greeter.hello(name: string): string
	return "Hello, " .. name .. "!"
end

return Greeter
