--!strict
-- Fictional server-only package for this fixture; see
-- tests/fixtures/packages/README.md.
local FastSpawn = {}

function FastSpawn.spawn(task_: () -> ())
	task.spawn(task_)
end

return FastSpawn
