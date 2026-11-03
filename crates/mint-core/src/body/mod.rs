//! Body parsing and name resolution. The original spike remains in spikes/.
mod spike;
mod syntax;
pub use spike::{
    FreeReference, ParamSpec, ResolveDiagnostic, SourceLocation, free_references, resolve_body,
    resolve_body_with_methods,
};

#[cfg(test)]
mod tests {
    use super::*;
    fn fields() -> Vec<String> {
        ["x", "y", "hp"].map(str::to_owned).to_vec()
    }

    #[test]
    fn all_eighteen_spike_rewrites() {
        let body = r#"
local a = x
x = a
x += dt
local closure = function() return y end
local nested = function() return function(...) return hp end end
local function safeHelper(v) return v + 1 end
local safeResult = safeHelper(x)
for i = 1, 2 do x += i end
for k, value in {x = 1, v = y} do x += value end
repeat
    local temp = 1
    y += temp
until temp > 0 or y > 3
local tableValue = { x = 1, v = x, [x] = y }
obj.x = y
obj:x()
x:Method()
local text = `x={x}, hp={hp}`
local typed: typeof(x) = x
local asserted = y :: number
print(x)
local pass = function(...) return ... end
local varargs = pass(x, y)
"#;
        let (output, _) = resolve_body(body, &fields(), &[], 1).unwrap();
        for expected in [
            "local a = self.x",
            "self.x = a",
            "self.x += dt",
            "function() return self.y end",
            "function(...) return self.hp end",
            "local function safeHelper(v)",
            "safeHelper(self.x)",
            "do self.x += i end",
            "{x = 1, v = self.y}",
            "until temp > 0 or self.y > 3",
            "{ x = 1, v = self.x, [self.x] = self.y }",
            "obj.x = self.y\nobj:x()",
            "self.x:Method()",
            "`x={self.x}, hp={self.hp}`",
            "typed: typeof(x) = self.x",
            "self.y :: number",
            "print(self.x)",
            "pass(self.x, self.y)",
        ] {
            assert!(output.contains(expected), "missing: {expected}\n{output}");
        }
        assert_eq!(output.lines().count(), body.lines().count() + 2);
        full_moon::parse(&output).unwrap();
    }

    #[test]
    fn local_and_parameter_shadow_diagnostics_keep_source_positions() {
        let error = resolve_body("\n    local x = 1\n", &fields(), &[], 4).unwrap_err();
        assert_eq!((error[0].location.line, error[0].location.column), (5, 11));
        let params = vec![ParamSpec {
            name: "x".into(),
            source_location: Some(SourceLocation {
                line: 4,
                column: 11,
            }),
        }];
        let error = resolve_body("\n    return x\n", &fields(), &params, 4).unwrap_err();
        assert_eq!((error[0].location.line, error[0].location.column), (4, 11));
    }

    #[test]
    fn plain_helper_cannot_capture_fields() {
        let error = resolve_body(
            "\nlocal function helper()\nreturn x\nend\n",
            &fields(),
            &[],
            1,
        )
        .unwrap_err();
        assert!(error[0].message.contains("plain local function"));
        assert_eq!(error[0].location.line, 3);
    }

    #[test]
    fn parser_gate_maps_body_line() {
        let errors = resolve_body("\n    local x =\n", &[], &[], 7).unwrap_err();
        assert!(errors[0].location.line >= 8);
    }
    #[test]
    fn instance_method_calls_and_value_diagnostics() {
        let methods = vec!["Move".to_string()];
        let (out, _) =
            resolve_body_with_methods("\nMove(1)\nobj.Move()\n", &[], &methods, &[], 1).unwrap();
        assert!(out.contains("self:Move(1)"));
        assert!(out.contains("obj.Move()"));
        let error =
            resolve_body_with_methods("\nlocal f = Move\n", &[], &methods, &[], 1).unwrap_err();
        assert!(error[0].message.contains("used as a value"));
        let error =
            resolve_body_with_methods("\nlocal Move = 1\n", &[], &methods, &[], 1).unwrap_err();
        assert!(error[0].message.contains("shadowing"));
    }
}

pub mod prepass;
