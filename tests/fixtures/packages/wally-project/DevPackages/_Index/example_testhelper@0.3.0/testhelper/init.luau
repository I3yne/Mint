--!strict
-- Fictional development-only package for this fixture; see
-- tests/fixtures/packages/README.md.
local TestHelper = {}

function TestHelper.describe(name: string): string
	return "test: " .. name
end

return TestHelper
