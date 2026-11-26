--!strict
@server
@replicated
-- <- attribute
--^^^^^^^^^ attribute
className Enemy
pooled

@replicated var hp: number = 100
-- <- attribute
--^^^^^^^^^ attribute
--          ^^^ keyword
--              ^^ property
@replicated reactive var state: CombatState = CombatState.Idle
--          ^^^^^^^^ keyword
--                              ^^^^^^^^^^^ type
--                                            ^^^^^^^^^^^ variable
--                                                        ^^^^ property
@replicated var loot: { string } = {}
--                    ^ punctuation.bracket
--                      ^^^^^^ type.builtin

@component
-- <- attribute
--^^^^^^^^ attribute
@bind(Enemy)
-- <- attribute
--^^^ attribute
--    ^^^^^ variable
@ready var view: Frame = nil
-- <- attribute
--^^^^ attribute

@remote(to = server)
-- <- attribute
--^^^^^ attribute
static func Hit(amount: number)
    hp -= amount
    replicate(hp)
--  ^^^^^^^^^ keyword
--            ^^ variable
end
