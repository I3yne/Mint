//! Lossless body wrapper and lexical collector adapted from spikes/fullmoon.
//! Keep the spike intact as feasibility evidence. Production extensions live in
//! sibling modules; this file retains the original 18-case resolver behavior.
#![allow(
    dead_code,
    clippy::collapsible_if,
    reason = "incremental port retains the feasibility collector structure"
)]
use crate::invariant::Invariant;
use full_moon::{ast, node::Node, parse, tokenizer::TokenReference, visitors::Visitor};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct SourceLocation {
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Debug)]
struct Binding {
    name: String,
    scope_start: usize,
    scope_end: usize,
    activation: usize,
    token_start: usize,
    location: SourceLocation,
    kind: &'static str,
}

#[derive(Clone, Debug)]
struct NameReference {
    name: String,
    start: usize,
    location: SourceLocation,
}

#[derive(Clone, Debug)]
struct HelperRange {
    start: usize,
    end: usize,
    name: String,
}

#[derive(Clone, Debug)]
struct CallInfo {
    insertion: usize,
    has_arguments: bool,
}
#[derive(Clone, Debug)]
enum SuperCall {
    Dot(CallInfo),
    Colon,
    Invalid,
}
fn call_info(args: &ast::FunctionArgs) -> Option<CallInfo> {
    match args {
        ast::FunctionArgs::Parentheses {
            parentheses,
            arguments,
        } => Some(CallInfo {
            insertion: parentheses.tokens().0.token().end_position().bytes(),
            has_arguments: arguments.iter().next().is_some(),
        }),
        _ => None,
    }
}
fn plain_string_argument(args: &ast::FunctionArgs) -> Option<String> {
    let token = match args {
        ast::FunctionArgs::Parentheses { arguments, .. } if !arguments.is_empty() => {
            match arguments.iter().next() {
                Some(ast::Expression::String(token)) => token,
                _ => return None,
            }
        }
        ast::FunctionArgs::String(token) => token,
        _ => return None,
    };
    if let full_moon::tokenizer::TokenType::StringLiteral { literal, .. } =
        token.token().token_type()
    {
        let value = literal.to_string();
        // Escape interpretation is intentionally deferred rather than guessed.
        if !value.contains('\\') {
            return Some(value);
        }
    }
    None
}
fn service_literal_token(method: &ast::MethodCall) -> Option<(String, &TokenReference)> {
    if method.name().token().to_string() != "GetService" {
        return None;
    }
    let token = match method.args() {
        ast::FunctionArgs::Parentheses { arguments, .. } if arguments.len() == 1 => {
            match arguments.iter().next() {
                Some(ast::Expression::String(token)) => token,
                _ => return None,
            }
        }
        ast::FunctionArgs::String(token) => token,
        _ => return None,
    };
    if let full_moon::tokenizer::TokenType::StringLiteral { literal, .. } =
        token.token().token_type()
    {
        Some((literal.to_string(), token))
    } else {
        None
    }
}
fn service_literal(method: &ast::MethodCall) -> Option<String> {
    service_literal_token(method).map(|(s, _)| s)
}
#[derive(Default)]
struct ResolverCollector {
    block_stack: Vec<(usize, usize)>,
    repeat_extensions: Vec<Option<usize>>,
    bindings: Vec<Binding>,
    references: Vec<NameReference>,
    direct_calls: BTreeMap<usize, Option<CallInfo>>,
    service_calls: Vec<(String, NameReference)>,
    service_literals: Vec<(String, NameReference, SourceLocation, usize)>,
    member_accesses: BTreeMap<usize, (NameReference, String, SourceLocation, bool)>,
    event_references: Vec<(String, NameReference)>,
    self_method_calls: Vec<(String, NameReference)>,
    tag_calls: Vec<(String, String, String, NameReference)>,
    receiver_calls: Vec<(String, Option<String>, NameReference)>,
    super_calls: BTreeMap<usize, SuperCall>,
    helpers: Vec<HelperRange>,
    type_depth: usize,
    capture_typeof: bool,
    typeof_depths: Vec<usize>,
    typeof_ranges: Vec<(usize, usize)>,
}

fn range_of<N: Node>(node: &N) -> Option<(usize, usize)> {
    let (start, end) = node.range()?;
    Some((start.bytes(), end.bytes()))
}

fn location_of(token: &TokenReference) -> SourceLocation {
    let pos = token.token().start_position();
    SourceLocation {
        line: pos.line(),
        column: pos.character(),
    }
}

fn if_condition_kind(binding: &ast::luau::IfConditionBinding, branch: &str) -> &'static str {
    let is_const = binding.local_token().token().to_string() == "const";
    match (branch, is_const) {
        ("elseif", true) => "elseif const",
        ("elseif", false) => "elseif local",
        (_, true) => "if const",
        _ => "if local",
    }
}

impl ResolverCollector {
    fn inspect_event(&mut self, token: &TokenReference, suffixes: &[&ast::Suffix]) {
        let receiver = token.token().to_string();
        let index = if receiver == "RunService" {
            0
        } else if receiver == "game"
            && matches!(suffixes.first(), Some(ast::Suffix::Call(ast::Call::MethodCall(method))) if service_literal(method).as_deref() == Some("RunService"))
        {
            1
        } else {
            return;
        };
        let Some(ast::Suffix::Index(ast::Index::Dot { name, .. })) = suffixes.get(index) else {
            return;
        };
        self.event_references.push((
            name.token().to_string(),
            NameReference {
                name: receiver,
                start: token.token().start_position().bytes(),
                location: location_of(token),
            },
        ));
    }
    fn inspect_member(&mut self, token: &TokenReference, suffixes: &[&ast::Suffix]) {
        let (member_tok, is_colon) = match suffixes.first() {
            Some(ast::Suffix::Index(ast::Index::Dot { name, .. })) => (name, false),
            Some(ast::Suffix::Call(ast::Call::MethodCall(method))) => (method.name(), true),
            _ => return,
        };
        let member_start = member_tok.token().start_position().bytes();
        self.member_accesses.insert(
            member_start,
            (
                NameReference {
                    name: token.token().to_string(),
                    start: token.token().start_position().bytes(),
                    location: location_of(token),
                },
                member_tok.token().to_string(),
                location_of(member_tok),
                is_colon,
            ),
        );
    }
    fn add_binding(
        &mut self,
        token: &TokenReference,
        scope: Option<(usize, usize)>,
        activation: usize,
        kind: &'static str,
    ) {
        if let Some((scope_start, scope_end)) = scope {
            let pos = token.token().start_position();
            self.bindings.push(Binding {
                name: token.token().to_string(),
                scope_start,
                scope_end,
                activation,
                token_start: pos.bytes(),
                location: location_of(token),
                kind,
            });
        }
    }

    fn add_reference(&mut self, token: &TokenReference) {
        if self.type_depth != 0 {
            return;
        }
        let pos = token.token().start_position();
        self.references.push(NameReference {
            name: token.token().to_string(),
            start: pos.bytes(),
            location: location_of(token),
        });
    }

    fn add_helper(&mut self, body: &ast::FunctionBody, name: String) {
        if let Some((start, end)) = range_of(body.block()) {
            self.helpers.push(HelperRange { start, end, name });
        }
    }

