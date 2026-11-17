--!strict
-- [mint] generated binding loader
type Loader = { loaded: boolean, load: () -> Loader }
local MintRemotes: Loader = { loaded = false, load = nil :: any }
function MintRemotes.load(): Loader
    if MintRemotes.loaded then return MintRemotes end
    MintRemotes.loaded = true
    local _ = require("./View")
    local Binding = require("../shared/Mint/Binding")
    Binding.start()
    local Mint = require("../shared/Mint/Mint")
    Mint.addLeakReporter(Binding.leakReport)
    return MintRemotes
end
return MintRemotes
