//! Syntax compatibility probes retained from the feasibility spike.
#[cfg(test)]
fn syntax_cases() -> Vec<(&'static str, &'static str)> {
    vec![
        ("type annotations", "local count: number = 1"),
        ("generics", "local function id<T>(x: T): T return x end"),
        (
            "type packs",
            "type Pack<T...> = () -> T...\nlocal function f<T...>(...: T...): T... return ... end",
        ),
        ("typeof", "local value: typeof(game) = game"),
        ("type casts ::", "local value = candidate :: number"),
        ("compound assignment", "local n = 0\nn += 1\nn ..= \"!\""),
        (
            "continue",
            "for i = 1, 3 do if i == 2 then continue end end",
        ),
        (
            "if-expressions",
            "local result = if ready then 1 elseif waiting then 2 else 0",
        ),
        (
            "string interpolation",
            "local x = 4\nlocal text = `x = {x}`",
        ),
        (
            "generalized iteration",
            "for key, value in {a = 1, b = 2} do print(key, value) end",
        ),
        (
            "attributes @native and @checked",
            "@native local function fast() end\n@checked local function checked() end",
        ),
        (
            "read/write table properties",
            "type Props = { read health: number, write speed: number }",
        ),
        ("export type", "export type Public = { value: number }"),
        (
            "singleton, union, intersection types",
            "type S = \"red\" | \"blue\"\ntype B = true | false\ntype I = {x: number} & {y: number}",
        ),
        (
            "--!strict and --!native comments",
            "--!strict\n--!native\nlocal n: number = 1",
        ),
        (
            "underscored, binary, hexadecimal numbers",
            "local a = 1_000\nlocal b = 0b1010\nlocal c = 0xFF",
        ),
        ("varargs", "local function collect(...) return ... end"),
        ("goto/labels (not standard Luau)", "::again::\ngoto again"),
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn supported_luau_syntax_and_goto_gate() {
        for (name, source) in super::syntax_cases() {
            let result = full_moon::parse(source);
            if name.starts_with("goto") {
                assert!(result.is_err(), "{name}");
            } else {
                assert!(result.is_ok(), "{name}: {result:?}");
            }
        }
    }
}
