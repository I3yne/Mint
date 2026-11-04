--!strict
-- SignalPlus returns a constructor function, not a module with .new.
local createSignal = require(script.Parent.vendor.SignalPlus)
export type Signal<Parameters...> = createSignal.Signal<Parameters...>
return { new = createSignal }
