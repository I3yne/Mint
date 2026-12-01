--!strict
-- Hand-made stand-in for a hand-installed (non-package-manager) module.
-- See tests/fixtures/packages/README.md.
local Greeter = {}

function Greeter.hello(name: string): string
	return "Hello, " .. name .. "!"
end

return Greeter
