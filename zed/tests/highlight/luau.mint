className Sample

type Pair<K, V = any> = { key: K, value: V }
-- <- keyword
--   ^^^^ type
--       ^ punctuation.bracket
--        ^ type
--               ^^^ type.builtin
--                  ^ punctuation.bracket
--                        ^^^ property
export type Handler = (name: string, ...number) -> boolean
-- <- keyword
--     ^^^^ keyword
--                     ^^^^ variable.parameter
--                                   ^^^ operator
--                                              ^^ operator
type Shape = { read x: number } | (typeof(workspace) & Other)
--             ^^^^ keyword
--                              ^ operator
--                                 ^^^^^^ keyword
--                                                   ^ operator

local function clamp(x: number): number
-- <- keyword
--    ^^^^^^^^ keyword
--             ^^^^^ function
    return math.clamp(x, 0, 1)
--         ^^^^ variable
--              ^^^^^ function
end

func Run(items: { Item })
    local total, name = 0, "a\n\"b\" \u{41}"
--  ^^^^^ keyword
--        ^^^^^ variable
--                      ^ number
--                         ^^ string
--                           ^^ string.escape
--                             ^^ string.escape
    local single = 'it\'s'
--                 ^^^ string
--                    ^^ string.escape
    local long = [[ not -- a comment ]]
--               ^^^^^^^^^^^^^^^^^^^^^^ string
    local text = `total {total + 1} of {#items}`
--               ^^^^^^^ string
--                      ^ punctuation.special
--                       ^^^^^ variable
--                            ^ embedded
--                             ^ operator
--                               ^ number
--                                ^ punctuation.special
--                                  ^^ string
    local numbers = { 0xFF, 0b1010, 1_000, 2.5e-3, .5 }
--                    ^^^^ number
--                          ^^^^^^ number
--                                  ^^^^^ number
--                                         ^^^^^^ number
--                                                 ^^ number
    local config = {
        speed = 16,
--      ^^^^^ property
        ["key"] = true;
--      ^ punctuation.bracket
--                    ^ punctuation.delimiter
        nested = { 1, 2 },
    }
    for i = 1, #items do
--  ^^^ keyword
--             ^ operator
--                    ^^ keyword
        if i % 2 == 0 and not done then
--                    ^^^ keyword
--                        ^^^ keyword
            continue
--          ^^^^^^^^ keyword
        elseif i > 10 or false then
--      ^^^^^^ keyword
--                    ^^ keyword
            break
--          ^^^^^ keyword
        else
--      ^^^^ keyword
            total += items[i].cost
--                ^^ operator
--                            ^^^^ property
        end
    end
    for key, value in pairs(config) do
--                 ^^ keyword
--                    ^^^^^ function
    end
    while total > 0 do
--  ^^^^^ keyword
        total -= 1
    end
    repeat
--  ^^^^^^ keyword
        total += 1
    until total >= 3
--  ^^^^^ keyword
    do
--  ^^ keyword
        local callback = function(a: number, ...): number
--                       ^^^^^^^^ keyword
--                                ^ variable.parameter
--                                           ^^^ variable.special
            return a + select("#", ...)
        end
    end
    local value = (items :: any) :: number
--                       ^^ operator
    local picked = if total > 1 then "many" elseif total == 1 then "one" else nil
--                 ^^ keyword
--                              ^^^^ keyword
--                                          ^^^^^^ keyword
--                                                                       ^^^^ keyword
--                                                                            ^^^ constant.builtin
    local size = -total ^ 2 .. "px"
--               ^ operator
--                      ^ operator
--                          ^^ operator
    obj:Method(1)
--  ^^^ variable
--      ^^^^^^ function
    function config.nested:reset()
--  ^^^^^^^^ keyword
    end
    return total, nil
--  ^^^^^^ keyword
end
