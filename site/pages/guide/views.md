# Client views

## The problem

For every replicated enemy the client wants something of its own: a model, a health bar, a sound. That means creating it when the replica appears, updating it when a field changes, and destroying it when the replica goes, for every class, without leaks.

## The smallest solution

A client class bound to a replicated class. Needs `plugins = replication`.

```mint check id=view project=view plugins=replication
--!strict
@client
@bind(Slime)
className SlimeView

var Label: string = ""

func _init()
    Label = "slime " .. target.Id
    Show(target.Hp)
end

func Show(hp: number)
    print(Label, "has", hp, "hp")
end

on target.HpChanged(new: number, old: number)
    Show(new)
end

func _destroy()
    print(Label, "removed")
end
```

```mint check id=slime project=view plugins=replication
--!strict
@server
@replicated
className Slime

@replicated var Hp: number = 30

func Damage(amount: number)
    Hp -= amount
end
```

- Mint creates one `SlimeView` for each `Slime` replica and destroys it when the replica is removed.
- `target` is the replica: `target.Hp`, `target.Id`.
- `on target.<Field>Changed(new, old)` handles a change of one field.
- Clean up in `_destroy`, or give things to the `maid`.

You never write `SlimeView.new`.

## What it compiles to

```luau generated=view
--!strict
local Slime = require(game:GetService("ReplicatedStorage").MintShared.SlimeReplica); type Slime = Slime.SlimeReplica; local __mint_Object = require(game:GetService("ReplicatedStorage").MintShared.Mint.Object); local __mint_Maid = require(game:GetService("ReplicatedStorage").MintShared.Mint.Maid); local __mint_Binding = require(game:GetService("ReplicatedStorage").MintShared.Mint.Binding); local SlimeView = {} :: any; SlimeView.__index = SlimeView; SlimeView.__mint = true; SlimeView.Destroy = __mint_Object.Destroy; SlimeView.HasTag = __mint_Object.HasTag;





function SlimeView._init(self: SlimeViewInternal)
    self.Label = "slime " .. self.target.Id
    self:Show(self.target.Hp)
end

function SlimeView.Show(self: SlimeViewInternal, hp: number)
    print(self.Label, "has", hp, "hp")
end

function SlimeView.__on_target_HpChanged_0(self: SlimeViewInternal, new: number, old: number)
    self:Show(new)
end

function SlimeView._destroy(self: SlimeViewInternal) if rawget(self :: any, "__destroying") and (getmetatable(self :: any) :: any)._destroy ~= SlimeView._destroy then rawset(self :: any, "__parentDestroyCalled", true) end;
    print(self.Label, "removed")
end
-- [mint] generated
export type SlimeView = { Label: string, target: Slime, Destroy: (self: SlimeView) -> (), HasTag: (self: SlimeView, tag: string) -> boolean, _init: (self: SlimeView) -> (), Show: (self: SlimeView, hp: number) -> (), _destroy: (self: SlimeView) -> () }
type SlimeViewInternal = SlimeView & { maid: __mint_Maid.Maid }
function SlimeView.new(__mint_target: Slime): SlimeView
    local self = (setmetatable({ Label = "", target = nil } :: any, SlimeView) :: any) :: SlimeViewInternal
    self.target = __mint_target;
    self.maid = __mint_Maid.new() :: any
    self:_init()
    task.spawn(function()
        if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") then return end
        self.maid:Connect((self.target.HpChanged :: any), function(...) if not __mint_Object.is(self) or rawget(self :: any, "__destroyed") or rawget(self :: any, "__destroying") then return end; SlimeView.__on_target_HpChanged_0(self, ...) end)
    end)
    return self
end
function SlimeView.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == SlimeView or (type(mt) == "table" and mt.__parent == SlimeView)
end
function SlimeView.cast(obj: any): SlimeView?
    if SlimeView.is(obj) then return obj :: SlimeView end
    return nil
end
__mint_Binding.register(SlimeView, Slime, "SlimeView")
type SlimeViewClass = { new: (__mint_target: Slime) -> SlimeView, is: (obj: any) -> boolean, cast: (obj: any) -> SlimeView?, Destroy: (self: SlimeView) -> (), HasTag: (self: SlimeView, tag: string) -> boolean, _init: (self: SlimeView) -> (), Show: (self: SlimeView, hp: number) -> (), _destroy: (self: SlimeView) -> () }
return SlimeView :: SlimeViewClass
```

## Watch for

- **A view is a plain root class.** It cannot be pooled, cannot have a parent or use components, and its `_init` takes no parameters.
- **`_init` runs when the replica arrives**, with the fields it had at that moment. For a player who joins late that is the current state, not the history.
- **An error in a view's `_init` or `_destroy`** is caught: the other views are still created and removed. A debug build reports it as [`MINT2006`](../reference/errors#MINT2006).
- **One view class per replicated class** is the tested case.
- **A view is client state.** Nothing in it goes back to the server; for that, call a [remote](./remotes).

## Verified

Covered by headless tests with simulated clients. In Roblox Studio, with two clients, the owner ran views being created for existing and new replicas, updated, and destroyed, in the arena example. The error report for a view (`MINT2006`) has never been seen in Studio. See the [verification status](../project/verification#views).
