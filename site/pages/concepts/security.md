# Replication and security

Mint generates the plumbing between server and client. It does not make a game secure. This page says exactly where the line is.

## What Mint does

**For remotes that clients call:**

- The runtime checks every argument against the declared type before your function runs: a number is a number, a string is a string no longer than its bound, an array has no more elements than its bound, an enum value is a member of the enum, a struct has the declared fields.
- It rate-limits each player on each remote (`remoteRate` calls per `remoteWindow` seconds).
- A call that fails either check is dropped. Your function is not called; `Net.Violation` fires so that the game can react.
- An error inside your function is caught. It does not reach the caller, and a request returns `nil`.

**For replicated fields:**

- The server never accepts state from a client. There is no message with which a client could set a replicated field.

## What Mint does not do

- **It does not check that a call makes sense.** A valid `Shop.Buy("sword")` from a player who has no money, is nowhere near the shop, or sends it thirty times a second within the rate limit, reaches your function. Ownership, cost, distance, cooldown and game state are yours to check, in the function, on the server.
- **It does not hide anything.** Every replicated field goes to every client. Never replicate a secret: another player's inventory, hidden roles, the answer to a puzzle. A value a client should not know must not be in a replicated field.
- **It does not protect client memory.** A replica is a table on the player's machine. An exploiter can read all of it and change their own copy. Nothing the client holds is evidence of anything.
- **It never kicks or bans.** A violation is reported; the policy is the game's.
- **It does not authenticate anything beyond what Roblox does.** The `player` argument is the one Roblox attaches to the remote event.
- **It cannot make an exposed remote unexposed.** Every `@remote` of a server class can be fired by any client at any time with any arguments. Declare only what a client is allowed to ask.

## A rule of thumb

Treat a `@remote` in a server class as a public web endpoint, and a `@replicated` field as text on a public page. Mint validates the shape of the request and delivers the page. Whether the request should be granted, and whether the text should be public, are decisions only you can make.

```mint check id=secure plugins=replication
--!strict
@server
className Vault

static var Gold: number = 100
static var LastUse: { [Player]: number } = {}

@remote(amount = { min = 1, max = 10 })
static func Withdraw(player: Player, amount: number)
    -- Mint has checked: amount is a number from 1 to 10, and the rate limit.
    -- Everything below is the game's own check.
    local now = os.clock()
    if now - (LastUse[player] or 0) < 2 then
        return
    end
    if amount > Gold then
        return
    end
    LastUse[player] = now
    Gold -= amount
end
```

## What is verified

Validation, rate limiting and error isolation are covered by headless tests in Lune. In Roblox Studio the project's owner ran them between a real server and client: rejected payloads, the rate limit, the violation signal, and handler errors that stay on the server. Writing the steps for that sitting found a real hole, a struct argument that was accepted with extra fields, which was fixed before the run. No security review by anyone else has taken place, and nothing was tested against an exploit tool. See the [verification status](../project/verification).
