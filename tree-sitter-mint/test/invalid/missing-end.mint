-- expect-node: class_name_directive, field_declaration
className Door
var hp = 1

func Open()
    if hp > 0 then
        hp -= 1

func Close()
end
