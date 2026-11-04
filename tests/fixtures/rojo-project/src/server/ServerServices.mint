--!strict
@server
className ServerServices
service RunService
func IsRunning(): boolean
    return RunService:IsRunning()
end
func OpenStore()
    local store = DataStoreService:GetDataStore("MintTest")
    print(store)
end
