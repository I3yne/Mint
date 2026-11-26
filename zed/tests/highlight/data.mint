enum DoorState
-- <- keyword
--   ^^^^^^^^^ enum
    Open
--  ^^^^ variant
    Closed
--  ^^^^^^ variant
end
-- <- keyword

struct DamageRecord
-- <- keyword
--     ^^^^^^^^^^^^ type
    amount: number = 10
--  ^^^^^^ property
--          ^^^^^^ type.builtin
--                   ^^ number
    state: DoorState = DoorState.Open
--         ^^^^^^^^^ type
end

interface Damageable
-- <- keyword
--        ^^^^^^^^^^ type
    func Damage(amount: number): boolean
--  ^^^^ keyword
--       ^^^^^^ function
    signal Died(by: Player?)
--  ^^^^^^ keyword
--         ^^^^ function
end
