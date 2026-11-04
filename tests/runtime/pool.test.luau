local Pool = require("../../runtime/Pool")
local pool = Pool.new(2)
local a, b, c = pool:Take(), pool:Take(), pool:Take()
assert(a ~= b and b ~= c and c ~= a)
assert(a.__mintGeneration == 1)
a.value = 42
pool:Put(a)
assert(a.__destroyed and a.value == nil)
local again = pool:Take()
assert(rawequal(a, again) and again.__mintGeneration == 2 and again.__destroyed == nil)
print("pool free list passed")
return true
