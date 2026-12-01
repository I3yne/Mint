--!strict
-- <- preproc
-- A door that opens for its owner.
-- <- comment
--- Documentation comment.
-- <- comment.doc
@server
-- <- attribute
--^^^^^ attribute
className Door
-- <- keyword
--        ^^^^ type
extends Base
-- <- keyword
--      ^^^^ type
implements Damageable, Named
-- <- keyword
--         ^^^^^^^^^^ type
--                   ^ punctuation.delimiter
--                     ^^^^^ type
service Players, RunService
-- <- keyword
--      ^^^^^^^ type
package Greeter, Promise
-- <- keyword
--      ^^^^^^^ type
--               ^^^^^^^ type
service {
-- <- keyword
    ReplicatedStorage, -- hand-made comment
--  ^^^^^^^^^^^^^^^^^ type
--                     ^^^^^^^^^^^^^^^^^^ comment
    ServerScriptService,
--  ^^^^^^^^^^^^^^^^^^ type
}
package {
-- <- keyword
    Zoneplus,
--  ^^^^^^^^ type
    FastRay,
--  ^^^^^^^ type
}
tags Door, Openable
-- <- keyword
--   ^^^^ label
--         ^^^^^^^^ label
pooled 16
-- <- keyword
--     ^^ number
use Health, "./parts/Hinge"
-- <- keyword
--  ^^^^^^ type
--          ^^^^^^^^^^^^^^^ string

local RATE = 0.5
-- <- keyword
--    ^^^^ constant
--         ^ operator
--           ^^^ number

var hp: number = 100
-- <- keyword
--  ^^ property
--    ^ punctuation.delimiter
--      ^^^^^^ type.builtin
--             ^ operator
--               ^^^ number
var owner: Player? = nil
--         ^^^^^^ type
--               ^ operator
--                   ^^^ constant.builtin
var speed := 12
--        ^^ operator
private static var count: number = 0
-- <- keyword
--      ^^^^^^ keyword
--             ^^^ keyword
--                 ^^^^^ property
reactive var shown: boolean = false
-- <- keyword
--                            ^^^^^ boolean
@ready var gui: Frame = script.Parent
-- <- attribute
--^^^^ attribute
--     ^^^ keyword
--                      ^^^^^^ variable
--                            ^ punctuation.delimiter
--                             ^^^^^^ property
has inventory := Inventory.new(8) delegates Add, Remove
-- <- keyword
--  ^^^^^^^^^ property
--               ^^^^^^^^^ type
--                         ^^^ constructor
--                                ^^^^^^^^^ keyword
--                                          ^^^ function
--                                               ^^^^^^ function
requires var maxHp: number
-- <- keyword
--       ^^^ keyword
--           ^^^^^ property
requires func Die()
--       ^^^^ keyword
--            ^^^ function

signal Opened(by: Player)
-- <- keyword
--     ^^^^^^ function
--           ^ punctuation.bracket
--            ^^ variable.parameter
--                ^^^^^^ type

func Open(by: Player, force: boolean): boolean
-- <- keyword
--   ^^^^ function
--        ^^ variable.parameter
--                    ^^^^^ variable.parameter
--                                     ^^^^^^^ type.builtin
    if force or by == owner then
--  ^^ keyword
--     ^^^^^ variable
--           ^^ keyword
--                 ^^ operator
--                          ^^^^ keyword
        hp -= 1
--         ^^ operator
        Opened:Fire(by)
--      ^^^^^^ variable
--            ^ punctuation.delimiter
--             ^^^^ function
        self.shown = true
--      ^^^^ variable.special
--           ^^^^^ property
--                   ^^^^ boolean
        return true
--      ^^^^^^ keyword
    end
--  ^^^ keyword
    return false
end
-- <- keyword

private func Reset()
-- <- keyword
--      ^^^^ keyword
end

override func Tick(dt: number)
-- <- keyword
    super.Tick(dt)
--  ^^^^^ variable.special
--        ^^^^ function
end

@remote(to = all, timeout = 5)
-- <- attribute
--^^^^^ attribute
--     ^ punctuation.bracket
--      ^^ property
--                ^^^^^^^ property
--                          ^ number
static func Ping(n: number)
-- <- keyword
--     ^^^^ keyword
--          ^^^^ function
end
