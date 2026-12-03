--!strict
-- Hand-made stand-in for the evaera/promise package. This is NOT the real
-- package; it exists so the example builds without reaching a registry.
local Promise = {}

function Promise.resolved(value: any): any
	return value
end

return Promise
