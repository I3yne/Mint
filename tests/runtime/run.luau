-- Run standalone runtime tests deterministically; errors propagate as a non-zero exit.
local fs = require("@lune/fs")
local tests = {}
for _, name in fs.readDir("tests/runtime") do
    if string.match(name, "%.test%.luau$") then table.insert(tests, name) end
end
table.sort(tests)
assert(#tests > 0, "no runtime tests found")
for _, name in tests do
    print("running " .. name)
    assert(require("./" .. string.gsub(name, "%.luau$", "")))
end
print("runtime test runner passed")
