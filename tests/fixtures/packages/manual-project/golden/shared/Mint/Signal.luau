--!strict
-- SignalPlus returns a constructor function, not a module with .new.
local createSignal = require(script.Parent.vendor.SignalPlus)
export type Signal<Parameters...> = createSignal.Signal<Parameters...>
local function new<Parameters...>(): Signal<Parameters...>
    return createSignal() :: any
end
return { new = new }
