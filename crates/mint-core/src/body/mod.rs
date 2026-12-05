//! Body parsing and name resolution. The original spike remains in spikes/.
pub(crate) mod reactive;
pub(crate) mod replication;
pub(crate) mod spike;
mod syntax;
mod type_refs;
pub use spike::{
    DirectServiceLiteral, EventReference, FreeMemberAccess, FreeReference, ParamSpec,
    ParameterMethodCall, ResolveContext, ResolveDiagnostic, SourceLocation, TagCall, bound_names,
    direct_service_references, event_references, free_member_and_service_accesses, free_references,
    parameter_method_calls, resolve_body, resolve_body_with_context,
    resolve_body_with_context_edits, resolve_body_with_methods, self_method_calls, tag_calls,
    typeof_value_references,
};
pub use type_refs::{TypeReference, type_references};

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
    #[test]
    fn private_static_and_super_resolution() {
        let fields = vec!["hp".into()];
        let methods = vec!["Move".into()];
        let private = vec!["Calc".into()];
        let statics = vec!["count".into()];
        let static_methods = vec!["Make".into()];
        let ctx = ResolveContext {
            fields: &fields,
            methods: &methods,
            private_methods: &private,
            static_fields: &statics,
            static_methods: &static_methods,
            class_name: "Hero",
            parent_name: "Parent",
            ..Default::default()
        };
        let source =
            "\nMove(dt)\nCalc()\nCalc(dt)\ncount += 1\nMake()\nsuper.Start(dt)\nsuper.Reset()\n";
        let params = [ParamSpec {
            name: "dt".into(),
            source_location: None,
        }];
        let (out, _) = resolve_body_with_context(source, &ctx, &params, 1).unwrap();
        for expected in [
            "self:Move(dt)",
            "Calc(self)",
            "Calc(self, dt)",
            "Hero.count += 1",
            "Hero.Make()",
            "Parent.Start(self, dt)",
            "Parent.Reset(self)",
        ] {
            assert!(out.contains(expected), "{expected}: {out}");
        }
        assert!(full_moon::parse(&out).is_ok());
        let error = resolve_body_with_context("\nsuper:Start()\n", &ctx, &[], 1).unwrap_err();
        assert_eq!(error[0].code, "MINT0314");
    }
    #[test]
    fn static_context_and_unknown_names_are_diagnostics() {
        let fields = vec!["hp".into()];
        let globals = vec!["print".into()];
        let ctx = ResolveContext {
            fields: &fields,
            known_globals: &globals,
            class_name: "Hero",
            static_context: true,
            check_unknown: true,
            ..Default::default()
        };
        let errors = resolve_body_with_context("\nprint(hp, nope)\n", &ctx, &[], 1).unwrap_err();
        assert_eq!(
            errors.iter().map(|e| e.code).collect::<Vec<_>>(),
            ["MINT0313", "MINT0320"]
        );
    }
    #[test]
    fn if_condition_bindings_behave_like_branch_locals() {
        let body = "
if local found = lookup(hp) then
 print(found, x)
end
if const fixed = hp then
 print(fixed)
end
if hp > 0 then
elseif local other = lookup(y) then
 print(other)
end
local v = 1
if local v = v then
 print(v)
end
print(hp)
";
        let (output, _) = resolve_body(body, &fields(), &[], 1).unwrap();
        for expected in [
            "if local found = lookup(self.hp) then",
            "print(found, self.x)",
            "if const fixed = self.hp then",
            "print(fixed)",
            "if self.hp > 0 then",
            "elseif local other = lookup(self.y) then",
            "print(other)",
            "if local v = v then",
            "print(v)",
            "print(self.hp)",
        ] {
            assert!(output.contains(expected), "missing: {expected}\n{output}");
        }
        full_moon::parse(&output).unwrap();
        // A binding may not shadow a class member, same as a plain local.
        let error = resolve_body("\nif local hp = 1 then end\n", &fields(), &[], 1).unwrap_err();
        assert_eq!(error[0].code, "MINT0311");
        assert_eq!((error[0].location.line, error[0].location.column), (2, 10));
        // The binding stops at the end of its branch.
        let globals = vec!["print".into()];
        let fields = vec!["hp".into()];
        let ctx = ResolveContext {
            fields: &fields,
            known_globals: &globals,
            class_name: "Hero",
            check_unknown: true,
            ..Default::default()
        };
        let errors = resolve_body_with_context(
            "\nif local scoped = hp then\n print(scoped)\nend\nprint(scoped)\n",
            &ctx,
            &[],
            1,
        )
        .unwrap_err();
        assert_eq!(
            errors.iter().map(|e| e.code).collect::<Vec<_>>(),
            ["MINT0320"]
        );
    }
    #[test]
    fn if_expression_bindings_stay_in_their_branch() {
        let body = "
local text = if local thing = hp then thing else x
local more = if hp then y elseif local extra = x then extra else hp
";
        let (output, _) = resolve_body(body, &fields(), &[], 1).unwrap();
        for expected in [
            "local text = if local thing = self.hp then thing else self.x",
            "local more = if self.hp then self.y elseif local extra = self.x then extra else self.hp",
        ] {
            assert!(output.contains(expected), "missing: {expected}\n{output}");
        }
        full_moon::parse(&output).unwrap();
        let globals = vec!["print".into()];
        let fields = vec!["hp".into()];
        let ctx = ResolveContext {
            fields: &fields,
            known_globals: &globals,
            class_name: "Hero",
            check_unknown: true,
            ..Default::default()
        };
        let errors = resolve_body_with_context(
            "\nlocal text = if local scoped = hp then scoped else scoped\n",
            &ctx,
            &[],
            1,
        )
        .unwrap_err();
        assert_eq!(
            errors.iter().map(|e| e.code).collect::<Vec<_>>(),
            ["MINT0320"]
        );
    }
    #[test]
    fn for_variables_shadow_members_even_with_empty_bodies() {
        for body in [
            "\nfor hp = 1, 2 do end\n",
            "\nfor key, hp in {} do end\n",
            "\nfor hp = 1, 2 do\n print(1)\nend\n",
        ] {
            let errors = resolve_body(body, &fields(), &[], 1).unwrap_err();
            assert_eq!(errors[0].code, "MINT0311", "{body}: {errors:?}");
        }
    }
    #[test]
    fn typeof_value_refs_respect_lexical_bindings_and_offsets() {
        let source = "local localValue = 1\nlocal x: typeof(Project.new()) = nil :: any\nlocal y: typeof(localValue) = nil :: any\n";
        let refs = typeof_value_references(source, &[]).unwrap();
        assert_eq!(refs.len(), 1, "{refs:?}");
        assert_eq!(refs[0].0, "Project");
        assert!(source[refs[0].1..].starts_with("Project"));
    }
}

pub mod prepass;
