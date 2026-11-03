--!strict
local Tester = {} :: any; Tester.__index = Tester;
function Tester.Check(self: TesterInternal, value: any): boolean
    return Tester.is(value)
end
-- [mint] generated
export type Tester = { Check: (self: Tester, value: any) -> boolean }
type TesterInternal = Tester & {  }
function Tester.new(): Tester
    local self = (setmetatable({  } :: any, Tester) :: any) :: TesterInternal
    return self
end
function Tester.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Tester or (type(mt) == "table" and mt.__parent == Tester)
end
function Tester.cast(obj: any): Tester?
    if Tester.is(obj) then return obj :: Tester end
    return nil
end
type TesterClass = { new: () -> Tester, is: (obj: any) -> boolean, cast: (obj: any) -> Tester?, Check: (self: Tester, value: any) -> boolean }
return Tester :: TesterClass
