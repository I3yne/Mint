-- Lune cannot execute the Wally link modules (they address the game tree with
-- `script.Parent`), so this exercises the hand-installed package only; the
-- Wally-backed classes are verified by `mint check` and luau-lsp.
local ManualUser = require('./out/shared/common/ManualUser')
local user = ManualUser.new()
assert(user:Greet("Mint") == "Hello, Mint!")
print('packages example runtime passed')