    /// An `if local`/`if const` binding covers only its own branch and becomes
    /// active after the `then` token, so the initializer still resolves names
    /// against the enclosing scope. An empty branch has no node range; fall
    /// back to a zero-width scope at the activation point so the binding is
    /// still recorded (it participates in member-shadow diagnostics).
    fn add_if_binding(
        &mut self,
        binding: &ast::luau::IfConditionBinding,
        then_token: &TokenReference,
        branch_range: Option<(usize, usize)>,
        branch: &str,
    ) {
        let activation = then_token.token().end_position().bytes();
        let (start, end) = branch_range.unwrap_or((activation, activation));
        self.add_binding(
            binding.name(),
            Some((start.min(activation), end)),
            activation,
            if_condition_kind(binding, branch),
        );
    }
}

impl Visitor for ResolverCollector {
    fn visit_block(&mut self, block: &ast::Block) {
        let (start, mut end) = range_of(block).unwrap_or((0, usize::MAX));
        if let Some(Some(repeat_end)) = self.repeat_extensions.last_mut() {
            end = *repeat_end;
            *self
                .repeat_extensions
                .last_mut()
                .invariant("the repeat-extension stack was just observed to be non-empty") = None;
        }
        self.block_stack.push((start, end));
    }

    fn visit_block_end(&mut self, _block: &ast::Block) {
        self.block_stack.pop();
    }

    fn visit_repeat(&mut self, repeat: &ast::Repeat) {
        self.repeat_extensions
            .push(repeat.end_position().map(|p| p.bytes()));
    }

    fn visit_repeat_end(&mut self, _repeat: &ast::Repeat) {
        self.repeat_extensions.pop();
    }

    fn visit_function_body(&mut self, body: &ast::FunctionBody) {
        let activation = body
            .parameters_parentheses()
            .tokens()
            .1
            .token()
            .end_position()
            .bytes();
        let end = body.end_token().token().end_position().bytes();
        let block_start = range_of(body.block()).map_or(activation, |(start, _)| start);
        let scope = Some((activation.min(block_start), end));
        for parameter in body.parameters().iter() {
            if let ast::Parameter::Name(token) = parameter {
                self.add_binding(token, scope, activation, "parameter");
            }
        }
    }

    fn visit_local_assignment(&mut self, assignment: &ast::LocalAssignment) {
        let scope = self.block_stack.last().copied();
        let activation = assignment
            .end_position()
            .map(|p| p.bytes())
            .unwrap_or_else(|| assignment.start_position().map(|p| p.bytes()).unwrap_or(0));
        for name in assignment.names().iter() {
            self.add_binding(name, scope, activation, "local");
        }
    }

    fn visit_const_assignment(&mut self, assignment: &ast::luau::ConstAssignment) {
        let scope = self.block_stack.last().copied();
        let activation = assignment
            .end_position()
            .map(|p| p.bytes())
            .unwrap_or_else(|| assignment.start_position().map(|p| p.bytes()).unwrap_or(0));
        for name in assignment.names().iter() {
            self.add_binding(name, scope, activation, "const local");
        }
    }

    fn visit_local_function(&mut self, function: &ast::LocalFunction) {
        let scope = self.block_stack.last().copied();
        let activation = function.name().token().end_position().bytes();
        self.add_binding(function.name(), scope, activation, "local function");
        if function.name().token().to_string() != "__mint_body" {
            self.add_helper(function.body(), function.name().token().to_string());
        }
    }

    fn visit_const_function(&mut self, function: &ast::luau::ConstFunction) {
        let scope = self.block_stack.last().copied();
        let activation = function.name().token().end_position().bytes();
        self.add_binding(function.name(), scope, activation, "const function");
        self.add_helper(function.body(), function.name().token().to_string());
    }

    fn visit_function_declaration(&mut self, function: &ast::FunctionDeclaration) {
        self.add_helper(function.body(), function.name().to_string());
    }

    fn visit_numeric_for(&mut self, loop_node: &ast::NumericFor) {
        let activation = loop_node.do_token().token().end_position().bytes();
        // An empty body has no node range; use a zero-width scope at the
        // activation point so the binding is still recorded (shadow checks).
        let (start, end) = range_of(loop_node.block()).unwrap_or((activation, activation));
        self.add_binding(
            loop_node.index_variable(),
            Some((start.min(activation), end)),
            activation,
            "numeric for variable",
        );
    }

    fn visit_generic_for(&mut self, loop_node: &ast::GenericFor) {
        let activation = loop_node.do_token().token().end_position().bytes();
        let (start, end) = range_of(loop_node.block()).unwrap_or((activation, activation));
        for name in loop_node.names().iter() {
            self.add_binding(
                name,
                Some((start.min(activation), end)),
                activation,
                "generic for variable",
            );
        }
    }

    fn visit_if(&mut self, node: &ast::If) {
        if let Some(binding) = node.binding() {
            self.add_if_binding(binding, node.then_token(), range_of(node.block()), "if");
        }
    }

    fn visit_else_if(&mut self, node: &ast::ElseIf) {
        if let Some(binding) = node.binding() {
            self.add_if_binding(binding, node.then_token(), range_of(node.block()), "elseif");
        }
    }

    fn visit_if_expression(&mut self, node: &ast::luau::IfExpression) {
        if let Some(binding) = node.binding() {
            self.add_if_binding(
                binding,
                node.then_token(),
                range_of(node.if_expression()),
                "if",
            );
        }
    }

    fn visit_else_if_expression(&mut self, node: &ast::luau::ElseIfExpression) {
        if let Some(binding) = node.binding() {
            self.add_if_binding(
                binding,
                node.then_token(),
                range_of(node.expression()),
                "elseif",
            );
        }
    }

    fn visit_type_info(&mut self, info: &ast::luau::TypeInfo) {
        if self.capture_typeof
            && let ast::luau::TypeInfo::Typeof { inner, .. } = info
        {
            self.typeof_depths.push(self.type_depth);
            self.type_depth = 0;
            if let Some(range) = range_of(inner.as_ref()) {
                self.typeof_ranges.push(range);
            }
        } else {
            self.type_depth += 1;
        }
    }

    fn visit_type_info_end(&mut self, info: &ast::luau::TypeInfo) {
        if self.capture_typeof && matches!(info, ast::luau::TypeInfo::Typeof { .. }) {
            self.type_depth = self.typeof_depths.pop().unwrap_or(0);
        } else {
            self.type_depth = self.type_depth.saturating_sub(1);
        }
    }

