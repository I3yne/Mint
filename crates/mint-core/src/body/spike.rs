//! Lossless body wrapper and lexical collector adapted from spikes/fullmoon.
//! Keep the spike intact as feasibility evidence. Production extensions live in
//! sibling modules; this file retains the original 18-case resolver behavior.
#![allow(
    dead_code,
    clippy::collapsible_if,
    reason = "incremental port retains the feasibility collector structure"
)]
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

#[derive(Default)]
struct ResolverCollector {
    block_stack: Vec<(usize, usize)>,
    repeat_extensions: Vec<Option<usize>>,
    bindings: Vec<Binding>,
    references: Vec<NameReference>,
    direct_calls: BTreeSet<usize>,
    helpers: Vec<HelperRange>,
    type_depth: usize,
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

impl ResolverCollector {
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
}

impl Visitor for ResolverCollector {
    fn visit_block(&mut self, block: &ast::Block) {
        let (start, mut end) = range_of(block).unwrap_or((0, usize::MAX));
        if let Some(Some(repeat_end)) = self.repeat_extensions.last_mut() {
            end = *repeat_end;
            *self.repeat_extensions.last_mut().unwrap() = None;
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
        let Some((block_start, _block_end)) = range_of(body.block()) else {
            return;
        };
        let activation = body
            .parameters_parentheses()
            .tokens()
            .1
            .token()
            .end_position()
            .bytes();
        let end = body.end_token().token().end_position().bytes();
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
        if let Some((start, end)) = range_of(loop_node.block()) {
            let activation = loop_node.do_token().token().end_position().bytes();
            self.add_binding(
                loop_node.index_variable(),
                Some((start.min(activation), end)),
                activation,
                "numeric for variable",
            );
        }
    }

    fn visit_generic_for(&mut self, loop_node: &ast::GenericFor) {
        if let Some((start, end)) = range_of(loop_node.block()) {
            let activation = loop_node.do_token().token().end_position().bytes();
            for name in loop_node.names().iter() {
                self.add_binding(
                    name,
                    Some((start.min(activation), end)),
                    activation,
                    "generic for variable",
                );
            }
        }
    }

    fn visit_type_info(&mut self, _info: &ast::luau::TypeInfo) {
        self.type_depth += 1;
    }

    fn visit_type_info_end(&mut self, _info: &ast::luau::TypeInfo) {
        self.type_depth = self.type_depth.saturating_sub(1);
    }

    fn visit_function_call(&mut self, call: &ast::FunctionCall) {
        if self.type_depth == 0 {
            if let ast::Prefix::Name(token) = call.prefix() {
                self.add_reference(token);
                if matches!(
                    call.suffixes().next(),
                    Some(ast::Suffix::Call(ast::Call::AnonymousCall(_)))
                ) {
                    self.direct_calls
                        .insert(token.token().start_position().bytes());
                }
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
            return Err(errors
                .iter()
                .map(|error| {
                    let (start, _) = error.range();
                    ResolveDiagnostic {
                        location: SourceLocation {
                            line: start.line(),
                            column: start.character(),
                        },
                        message: error.error_message().to_string(),
                    }
                })
                .collect());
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

    let field_set = fields.iter().cloned().collect::<BTreeSet<_>>();
    let method_set = methods.iter().cloned().collect::<BTreeSet<_>>();
    let mut diagnostics = Vec::new();
    for binding in &collector.bindings {
        if field_set.contains(&binding.name) || method_set.contains(&binding.name) {
            diagnostics.push(ResolveDiagnostic {
                location: binding.location.clone(),
                message: format!(
                    "Mint forbids {} '{}' from shadowing class field '{}'; rename the binding or use the field directly",
                    binding.kind, binding.name, binding.name
                ),
            });
        }
    }

    let mut unique_refs = BTreeMap::new();
    for reference in collector.references {
        unique_refs.entry(reference.start).or_insert(reference);
    }
    let mut edits = Vec::new();
    for reference in unique_refs.values() {
        let is_field = field_set.contains(&reference.name);
        let is_method = method_set.contains(&reference.name);
        if !is_field && !is_method {
            continue;
        }
        let local_binding = collector.bindings.iter().any(|binding| {
            binding.name == reference.name
                && binding.scope_start <= reference.start
                && reference.start <= binding.scope_end
                && binding.activation <= reference.start
        });
        if local_binding {
            continue;
        }
        if let Some(helper) = collector
            .helpers
            .iter()
            .find(|helper| helper.start <= reference.start && reference.start <= helper.end)
        {
            diagnostics.push(ResolveDiagnostic {
                location: reference.location.clone(),
                message: format!(
                    "plain local function '{}' references Mint field '{}'; helpers are not rewritten—move this code into a Mint func or use explicit self.{}",
                    helper.name, reference.name, reference.name
                ),
            });
        } else if is_method && !collector.direct_calls.contains(&reference.start) {
            diagnostics.push(ResolveDiagnostic {
                location: reference.location.clone(),
                message: format!(
                    "method '{}' used as a value; wrap it in an explicit closure",
                    reference.name
                ),
            });
        } else {
            edits.push((reference.start, if is_method { "self:" } else { "self." }));
        }
    }

    if !diagnostics.is_empty() {
        diagnostics.sort_by_key(|d| (d.location.line, d.location.column));
        return Err(diagnostics);
    }

    let mut output = wrapped;
    edits.sort_unstable();
    let edit_count = edits.len();
    for (offset, prefix) in edits.into_iter().rev() {
        output.insert_str(offset, prefix);
    }
    Ok((output, edit_count))
}

/// References not bound by any lexical local or parameter in a Luau body.
/// Used by the project index before it classifies names as members, globals,
/// services or imported classes. Type annotations are intentionally excluded.
#[derive(Clone, Debug)]
pub struct FreeReference {
    pub name: String,
    pub location: SourceLocation,
}
pub fn free_references(
    body: &str,
    params: &[ParamSpec],
    method_line: usize,
) -> Result<Vec<FreeReference>, Vec<ResolveDiagnostic>> {
    let param_names = params
        .iter()
        .map(|p| p.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let wrapped = format!(
        "{}local function __mint_body({param_names}) {body}\nend\n",
        "\n".repeat(method_line.max(1) - 1)
    );
    let parsed = parse(&wrapped).map_err(|errors| {
        errors
            .iter()
            .map(|error| {
                let (start, _) = error.range();
                ResolveDiagnostic {
                    location: SourceLocation {
                        line: start.line(),
                        column: start.character(),
                    },
                    message: error.error_message().to_string(),
                }
            })
            .collect::<Vec<_>>()
    })?;
    let mut collector = ResolverCollector::default();
    collector.visit_ast(&parsed);
    let mut unique = BTreeMap::new();
    for reference in collector.references {
        let local = collector.bindings.iter().any(|binding| {
            binding.name == reference.name
                && binding.scope_start <= reference.start
                && reference.start <= binding.scope_end
                && binding.activation <= reference.start
        });
        if !local {
            unique.entry(reference.start).or_insert(FreeReference {
                name: reference.name,
                location: reference.location,
            });
        }
    }
    Ok(unique.into_values().collect())
}
