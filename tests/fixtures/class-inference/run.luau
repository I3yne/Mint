local Owner = require('./out/shared/Owner')
local Checker = require('./out/shared/Checker')
local a = Owner.new()
local b = Owner.new()
a.stats.score = 10
assert(b.stats.score == 4)
assert(a:Fresh().score == 4)
assert(Checker.new():Check(a.stats))
print('class inference runtime check passed')