    fn visit_function_call(&mut self, call: &ast::FunctionCall) {
        if self.type_depth == 0
            && let ast::Prefix::Name(token) = call.prefix()
        {
            self.add_reference(token);
            let start = token.token().start_position().bytes();
            let suffixes: Vec<_> = call.suffixes().collect();
            self.inspect_event(token, &suffixes);
            self.inspect_member(token, &suffixes);
            if token.token().to_string() == "self"
                && let Some(ast::Suffix::Call(ast::Call::MethodCall(method))) = suffixes.first()
            {
                self.self_method_calls.push((
                    method.name().token().to_string(),
                    NameReference {
                        name: "self".into(),
                        start,
                        location: location_of(token),
                    },
                ));
            }
            let receiver = token.token().to_string();
            if receiver != "self"
                && let Some(ast::Suffix::Call(ast::Call::MethodCall(method))) = suffixes.first()
                && matches!(
                    method.name().token().to_string().as_str(),
                    "HasTag" | "AddTag" | "RemoveTag"
                )
            {
                self.receiver_calls.push((
                    method.name().token().to_string(),
                    plain_string_argument(method.args()),
                    NameReference {
                        name: receiver.clone(),
                        start,
                        location: location_of(token),
                    },
                ));
            }
            let tag_call = match suffixes.as_slice() {
                [ast::Suffix::Call(ast::Call::MethodCall(method)), ..] if receiver == "self" => {
                    plain_string_argument(method.args())
                        .map(|tag| (method.name().token().to_string(), tag))
                }
                [ast::Suffix::Call(ast::Call::AnonymousCall(args)), ..] => {
                    plain_string_argument(args).map(|tag| (receiver.clone(), tag))
                }
                [
                    ast::Suffix::Index(ast::Index::Dot { name, .. }),
                    ast::Suffix::Call(ast::Call::AnonymousCall(args)),
                    ..,
                ] if receiver == "Mint" => {
                    plain_string_argument(args).map(|tag| (name.token().to_string(), tag))
                }
                _ => None,
            };
            if let Some((name, tag)) = tag_call
                && matches!(
                    name.as_str(),
                    "HasTag" | "AddTag" | "RemoveTag" | "getTagged"
                )
            {
                self.tag_calls.push((
                    name,
                    receiver.clone(),
                    tag,
                    NameReference {
                        name: receiver,
                        start,
                        location: location_of(token),
                    },
                ));
            }
            if token.token().to_string() == "game"
                && let Some(ast::Suffix::Call(ast::Call::MethodCall(method))) = suffixes.first()
                && let Some((service, lit_tok)) = service_literal_token(method)
            {
                let game_ref = NameReference {
                    name: "game".into(),
                    start,
                    location: location_of(token),
                };
                self.service_calls.push((service.clone(), game_ref.clone()));
                self.service_literals.push((
                    service,
                    game_ref,
                    location_of(lit_tok),
                    lit_tok.token().to_string().len(),
                ));
            }
            if let Some(ast::Suffix::Call(ast::Call::AnonymousCall(args))) = suffixes.first() {
                self.direct_calls.insert(start, call_info(args));
            }
            if token.token().to_string() == "super" {
                let info = match suffixes.as_slice() {
                    [ast::Suffix::Call(ast::Call::MethodCall(_)), ..] => SuperCall::Colon,
                    [
                        ast::Suffix::Index(ast::Index::Dot { .. }),
                        ast::Suffix::Call(ast::Call::AnonymousCall(args)),
                        ..,
                    ] => call_info(args)
                        .map(SuperCall::Dot)
                        .unwrap_or(SuperCall::Invalid),
                    _ => SuperCall::Invalid,
                };
                self.super_calls.insert(start, info);
            }
        }
    }

