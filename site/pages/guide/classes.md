# Classes

## The problem

A class in plain Luau is a page of ceremony: a table, `__index`, a constructor that builds another table, a type that repeats every field, and `self.` in front of everything. None of it says anything about your game.

## The smallest solution

A `.mint` file is a class. Declare what it has; write the methods.

```mint check id=account
--!strict
className Account

var Balance: number = 0
private var History: { number } = {}

func _init(opening: number)
    Balance = opening
end

func Deposit(amount: number)
    Balance += amount
    table.insert(History, amount)
end

func CanAfford(price: number): boolean
    return Balance >= price
end
```

Another file uses it by name:

```mint fragment=body id=use-account project=acct
local account = Account.new(100)
account:Deposit(50)
print(account:CanAfford(120))
account:Destroy()
```

```mint check name=Account project=acct
--!strict
className Account

var Balance: number = 0

func _init(opening: number)
    Balance = opening
end

func Deposit(amount: number)
    Balance += amount
end

func CanAfford(price: number): boolean
    return Balance >= price
end
```

- `var` declares a field with its type and default. `private` hides it from other files' types.
- `_init` is the constructor body; its parameters are the parameters of `Account.new`.
- In a method, a bare field name is the field of this object, and a bare method name is a call on this object.
- There is no import: `Account` is found by its name.

## What it compiles to

```luau generated=account
--!strict
local __mint_Object = require(script.Parent.Mint.Object); local Account = {} :: any; Account.__index = Account; Account.__mint = true; Account.Destroy = __mint_Object.Destroy; Account.HasTag = __mint_Object.HasTag;


local function __def_History() return {} end

function Account._init(self: AccountInternal, opening: number)
    self.Balance = opening
end

function Account.Deposit(self: AccountInternal, amount: number)
    self.Balance += amount
    table.insert(self.History, amount)
end

function Account.CanAfford(self: AccountInternal, price: number): boolean
    return self.Balance >= price
end
-- [mint] generated
export type Account = { Balance: number, Destroy: (self: Account) -> (), HasTag: (self: Account, tag: string) -> boolean, _init: (self: Account, opening: number) -> (), Deposit: (self: Account, amount: number) -> (), CanAfford: (self: Account, price: number) -> boolean }
type AccountInternal = Account & { History: { number } }
function Account.new(opening: number): Account
    local self = (setmetatable({ Balance = 0, History = __def_History() } :: any, Account) :: any) :: AccountInternal
    self:_init(opening)
    return self
end
function Account.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Account or (type(mt) == "table" and mt.__parent == Account)
end
function Account.cast(obj: any): Account?
    if Account.is(obj) then return obj :: Account end
    return nil
end
type AccountClass = { new: (opening: number) -> Account, is: (obj: any) -> boolean, cast: (obj: any) -> Account?, Destroy: (self: Account) -> (), HasTag: (self: Account, tag: string) -> boolean, _init: (self: Account, opening: number) -> (), Deposit: (self: Account, amount: number) -> (), CanAfford: (self: Account, price: number) -> boolean }
return Account :: AccountClass
```

Your methods are where you wrote them, line for line. Above them, on the header's line, is the class table. Below the marker is what you did not have to write: the exported type (without `History`, which is private), the constructor, and `is` and `cast`.

## Inheritance

```mint check id=savings project=inherit
--!strict
className Savings
extends Wallet

var Rate: number = 0.02

override func Describe(): string
    return super.Describe() .. " (savings)"
end

func AddInterest()
    Balance += Balance * Rate
end
```

```mint check id=wallet project=inherit
--!strict
className Wallet

var Balance: number = 0

func Describe(): string
    return "balance " .. Balance
end
```

One parent per class. `override` is required to replace a method; `super.Method(...)` calls the parent's, with a dot. For reuse across unrelated classes, [components](./components) are usually the better tool.

## Watch for

- **Call `Destroy`.** An object with handlers or a `maid` holds connections until it is destroyed.
- **No shadowing.** A local or parameter must not have the name of a member: `func SetBalance(Balance: number)` is an error. Name the parameter differently.
- **Methods are not values.** `button.Activated:Connect(Deposit)` does not work; write `function() Deposit(1) end`.
- **Top-level `local function` cannot see members.** It is ordinary Luau outside the class. Use `private func` when it needs the object.
- **Type the tables.** `var Items := {}` cannot infer an element type; write `var Items: { string } = {}`.

## Verified

Compilation of everything above is covered by the tests of the gate and by this page's own blocks. The `combat` example, built from classes like these, was run in Roblox Studio by the project's owner, and so was the check that an error's line in Studio is the `.mint` line. See the [verification status](../project/verification#classes).
