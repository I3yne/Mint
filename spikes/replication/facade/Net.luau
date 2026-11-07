--!strict
-- R0 SPIKE stub with the shape the real runtime will have.
local Net = {}
export type Spec = { name: string }

function Net.fireServer(_spec: Spec, ...: any): () end
function Net.invokeServer(_spec: Spec, _timeout: number?, ...: any): any
    return nil
end
return Net
