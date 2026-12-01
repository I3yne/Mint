local Enemy = require('./out/shared/Enemy')
local Villager = require('./out/shared/Villager')
local Audit = require('./out/shared/Mint/Audit')
local enemy = Enemy.new()
local villager = Villager.new()
assert(Audit.count() == 1, 'only the annotated class is recorded; got ' .. tostring(Audit.count()))
enemy:Destroy()
villager:Destroy()
assert(Audit.count() == 2)
local entries = Audit.entries()
assert(entries[1].event == 'init' and entries[1].className == 'Enemy' and entries[1].category == 'combat')
assert(entries[2].event == 'destroy' and entries[2].className == 'Enemy')
local names = {}
for _, entry in entries do
	table.insert(names, entry.event .. ':' .. entry.className)
end
print('audit entries: ' .. table.concat(names, ', '))
print('plugin example runtime passed')