    fn visit_var(&mut self, variable: &ast::Var) {
        if self.type_depth != 0 {
            return;
        }
        match variable {
            ast::Var::Name(token) => self.add_reference(token),
            ast::Var::Expression(expression) => {
                if let ast::Prefix::Name(token) = expression.prefix() {
                    self.add_reference(token);
                    let suffixes = expression.suffixes().collect::<Vec<_>>();
                    self.inspect_event(token, &suffixes);
                    self.inspect_member(token, &suffixes);
                    if let Some(ast::Suffix::Call(ast::Call::AnonymousCall(args))) =
                        suffixes.first()
                    {
                        self.direct_calls
                            .insert(token.token().start_position().bytes(), call_info(args));
                    }
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone, Debug)]
pub struct ParamSpec {
    pub name: String,
    pub source_location: Option<SourceLocation>,
}

#[derive(Clone, Debug)]
pub struct ResolveDiagnostic {
    pub code: &'static str,
    pub location: SourceLocation,
    pub message: String,
}

pub fn resolve_body(
    body: &str,
    fields: &[String],
    params: &[ParamSpec],
    method_line: usize,
) -> Result<(String, usize), Vec<ResolveDiagnostic>> {
    resolve_body_with_methods(body, fields, &[], params, method_line)
}

/// Resolve fields and public instance methods while retaining original trivia.
pub fn resolve_body_with_methods(
    body: &str,
    fields: &[String],
    methods: &[String],
    params: &[ParamSpec],
    method_line: usize,
) -> Result<(String, usize), Vec<ResolveDiagnostic>> {
    let context = ResolveContext {
        fields,
        methods,
        ..Default::default()
    };
    resolve_body_with_context(body, &context, params, method_line)
}

/// Name categories visible in a method body. All names are compared after
/// lexical-local resolution; aliases and runtime imports are supplied by callers.
#[derive(Default)]
pub struct ResolveContext<'a> {
    pub fields: &'a [String],
    pub methods: &'a [String],
    pub private_methods: &'a [String],
    pub static_fields: &'a [String],
    pub static_methods: &'a [String],
    /// Names that may be referenced as locals but cannot be shadowed by body bindings.
    pub reserved_bindings: &'a [String],
    pub file_locals: &'a [String],
    pub known_globals: &'a [String],
    pub class_name: &'a str,
    pub parent_name: &'a str,
    pub static_context: bool,
    pub check_unknown: bool,
}

pub fn resolve_body_with_context(
    body: &str,
    context: &ResolveContext<'_>,
    params: &[ParamSpec],
    method_line: usize,
) -> Result<(String, usize), Vec<ResolveDiagnostic>> {
    resolve_body_with_context_edits(body, context, params, method_line)
        .map(|(output, edits)| (output, edits.len()))
}

/// The syntax error to report for a body that does not parse.
///
/// full-moon keeps going after the first error and reports what its recovery
/// trips over next ("expected `end` to close function body block", "unexpected
/// token"). Those follow from the first error rather than from the source, so
/// only the first one, the root cause, is reported (Round 5 M3).
fn syntax_errors(errors: &[full_moon::Error]) -> Vec<ResolveDiagnostic> {
    errors
        .iter()
        .take(1)
        .map(|error| {
            let (start, _) = error.range();
            ResolveDiagnostic {
                code: "MINT0301",
                location: SourceLocation {
                    line: start.line(),
                    column: start.character(),
                },
                message: error.error_message().to_string(),
            }
        })
        .collect()
}

/// Return edits relative to the supplied body, retaining the wrapped output.
pub fn resolve_body_with_context_edits(
    body: &str,
    context: &ResolveContext<'_>,
    params: &[ParamSpec],
    method_line: usize,
) -> Result<(String, Vec<crate::body::prepass::Edit>), Vec<ResolveDiagnostic>> {
    let line = method_line.max(1);
    let param_names = params
        .iter()
        .map(|p| p.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let header = format!(
        "{}local function __mint_body({param_names})",
        "\n".repeat(line - 1)
    );
    let body_offset = header.len() + 1;
    let wrapped = format!("{header} {body}\nend\n");
    let parsed = match parse(&wrapped) {
        Ok(ast) => ast,
        Err(errors) => {
            return Err(syntax_errors(&errors));
        }
    };

    let mut collector = ResolverCollector::default();
    collector.visit_ast(&parsed);
    // Map wrapper parameters back to the source signature locations supplied by the caller.
    let mut param_index = 0usize;
    for binding in collector.bindings.iter_mut() {
        if binding.kind == "parameter" && binding.token_start < body_offset {
            if let Some(spec) = params.get(param_index) {
                if binding.name == spec.name {
                    if let Some(location) = &spec.source_location {
                        binding.location = location.clone();
                    }
                    param_index += 1;
                }
            }
        }
    }

    let field_set: BTreeSet<_> = context.fields.iter().map(String::as_str).collect();
    let method_set: BTreeSet<_> = context.methods.iter().map(String::as_str).collect();
    let private_set: BTreeSet<_> = context.private_methods.iter().map(String::as_str).collect();
    let static_field_set: BTreeSet<_> = context.static_fields.iter().map(String::as_str).collect();
    let static_method_set: BTreeSet<_> =
        context.static_methods.iter().map(String::as_str).collect();
    let mut diagnostics = Vec::new();
    for binding in &collector.bindings {
        let name = binding.name.as_str();
        if field_set.contains(name)
            || method_set.contains(name)
            || private_set.contains(name)
            || static_field_set.contains(name)
            || static_method_set.contains(name)
            || context
                .reserved_bindings
                .iter()
                .any(|reserved| reserved == name)
        {
            diagnostics.push(ResolveDiagnostic { code: "MINT0311", location: binding.location.clone(),
                message: format!("Mint forbids {} '{}' from shadowing class member '{}'; rename the binding or use the member directly",binding.kind,name,name) });
        }
    }
    let mut unique_refs = BTreeMap::new();
    for reference in collector.references {
        unique_refs.entry(reference.start).or_insert(reference);
    }
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for reference in unique_refs.values() {
        let name = reference.name.as_str();
        let local_binding = collector.bindings.iter().any(|binding| {
            binding.name == name
                && binding.scope_start <= reference.start
                && reference.start <= binding.scope_end
                && binding.activation <= reference.start
        });
        if local_binding {
            continue;
        }
        let is_field = field_set.contains(name);
        let is_method = method_set.contains(name);
        let is_private = private_set.contains(name);
        let is_static_field = static_field_set.contains(name);
        let is_static_method = static_method_set.contains(name);
        let member = is_field || is_method || is_private || is_static_field || is_static_method;
        if member
            && let Some(helper) = collector
                .helpers
                .iter()
                .find(|helper| helper.start <= reference.start && reference.start <= helper.end)
        {
            diagnostics.push(ResolveDiagnostic {code:"MINT0310",location:reference.location.clone(),message:format!("plain local function '{}' references Mint member '{}'; move this code into a private func or pass values explicitly",helper.name,name)});
            continue;
        }
        if context.static_context
            && (is_field || is_method || is_private || name == "self" || name == "super")
        {
            diagnostics.push(ResolveDiagnostic {
                code: "MINT0313",
                location: reference.location.clone(),
                message: format!("instance member '{name}' cannot be used in a static function"),
            });
            continue;
        }
        if name == "super" {
            match collector.super_calls.get(&reference.start) {
                Some(SuperCall::Dot(info)) => {
                    edits.push((
                        reference.start,
                        reference.start + name.len(),
                        if context.parent_name.is_empty() {
                            "Object".into()
                        } else {
                            context.parent_name.into()
                        },
                    ));
                    edits.push((
                        info.insertion,
                        info.insertion,
                        if info.has_arguments {
                            "self, ".into()
                        } else {
                            "self".into()
                        },
                    ));
                }
                Some(SuperCall::Colon) => diagnostics.push(ResolveDiagnostic {
                    code: "MINT0314",
                    location: reference.location.clone(),
                    message: "super:Method() is not supported; use super.Method()".into(),
                }),
                _ => diagnostics.push(ResolveDiagnostic {
                    code: "MINT0314",
                    location: reference.location.clone(),
                    message: "super must be used as super.Method(...)".into(),
                }),
            }
        } else if is_field {
            edits.push((reference.start, reference.start, "self.".into()));
        } else if is_method || is_private || is_static_method {
            match collector.direct_calls.get(&reference.start) {
                None => diagnostics.push(ResolveDiagnostic {
                    code: "MINT0312",
                    location: reference.location.clone(),
                    message: format!(
                        "method '{name}' used as a value; wrap it in an explicit closure"
                    ),
                }),
                Some(call) if is_private => {
                    if let Some(info) = call {
                        edits.push((
                            info.insertion,
                            info.insertion,
                            if info.has_arguments {
                                "self, ".into()
                            } else {
                                "self".into()
                            },
                        ));
                    } else {
                        diagnostics.push(ResolveDiagnostic {
                            code: "MINT0312",
                            location: reference.location.clone(),
                            message: format!(
                                "private method '{name}' requires parenthesized arguments"
                            ),
                        });
                    }
                }
                Some(_) if is_method => {
                    edits.push((reference.start, reference.start, "self:".into()))
                }
                Some(_) => edits.push((
                    reference.start,
                    reference.start,
                    format!("{}.", context.class_name),
                )),
            }
        } else if is_static_field {
            edits.push((
                reference.start,
                reference.start,
                format!("{}.", context.class_name),
            ));
        } else if context.check_unknown
            && name != "self"
            && name != context.class_name
            && name != context.parent_name
            && !context.file_locals.iter().any(|s| s == name)
            && !context.known_globals.iter().any(|s| s == name)
        {
            let suggestion = crate::diagnostics::did_you_mean(
                name,
                context
                    .fields
                    .iter()
                    .chain(context.methods)
                    .chain(context.private_methods)
                    .chain(context.static_fields)
                    .chain(context.static_methods)
                    .chain(context.file_locals)
                    .map(String::as_str),
            );
            let hint = suggestion
                .map(|s| format!("; did you mean '{s}'?"))
                .unwrap_or_default();
            diagnostics.push(ResolveDiagnostic {
                code: "MINT0320",
                location: reference.location.clone(),
                message: format!("unknown name '{name}'{hint}"),
            });
        }
    }
    if !diagnostics.is_empty() {
        diagnostics.sort_by_key(|d| (d.location.line, d.location.column));
        return Err(diagnostics);
    }
    let mut output = wrapped;
    edits.sort_by_key(|e| e.0);
    for (start, end, text) in edits.iter().rev() {
        output.replace_range(*start..*end, text);
    }
    let edits = edits
        .into_iter()
        .map(|(start, end, replacement)| crate::body::prepass::Edit {
            start: start - body_offset,
            end: end - body_offset,
            replacement,
        })
        .collect();
    Ok((output, edits))
}

/// References not bound by any lexical local or parameter in a Luau body.
/// Used by the project index before it classifies names as members, globals,
/// services or imported classes. Type annotations are intentionally excluded.
#[derive(Clone, Debug)]
pub struct FreeReference {
    pub name: String,
    pub location: SourceLocation,
}
fn collect_references(
    body: &str,
    params: &[ParamSpec],
    method_line: usize,
    capture_typeof: bool,
) -> Result<ResolverCollector, Vec<ResolveDiagnostic>> {
    let param_names = params
        .iter()
        .map(|p| p.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let wrapped = format!(
        "{}local function __mint_body({param_names}) {body}\nend\n",
        "\n".repeat(method_line.max(1) - 1)
    );
    let parsed = parse(&wrapped).map_err(|errors| syntax_errors(&errors))?;
    let mut collector = ResolverCollector {
        capture_typeof,
        ..ResolverCollector::default()
    };
    collector.visit_ast(&parsed);
    Ok(collector)
}
fn is_free(bindings: &[Binding], reference: &NameReference) -> bool {
    !bindings.iter().any(|binding| {
        binding.name == reference.name
            && binding.scope_start <= reference.start
            && reference.start <= binding.scope_end
            && binding.activation <= reference.start
    })
}
/// Unbound value references inside typeof expressions, with byte offsets in the chunk.
pub fn typeof_value_references(
    body: &str,
    params: &[ParamSpec],
) -> Result<Vec<(String, usize)>, Vec<ResolveDiagnostic>> {
    let collector = collect_references(body, params, 1, true)?;
    let param_names = params
        .iter()
        .map(|p| p.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let prefix = format!("local function __mint_body({param_names}) ").len();
    let mut refs = BTreeMap::new();
    for reference in collector.references {
        if collector
            .typeof_ranges
            .iter()
            .any(|(start, end)| *start <= reference.start && reference.start < *end)
            && is_free(&collector.bindings, &reference)
            && let Some(offset) = reference.start.checked_sub(prefix)
            && offset < body.len()
        {
            refs.entry(offset).or_insert(reference.name);
        }
    }
    Ok(refs
        .into_iter()
        .map(|(offset, name)| (name, offset))
        .collect())
}
#[derive(Clone, Debug)]
pub struct EventReference {
    pub name: String,
    pub receiver: String,
    pub location: SourceLocation,
}
pub fn event_references(
    body: &str,
    params: &[ParamSpec],
    method_line: usize,
) -> Result<Vec<EventReference>, Vec<ResolveDiagnostic>> {
    let collector = collect_references(body, params, method_line, false)?;
    Ok(collector
        .event_references
        .into_iter()
        .filter(|(_, reference)| is_free(&collector.bindings, reference))
        .map(|(name, reference)| EventReference {
            name,
            receiver: reference.name,
            location: reference.location,
        })
        .collect())
}
#[derive(Clone, Debug)]
pub struct TagCall {
    pub name: String,
    pub receiver: String,
    pub tag: String,
    pub location: SourceLocation,
}

/// Literal tag calls with unshadowed receivers; escaped literals are not guessed.
pub fn tag_calls(
    body: &str,
    params: &[ParamSpec],
    method_line: usize,
) -> Result<Vec<TagCall>, Vec<ResolveDiagnostic>> {
    let collector = collect_references(body, params, method_line, false)?;
    Ok(collector
        .tag_calls
        .into_iter()
        .filter(|(_, _, _, reference)| is_free(&collector.bindings, reference))
        .map(|(name, receiver, tag, reference)| TagCall {
            name,
            receiver,
            tag,
            location: reference.location,
        })
        .collect())
}

#[derive(Clone, Debug)]
pub struct ParameterMethodCall {
    pub name: String,
    pub receiver: String,
    pub tag: Option<String>,
    pub location: SourceLocation,
}

/// Calls on a method parameter, excluding nested scopes that shadow it.
pub fn parameter_method_calls(
    body: &str,
    params: &[ParamSpec],
    method_line: usize,
) -> Result<Vec<ParameterMethodCall>, Vec<ResolveDiagnostic>> {
    let collector = collect_references(body, params, method_line, false)?;
    Ok(collector
        .receiver_calls
        .into_iter()
        .filter_map(|(name, tag, reference)| {
            if !params.iter().any(|param| param.name == reference.name) {
                return None;
            }
            let active: Vec<_> = collector
                .bindings
                .iter()
                .filter(|binding| {
                    binding.name == reference.name
                        && binding.scope_start <= reference.start
                        && reference.start <= binding.scope_end
                        && binding.activation <= reference.start
                })
                .collect();
            if active.len() != 1 || active[0].kind != "parameter" {
                return None;
            }
            Some(ParameterMethodCall {
                name,
                receiver: reference.name,
                tag,
                location: reference.location,
            })
        })
        .collect())
}

/// Names bound anywhere inside a wrapped body; useful for conservative transformations.
pub fn bound_names(
    body: &str,
    params: &[ParamSpec],
    method_line: usize,
) -> Result<Vec<String>, Vec<ResolveDiagnostic>> {
    let collector = collect_references(body, params, method_line, false)?;
    Ok(collector
        .bindings
        .into_iter()
        .map(|binding| binding.name)
        .collect())
}

/// Calls to `self:method(...)` and unshadowed bare methods, retaining lexical scope.
pub fn self_method_calls(
    body: &str,
    params: &[ParamSpec],
    method_line: usize,
) -> Result<Vec<EventReference>, Vec<ResolveDiagnostic>> {
    let collector = collect_references(body, params, method_line, false)?;
    let mut calls: Vec<_> = collector
        .self_method_calls
        .iter()
        .filter(|(_, reference)| is_free(&collector.bindings, reference))
        .map(|(name, reference)| EventReference {
            name: name.clone(),
            receiver: "self".into(),
            location: reference.location.clone(),
        })
        .collect();
    calls.extend(
        collector
            .references
            .iter()
            .filter(|reference| {
                collector.direct_calls.contains_key(&reference.start)
                    && is_free(&collector.bindings, reference)
            })
            .map(|reference| EventReference {
                name: reference.name.clone(),
                receiver: String::new(),
                location: reference.location.clone(),
            }),
    );
    Ok(calls)
}
#[derive(Clone, Debug)]
pub struct FreeMemberAccess {
    pub receiver: String,
    pub member: String,
    pub member_location: SourceLocation,
    pub is_colon: bool,
}

#[derive(Clone, Debug)]
pub struct DirectServiceLiteral {
    pub name: String,
    pub literal_location: SourceLocation,
    pub literal_len: usize,
}

pub fn free_member_and_service_accesses(
    body: &str,
    params: &[ParamSpec],
    method_line: usize,
) -> Result<(Vec<FreeMemberAccess>, Vec<DirectServiceLiteral>), Vec<ResolveDiagnostic>> {
    let collector = collect_references(body, params, method_line, false)?;
    let accesses = collector
        .member_accesses
        .into_values()
        .filter(|(receiver, _, _, _)| is_free(&collector.bindings, receiver))
        .map(
            |(receiver, member, member_location, is_colon)| FreeMemberAccess {
                receiver: receiver.name,
                member,
                member_location,
                is_colon,
            },
        )
        .collect();
    let services = collector
        .service_literals
        .into_iter()
        .filter(|(_, game_ref, _, _)| is_free(&collector.bindings, game_ref))
        .map(
            |(name, _, literal_location, literal_len)| DirectServiceLiteral {
                name,
                literal_location,
                literal_len,
            },
        )
        .collect();
    Ok((accesses, services))
}

pub fn direct_service_references(
    body: &str,
    params: &[ParamSpec],
    method_line: usize,
) -> Result<Vec<FreeReference>, Vec<ResolveDiagnostic>> {
    let collector = collect_references(body, params, method_line, false)?;
    Ok(collector
        .service_calls
        .into_iter()
        .filter(|(_, reference)| is_free(&collector.bindings, reference))
        .map(|(name, reference)| FreeReference {
            name,
            location: reference.location,
        })
        .collect())
}
pub fn free_references(
    body: &str,
    params: &[ParamSpec],
    method_line: usize,
) -> Result<Vec<FreeReference>, Vec<ResolveDiagnostic>> {
    let collector = collect_references(body, params, method_line, false)?;
    let mut unique = BTreeMap::new();
    for reference in collector.references {
        if is_free(&collector.bindings, &reference) {
            unique.entry(reference.start).or_insert(FreeReference {
                name: reference.name,
                location: reference.location,
            });
        }
    }
    Ok(unique.into_values().collect())
}

/// Locate safe statement-branch narrowing insertions in a preprocessed body.
/// All assignments in nested closures/blocks count conservatively: introducing a
/// shadow when a closure writes the outer binding would change program behavior.
pub(crate) fn narrowing_edits(
    lowered: &crate::body::prepass::Prepass,
    params: &[ParamSpec],
    types: &[&str],
) -> (Vec<crate::body::prepass::Edit>, Vec<usize>) {
    use full_moon::ast::{Assignment, Block, CompoundAssignment, Expression, If, Var};
    #[derive(Default)]
    struct Scan {
        branches: Vec<(usize, usize, usize, usize)>,
        writes: Vec<(String, usize)>,
    }
    fn branch(
        out: &mut Vec<(usize, usize, usize, usize)>,
        condition: &Expression,
        then_token: &TokenReference,
        block: &Block,
    ) {
        if let (Some((start, end)), Some((_, block_end))) = (range_of(condition), range_of(block)) {
            out.push((
                start,
                end,
                then_token.token().end_position().bytes(),
                block_end,
            ));
        }
    }
    impl Visitor for Scan {
        fn visit_if(&mut self, node: &If) {
            branch(
                &mut self.branches,
                node.condition(),
                node.then_token(),
                node.block(),
            );
            for other in node.else_if().into_iter().flatten() {
                branch(
                    &mut self.branches,
                    other.condition(),
                    other.then_token(),
                    other.block(),
                );
            }
        }
        fn visit_assignment(&mut self, node: &Assignment) {
            for var in node.variables() {
                if let Var::Name(name) = var {
                    self.writes.push((
                        name.token().to_string(),
                        name.token().start_position().bytes(),
                    ));
                }
            }
        }
        fn visit_function_declaration(&mut self, node: &ast::FunctionDeclaration) {
            let name = node.name();
            if name.names().len() == 1 && name.method_name().is_none() {
                if let Some(token) = name.names().iter().next() {
                    self.writes.push((
                        token.token().to_string(),
                        token.token().start_position().bytes(),
                    ));
                }
            }
        }
        fn visit_compound_assignment(&mut self, node: &CompoundAssignment) {
            if let Var::Name(name) = node.lhs() {
                self.writes.push((
                    name.token().to_string(),
                    name.token().start_position().bytes(),
                ));
            }
        }
    }
    let header = format!(
        "local function __mint_body({}) ",
        params
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let wrapped = format!("{header}{}\nend\n", lowered.text);
    let Ok(ast) = parse(&wrapped) else {
        return (vec![], vec![]);
    };
    let mut collector = ResolverCollector::default();
    collector.visit_ast(&ast);
    let mut scan = Scan::default();
    scan.visit_ast(&ast);
    let mut edits = Vec::new();
    let mut warnings = Vec::new();
    for (start, end, insert, block_end) in scan.branches {
        let Some(relative) = start.checked_sub(header.len()) else {
            continue;
        };
        let original_start = lowered.original_offset(relative);
        let Some(is_edit) = lowered
            .stages
            .first()
            .and_then(|stage| stage.iter().find(|e| e.start == original_start))
        else {
            continue;
        };
        let Some((class, operand)) = is_edit.replacement.split_once(".is(") else {
            continue;
        };
        let Some(name) = operand.strip_suffix(')') else {
            continue;
        };
        if !crate::config::valid_identifier(name)
            || !types.contains(&class)
            || wrapped[start..end] != is_edit.replacement
        {
            continue;
        }
        let local = collector.bindings.iter().any(|b| {
            b.name == name
                && b.scope_start <= start
                && start <= b.scope_end
                && b.activation <= start
        });
        let type_shadowed = collector.bindings.iter().any(|b| {
            b.name == class
                && b.scope_start <= start
                && start <= b.scope_end
                && b.activation <= start
        });
        if !local || type_shadowed {
            continue;
        }
        if scan
            .writes
            .iter()
            .any(|(n, pos)| n == name && insert <= *pos && *pos <= block_end)
        {
            warnings.push(original_start);
        } else if let Some(pos) = insert.checked_sub(header.len()) {
            edits.push(crate::body::prepass::Edit {
                start: pos,
                end: pos,
                replacement: format!(" local {name} = {name} :: {class};"),
            });
        }
    }
    edits.sort_by_key(|e| e.start);
    (edits, warnings)
}

/// Syntactically visible external field assignments, retaining receiver binding
/// types. Unknown receiver types are not errors: callers may issue a warning.
pub(crate) fn external_field_writes(
    body: &str,
    params: &[crate::schema::Parameter],
) -> Vec<(usize, String, String, Option<String>)> {
    use full_moon::ast::{Assignment, CompoundAssignment, Index, Prefix, Suffix, Var};
    #[derive(Default)]
    struct Scan {
        writes: Vec<(usize, String, String)>,
        types: BTreeMap<usize, String>,
    }
    impl Scan {
        fn inspect(&mut self, var: &Var) {
            let Var::Expression(expr) = var else { return };
            let Prefix::Name(root) = expr.prefix() else {
                return;
            };
            let receiver = root.token().to_string();
            if receiver == "self" {
                return;
            }
            let Some(Suffix::Index(index)) = expr.suffixes().next() else {
                return;
            };
            let field = match index {
                Index::Dot { name, .. } => name.token().to_string(),
                Index::Brackets { expression, .. } => match expression.as_ref() {
                    ast::Expression::String(token) => match token.token().token_type() {
                        full_moon::tokenizer::TokenType::StringLiteral { literal, .. }
                            if !literal.contains('\\') =>
                        {
                            literal.to_string()
                        }
                        _ => return,
                    },
                    _ => return,
                },
                _ => return,
            };
            self.writes
                .push((root.token().start_position().bytes(), receiver, field));
        }
    }
    impl Visitor for Scan {
        fn visit_assignment(&mut self, node: &Assignment) {
            for var in node.variables() {
                self.inspect(var);
            }
        }
        fn visit_compound_assignment(&mut self, node: &CompoundAssignment) {
            self.inspect(node.lhs());
        }
        fn visit_local_assignment(&mut self, node: &ast::LocalAssignment) {
            for (name, spec) in node.names().iter().zip(node.type_specifiers()) {
                if let Some(spec) = spec {
                    self.types.insert(
                        name.token().start_position().bytes(),
                        spec.type_info().to_string().trim().to_owned(),
                    );
                }
            }
        }
    }
    let header = format!(
        "local function __mint_body({}) ",
        params
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let wrapped = format!("{header}{body}\nend\n");
    let Ok(ast) = parse(&wrapped) else {
        return vec![];
    };
    let mut collector = ResolverCollector::default();
    collector.visit_ast(&ast);
    let mut scan = Scan::default();
    scan.visit_ast(&ast);
    let mut out = Vec::new();
    for (pos, receiver, field) in scan.writes {
        let binding = collector
            .bindings
            .iter()
            .filter(|b| {
                b.name == receiver
                    && b.scope_start <= pos
                    && pos <= b.scope_end
                    && b.activation <= pos
            })
            .max_by_key(|b| (b.scope_start, b.activation));
        let ty = binding.and_then(|b| {
            if b.kind == "parameter" && b.token_start < header.len() {
                params
                    .iter()
                    .find(|p| p.name == receiver)
                    .and_then(|p| p.type_name.clone())
            } else {
                scan.types.get(&b.token_start).cloned()
            }
        });
        if let Some(offset) = pos.checked_sub(header.len()) {
            out.push((offset, receiver, field, ty));
        }
    }
    out.sort_by_key(|entry| entry.0);
    out
}

/// One read of `<Receiver>.<field>` through a name no local declaration
/// binds, with whether the read sits where the body itself has established
/// that `<Receiver>` is ready.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FacadeRead {
    /// Byte offset of the receiver in `body`.
    pub offset: usize,
    pub receiver: String,
    pub field: String,
    /// The read is lexically inside one of the forms listed at
    /// [`facade_field_reads`].
    pub guarded: bool,
}

/// Reads of `<Receiver>.<field>` in a preprocessed body, for the receivers in
/// `receivers`. Assignment targets are not reads.
///
/// A read is `guarded` when it is lexically inside one of these, for the same
/// receiver:
///
/// * a function passed to `<Receiver>.onReady(...)`;
/// * the `then` block of `if <Receiver>.isReady() then` (also joined with
///   `and`);
/// * the `else` block of `if not <Receiver>.isReady() then`, and the rest of
///   the enclosing block when that `then` block ends in `return`, `break` or
///   `continue`;
/// * the rest of the enclosing block after `while not <Receiver>.isReady() do`
///   or `repeat ... until <Receiver>.isReady()`.
///
/// The rule is lexical on purpose (D161): Mint does not follow calls, so a
/// read in a method that only ever runs after readiness is reported as not
/// guarded. The caller reports it as possible, not as certain.
pub(crate) fn facade_field_reads(
    body: &str,
    params: &[crate::schema::Parameter],
    receivers: &BTreeSet<&str>,
) -> Vec<FacadeRead> {
    use ast::{Call, Expression, FunctionArgs, Index, LastStmt, Prefix, Stmt, Suffix, UnOp};
    // The cheap test first: most bodies name no replicated System at all.
    if !receivers.iter().any(|name| body.contains(name)) {
        return Vec::new();
    }
    /// `Receiver.isReady()` as an expression.
    fn ready_call(call: &ast::FunctionCall) -> Option<String> {
        let Prefix::Name(root) = call.prefix() else {
            return None;
        };
        let suffixes = call.suffixes().collect::<Vec<_>>();
        match suffixes.as_slice() {
            [
                Suffix::Index(Index::Dot { name, .. }),
                Suffix::Call(Call::AnonymousCall(_)),
            ] if name.token().to_string() == "isReady" => Some(root.token().to_string()),
            _ => None,
        }
    }
    /// The receivers `expression` proves ready when it is true (`negated`
    /// false) or when it is false (`negated` true).
    fn proven(expression: &Expression, negated: bool, out: &mut Vec<String>) {
        match expression {
            Expression::Parentheses { expression, .. } => proven(expression, negated, out),
            Expression::FunctionCall(call) if !negated => out.extend(ready_call(call)),
            Expression::UnaryOperator {
                unop: UnOp::Not(_),
                expression,
            } if negated => {
                let mut inner = expression.as_ref();
                while let Expression::Parentheses { expression, .. } = inner {
                    inner = expression;
                }
                if let Expression::FunctionCall(call) = inner {
                    out.extend(ready_call(call));
                }
            }
            Expression::BinaryOperator { lhs, binop, rhs } => {
                let joiner = binop.to_string();
                // `a and b` is true only when both are; `a or b` is false only
                // when both are.
                if joiner.trim() == if negated { "or" } else { "and" } {
                    proven(lhs, negated, out);
                    proven(rhs, negated, out);
                }
            }
            _ => {}
        }
    }
    #[derive(Default)]
    struct Scan {
        reads: Vec<(usize, String, String)>,
        targets: BTreeSet<usize>,
        guards: Vec<(String, usize, usize)>,
    }
    impl Scan {
        fn guard(&mut self, receivers: Vec<String>, range: Option<(usize, usize)>) {
            if let Some((start, end)) = range {
                for receiver in receivers {
                    self.guards.push((receiver, start, end));
                }
            }
        }
        fn read<'a>(&mut self, prefix: &Prefix, mut suffixes: impl Iterator<Item = &'a Suffix>) {
            let Prefix::Name(root) = prefix else { return };
            let Some(Suffix::Index(Index::Dot { name, .. })) = suffixes.next() else {
                return;
            };
            self.reads.push((
                root.token().start_position().bytes(),
                root.token().to_string(),
                name.token().to_string(),
            ));
        }
    }
    impl Visitor for Scan {
        fn visit_assignment(&mut self, node: &ast::Assignment) {
            for var in node.variables() {
                if let ast::Var::Expression(target) = var
                    && target.suffixes().count() == 1
                    && let Prefix::Name(root) = target.prefix()
                {
                    self.targets.insert(root.token().start_position().bytes());
                }
            }
        }
        fn visit_var_expression(&mut self, node: &ast::VarExpression) {
            self.read(node.prefix(), node.suffixes());
        }
        fn visit_function_call(&mut self, call: &ast::FunctionCall) {
            self.read(call.prefix(), call.suffixes());
            let Prefix::Name(root) = call.prefix() else {
                return;
            };
            let suffixes = call.suffixes().collect::<Vec<_>>();
            if let [
                Suffix::Index(Index::Dot { name, .. }),
                Suffix::Call(Call::AnonymousCall(arguments)),
            ] = suffixes.as_slice()
                && name.token().to_string() == "onReady"
                && matches!(**arguments, FunctionArgs::Parentheses { .. })
            {
                self.guard(vec![root.token().to_string()], range_of(&**arguments));
            }
        }
        fn visit_if(&mut self, node: &ast::If) {
            let mut ready = Vec::new();
            proven(node.condition(), false, &mut ready);
            self.guard(ready, range_of(node.block()));
            if node.else_if().is_none_or(|branches| branches.is_empty())
                && let Some(otherwise) = node.else_block()
            {
                let mut ready = Vec::new();
                proven(node.condition(), true, &mut ready);
                self.guard(ready, range_of(otherwise));
            }
        }
        fn visit_block(&mut self, block: &ast::Block) {
            let Some((_, block_end)) = range_of(block) else {
                return;
            };
            for statement in block.stmts() {
                let mut ready = Vec::new();
                match statement {
                    // The branch leaves the block, so what follows runs only
                    // when the condition was false.
                    Stmt::If(node)
                        if matches!(
                            node.block().last_stmt(),
                            Some(LastStmt::Return(_) | LastStmt::Break(_) | LastStmt::Continue(_))
                        ) =>
                    {
                        proven(node.condition(), true, &mut ready)
                    }
                    Stmt::While(node) => proven(node.condition(), true, &mut ready),
                    Stmt::Repeat(node) => proven(node.until(), false, &mut ready),
                    _ => {}
                }
                if let Some((_, statement_end)) = range_of(statement) {
                    self.guard(ready, Some((statement_end, block_end)));
                }
            }
        }
    }
    let header = format!(
        "local function __mint_body({}) ",
        params
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let wrapped = format!("{header}{body}\nend\n");
    let Ok(ast) = parse(&wrapped) else {
        return Vec::new();
    };
    let mut collector = ResolverCollector::default();
    collector.visit_ast(&ast);
    let mut scan = Scan::default();
    scan.visit_ast(&ast);
    let mut out = Vec::new();
    for (pos, receiver, field) in scan.reads {
        if !receivers.contains(receiver.as_str()) || scan.targets.contains(&pos) {
            continue;
        }
        // A local or a parameter of the same name is not the System.
        let shadowed = collector.bindings.iter().any(|binding| {
            binding.name == receiver
                && binding.scope_start <= pos
                && pos <= binding.scope_end
                && binding.activation <= pos
        });
        let Some(offset) = pos.checked_sub(header.len()) else {
            continue;
        };
        if shadowed {
            continue;
        }
        let guarded = scan
            .guards
            .iter()
            .any(|(name, start, end)| *name == receiver && *start <= pos && pos < *end);
        out.push(FacadeRead {
            offset,
            receiver,
            field,
            guarded,
        });
    }
    out.sort_by_key(|read| read.offset);
    out.dedup();
    out
}

#[cfg(test)]
mod facade_read_tests {
    use super::*;

    fn reads(body: &str) -> Vec<(String, bool)> {
        let receivers = BTreeSet::from(["Board"]);
        facade_field_reads(body, &[], &receivers)
            .into_iter()
            // The caller keeps only replicated fields; the tests keep
            // everything but the two readiness methods.
            .filter(|read| !matches!(read.field.as_str(), "onReady" | "isReady"))
            .map(|read| {
                assert_eq!(
                    &body[read.offset..read.offset + read.receiver.len()],
                    read.receiver
                );
                (read.field, read.guarded)
            })
            .collect()
    }

    #[test]
    fn a_plain_read_is_not_guarded() {
        assert_eq!(
            reads("\n    print(Board.total + 1)\n"),
            [("total".into(), false)]
        );
        assert_eq!(
            reads("\n    local n = Board.total\n"),
            [("total".into(), false)]
        );
        assert_eq!(
            reads("\n    Board.items:Clear()\n"),
            [("items".into(), false)]
        );
    }

    #[test]
    fn every_documented_guard_is_recognised() {
        for body in [
            "\n    Board.onReady(function()\n        print(Board.total)\n    end)\n",
            "\n    if Board.isReady() then\n        print(Board.total)\n    end\n",
            "\n    if enabled and Board.isReady() then\n        print(Board.total)\n    end\n",
            "\n    if not Board.isReady() then\n        return\n    end\n    print(Board.total)\n",
            "\n    if not Board.isReady() then\n        print(1)\n    else\n        print(Board.total)\n    end\n",
            "\n    if paused or not Board.isReady() then\n        return\n    end\n    print(Board.total)\n",
            "\n    while not Board.isReady() do\n        task.wait()\n    end\n    print(Board.total)\n",
            "\n    repeat\n        task.wait()\n    until Board.isReady()\n    print(Board.total)\n",
            "\n    Board.onReady(function()\n        task.defer(function()\n            print(Board.total)\n        end)\n    end)\n",
        ] {
            assert_eq!(reads(body), [("total".into(), true)], "{body}");
        }
    }

    #[test]
    fn a_guard_covers_only_what_it_proves() {
        for body in [
            // Before the callback, and after it.
            "\n    print(Board.total)\n    Board.onReady(function()\n    end)\n",
            "\n    Board.onReady(function()\n    end)\n    print(Board.total)\n",
            // The other branch.
            "\n    if Board.isReady() then\n        print(1)\n    else\n        print(Board.total)\n    end\n",
            "\n    if not Board.isReady() then\n        print(Board.total)\n    end\n",
            // `or` does not prove readiness; a branch that falls through does not either.
            "\n    if enabled or Board.isReady() then\n        print(Board.total)\n    end\n",
            "\n    if not Board.isReady() then\n        print(1)\n    end\n    print(Board.total)\n",
            // Another System's readiness.
            "\n    Other.onReady(function()\n        print(Board.total)\n    end)\n",
            "\n    if Other.isReady() then\n        print(Board.total)\n    end\n",
            // The guard ends with its block.
            "\n    do\n        if not Board.isReady() then\n            return\n        end\n    end\n    print(Board.total)\n",
        ] {
            assert_eq!(reads(body), [("total".into(), false)], "{body}");
        }
    }

    #[test]
    fn writes_locals_and_other_receivers_are_not_reads() {
        assert_eq!(reads("\n    Board.total = 1\n"), []);
        assert_eq!(
            reads("\n    local Board = {}\n    print(Board.total)\n"),
            []
        );
        assert_eq!(reads("\n    print(Other.total, self.total)\n"), []);
        assert_eq!(reads("\n    print(holder.Board.total)\n"), []);
        // A method of the facade is reported like a field; the caller keeps
        // only the names that are replicated fields.
        let receivers = BTreeSet::from(["Board"]);
        let found = facade_field_reads("\n    print(Board.isReady())\n", &[], &receivers);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].field, "isReady");
    }
}

#[cfg(test)]
mod narrowing_tests {
    use super::*;
    #[test]
    fn unsafe_and_unavailable_narrowing_is_skipped() {
        let body = "\nif x is Enemy then\n local f = function() x += 1 end\nend\nif x is Replica then print(x) end\nif y is Enemy then print(y) end\n";
        let lowered =
            crate::body::prepass::transform(std::path::Path::new("a.mint"), body, body, 0).unwrap();
        let params = [ParamSpec {
            name: "x".into(),
            source_location: None,
        }];
        let (edits, warnings) = narrowing_edits(&lowered, &params, &["Enemy"]);
        assert!(edits.is_empty());
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn recognizes_scoped_is_and_rejects_writes_and_ordinary_calls() {
        let body = "\nif x is Enemy then\n print(x)\nelseif x is Damageable then\n x = nil\nend\nif Enemy.is(x) then print(x) end\nif y is Enemy then print(y) end\n";
        let mut lowered =
            crate::body::prepass::transform(std::path::Path::new("a.mint"), body, body, 0).unwrap();
        let params = [ParamSpec {
            name: "x".into(),
            source_location: None,
        }];
        let (edits, warnings) = narrowing_edits(&lowered, &params, &["Enemy", "Damageable"]);
        assert_eq!(edits.len(), 1, "{edits:?}");
        assert_eq!(warnings.len(), 1);
        lowered.append_edits(edits);
        assert!(lowered.text.contains("then local x = x :: Enemy;"));
        assert!(!lowered.text.contains("local x = x :: Damageable"));
        assert_eq!(lowered.text.lines().count(), body.lines().count());
    }
}
