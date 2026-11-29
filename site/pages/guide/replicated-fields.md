# Replicated fields

## The problem

The server knows the enemy's health; every client must show it. By hand that is a remote per change, a table of objects by id on each client, a snapshot for players who join late, and code to remove what was destroyed.

## The smallest solution

Mark the class and the fields. Needs `plugins = replication`.

```mint check id=enemy project=rep plugins=replication
--!strict
@server
@replicated
className Slime

@replicated var Hp: number = 30
@replicated var Position: Vector3 = Vector3.zero
var Target: Player? = nil

func Damage(amount: number)
    Hp -= amount
    if Hp <= 0 then
        self:Destroy()
    end
end
```

On the server nothing else changes: `Slime.new()`, `slime:Damage(5)`. Each client gets a **replica** of every `Slime`: an object with `Hp` and `Position`, kept up to date. `Target` is not marked and stays on the server.

A client reads replicas through the name of the class:

```mint check id=counter project=rep plugins=replication
--!strict
@client
className SlimeCounter

on Startup()
    Slime.onEach(function(slime)
        print("a slime with", slime.Hp, "hp")
        slime.HpChanged:Connect(function(new: number, old: number)
            print("hp", old, "->", new)
        end)
        slime.Destroyed:Connect(function()
            print("a slime is gone")
        end)
    end)
end

static func Alive(): number
    return Slime.count()
end
```

| On a client | Meaning |
|---|---|
| `Slime.onEach(fn)` | call `fn` for every replica that exists and every one that appears later |
| `Slime.getAll()`, `Slime.count()`, `Slime.getById(id)` | the client's current view |
| `Slime.Added`, `Slime.Removed` | signals |
| `slime.Hp` | the field, read-only |
| `slime.HpChanged`, `slime.Destroyed` | signals of one replica |

There is no `Slime.new` on a client and no methods on a replica.

## State of a System

A `@server` System can replicate its fields too. There is one of it, so clients read the fields directly:

```mint check id=match project=sys plugins=replication
--!strict
@server
@replicated
extends System
className Match

@replicated var Round: number = 0

func Next()
    Round += 1
end
```

```mint check id=matchhud project=sys plugins=replication
--!strict
@client
extends System
className MatchHud

on Startup()
    Match.onReady(function()
        print("round", Match.Round)
    end)
    Match.RoundChanged:Connect(function(new: number)
        print("round", new)
    end)
end
```

Before `onReady` fires, the client has the defaults, not the server's values.

## What it compiles to

```luau generated=enemy
--!strict
local __mint_Object = require(game:GetService("ReplicatedStorage").MintShared.Mint.Object); local __mint_Rep = require(game:GetService("ReplicatedStorage").MintShared.Mint.Replication); local Slime = {} :: any; Slime.__index = Slime; Slime.__mint = true; Slime.Destroy = __mint_Object.Destroy; Slime.HasTag = __mint_Object.HasTag; Slime.__repId = 733101947; Slime.__repName = "Slime"; __mint_Rep.describe(733101947, "Slime", { "Hp", "Position" }, 20); local __rmark = __mint_Rep.mark(Slime); Slime.__rregister = __mint_Rep.register; Slime.__runregister = __mint_Rep.unregister;







function Slime.Damage(self: SlimeInternal, amount: number)
    do local __rold1 = self.Hp; self.Hp -= amount; if self.Hp ~= __rold1 then __rmark(self, 0) end end
    if self.Hp <= 0 then
        self:Destroy()
    end
end

function Slime.Destroy(self: any)
    if rawget(self, "__destroyed") then return end
    if rawget(self, "__mintReplicated") then Slime.__runregister(self) end
    __mint_Object.Destroy(self)
end
-- [mint] generated
export type Slime = { Hp: number, Position: Vector3, Target: Player?, Destroy: (self: Slime) -> (), HasTag: (self: Slime, tag: string) -> boolean, Damage: (self: Slime, amount: number) -> () }
type SlimeInternal = Slime & {  }
function Slime.new(): Slime
    local self = (setmetatable({ Hp = 30, Position = Vector3.zero, Target = nil } :: any, Slime) :: any) :: SlimeInternal
    Slime.__rregister(self)
    return self
end
function Slime.is(obj: any): boolean
    if type(obj) ~= "table" then return false end
    local mt = getmetatable(obj) :: any
    return mt == Slime or (type(mt) == "table" and mt.__parent == Slime)
end
function Slime.cast(obj: any): Slime?
    if Slime.is(obj) then return obj :: Slime end
    return nil
end
type SlimeClass = { new: () -> Slime, is: (obj: any) -> boolean, cast: (obj: any) -> Slime?, Destroy: (self: Slime) -> (), HasTag: (self: Slime, tag: string) -> boolean, Damage: (self: Slime, amount: number) -> () }
return Slime :: SlimeClass
```

Each write to a replicated field became a write plus a mark that the field changed. The marks are collected and sent together, `replicationRate` times a second (20 by default), so ten writes to `Hp` within one interval send one value.

## Watch for

- **Write through the object itself.** The compiler marks writes it can see: `Hp -= 1` or `self.Hp = 1` in the class. A write from another file (`slime.Hp = 1`) is a build error. A write through an alias inside the class is not seen.
- **Tables are sent whole, and some changes to them need `replicate(field)`.** The compiler marks an in-place write it can see in the class: `Loot[1] = item`, `Position.x = 4`, `table.insert(Loot, item)`, `table.remove(Loot)`. A table cannot be compared, so it is sent after every such write. A change it cannot see, such as another function that receives the table and changes it, needs `replicate(Loot)` afterwards.
- **Everything marked goes to every client.** There is no per-player filtering. Do not replicate what a player must not know.
- **At most 32 replicated fields per class.**
- **Allowed types** are the same as for remotes, without Instances.
- **Do not read replicas before start-up.** Connect in `on Startup`, as above.
- **Clients cannot write.** In a debug build a write to a replica raises an error; in a release build it changes that client's copy only. The server never reads client state.
- **`@replicated(rate = 5)`** on the class sends it at another rate than the project's.

In a debug build, an audit looks every few seconds for a replicated field whose value differs from what was sent, and reports it as [`replication-desync`](../reference/lints#replication-desync). That is how a missed `replicate(...)` shows up.

## Verified

The wire format, batching, late join and destruction are covered by headless tests with a simulated server and clients. In Roblox Studio, with two clients, the owner ran creation, updates, destruction, late join, the two rates and Systems with replicated state. Not verified in Studio: a player who leaves and joins again, and a server that kicks a player. See [The replication model](../concepts/replication) and the [verification status](../project/verification#replication).
