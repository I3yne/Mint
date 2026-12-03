--!strict
-- Hand-made stand-in for evaera/promise v2.0.1 (the README's example package).
-- This is NOT the real package; it exists so the fixture tree is complete.
-- See tests/fixtures/packages/README.md.
local Promise = {}
Promise.__index = Promise

function Promise.resolve(value: number): number
	return value
end

return Promise
