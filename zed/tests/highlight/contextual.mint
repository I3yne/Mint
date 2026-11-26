className Words

var name: string = "x"
--  ^^^^ property
var tags = {}
--  ^^^^ property

func Use(before, after, priority)
--       ^^^^^^ variable.parameter
--               ^^^^^ variable.parameter
--                      ^^^^^^^^ variable.parameter
    local on, var, func, signal = 1, 2, 3, 4
--        ^^ !keyword
--            ^^^ !keyword
--                 ^^^^ !keyword
--                       ^^^^^^ !keyword
    local has, use, service, pooled = 1, 2, 3, 4
--        ^^^ !keyword
--             ^^^ !keyword
--                  ^^^^^^^ !keyword
--                           ^^^^^^ !keyword
    local found = string.match(name, "x")
--                       ^^^^^ !keyword
--                       ^^^^^ function
    local t = { enum = 1, struct = 2, is = 3, case = 4, extends = 5 }
--              ^^^^ property
--                        ^^^^^^ property
--                                    ^^ property
--                                            ^^^^ property
--                                                      ^^^^^^^ property
    return t.on + t.match + t.interface
--           ^^ property
--                  ^^^^^ property
--                            ^^^^^^^^^ property
end
-- A keyword inside a comment or a string stays what it is: func var on
--                                                          ^^^^ comment
--                                                               ^^^ comment
var text = "func var on end"
--          ^^^^ string
--               ^^^ string
