--!strict
className ServiceUser
service Players, RunService
func IsRunning(): boolean
    return RunService:IsRunning()
end
