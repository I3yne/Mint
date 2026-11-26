--!strict
@client
-- <- attribute
--^^^^^ attribute
name InputSystem
-- <- keyword
--   ^^^^^^^^^^^ type
dynamic tags
-- <- keyword
--      ^^^^ keyword
tracked tags Enemy
-- <- keyword
--      ^^^^ keyword
--           ^^^^^ label

on Startup() before Spawner priority 10
-- <- keyword
-- ^^^^^^^ function
--           ^^^^^^ keyword
--                  ^^^^^^^ type
--                          ^^^^^^^^ keyword
--                                   ^^ number
end

on Heartbeat(dt: number) after Physics, Input priority -2
-- <- keyword
-- ^^^^^^^^^ function
--           ^^ variable.parameter
--                       ^^^^^ keyword
--                             ^^^^^^^ type
--                                      ^^^^^ type
--                                            ^^^^^^^^ keyword
    match state
--  ^^^^^ keyword
--        ^^^^^ variable
    case InputState.Idle, InputState.Held
--  ^^^^ keyword
--       ^^^^^^^^^^ variable
--                  ^^^^ property
        Step(dt)
--      ^^^^ function
    else
--  ^^^^ keyword
        replicate(state)
--      ^^^^^^^^^ keyword
    end
--  ^^^ keyword
    if target is Enemy and not (other is Door) then
--            ^^ keyword
--               ^^^^^ type
--                     ^^^ keyword
--                         ^^^ keyword
--                                    ^^ keyword
--                                       ^^^^ type
    end
end

on Players.PlayerAdded(player: Player)
-- <- keyword
-- ^^^^^^^ variable
--         ^^^^^^^^^^^ function
--                     ^^^^^^ variable.parameter
end

on GetSignal("Hit").Fired(amount)
-- ^^^^^^^^^ variable
--           ^^^^^ string
--                  ^^^^^ function
end
