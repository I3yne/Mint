-- The Round 5 case: `clName` for `className`.
-- expect-node: field_declaration, method_declaration, signal_declaration
clName Door

var hp: number = 100
signal Opened()

func Open()
    hp -= 1
end
