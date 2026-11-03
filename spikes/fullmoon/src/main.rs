use full_moon::{
    LuaVersion, ast,
    node::Node,
    parse,
    tokenizer::{Lexer, LexerResult, Token, TokenKind, TokenReference},
    visitors::Visitor,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fs,
    path::{Path, PathBuf},
};

fn show_errors(errors: &[full_moon::Error]) {
    for error in errors.iter().take(4) {
        let (start, end) = error.range();
        println!(
            "  {}:{}-{}:{}: {}",
            start.line(),
            start.character(),
            end.line(),
            end.character(),
            error.error_message()
        );
    }
    if errors.len() > 4 {
        println!("  ... {} more parser errors", errors.len() - 4);
    }
}

fn syntax_cases() -> Vec<(&'static str, &'static str)> {
    vec![
        ("type annotations", "local count: number = 1"),
        ("generics", "local function id<T>(x: T): T return x end"),
        ("type packs", "type Pack<T...> = () -> T...\nlocal function f<T...>(...: T...): T... return ... end"),
        ("typeof", "local value: typeof(game) = game"),
        ("type casts ::", "local value = candidate :: number"),
        ("compound assignment", "local n = 0\nn += 1\nn ..= \"!\""),
        ("continue", "for i = 1, 3 do if i == 2 then continue end end"),
        ("if-expressions", "local result = if ready then 1 elseif waiting then 2 else 0"),
        ("string interpolation", "local x = 4\nlocal text = `x = {x}`"),
        ("generalized iteration", "for key, value in {a = 1, b = 2} do print(key, value) end"),
        ("attributes @native and @checked", "@native local function fast() end\n@checked local function checked() end"),
        ("read/write table properties", "type Props = { read health: number, write speed: number }"),
        ("export type", "export type Public = { value: number }"),
        ("singleton, union, intersection types", "type S = \"red\" | \"blue\"\ntype B = true | false\ntype I = {x: number} & {y: number}"),
        ("--!strict and --!native comments", "--!strict\n--!native\nlocal n: number = 1"),
        ("underscored, binary, hexadecimal numbers", "local a = 1_000\nlocal b = 0b1010\nlocal c = 0xFF"),
        ("varargs", "local function collect(...) return ... end"),
        ("goto/labels (not standard Luau)", "::again::\ngoto again"),
    ]
}

fn syntax_command() {
    let mut passed = 0usize;
    for (name, snippet) in syntax_cases() {
        match parse(snippet) {
            Ok(_) => {
                passed += 1;
                println!("PASS\t{name}");
            }
            Err(errors) => {
                println!("FAIL\t{name}");
                show_errors(&errors);
            }
        }
    }
    println!("SUMMARY\t{passed} passed; {} cases", syntax_cases().len());
}

fn is_lua_source(path: &Path) -> bool {
    matches!(path.extension().and_then(|x| x.to_str()), Some("lua" | "luau"))
}

fn visit_files(path: &Path, files: &mut Vec<PathBuf>) {
    if path.is_file() {
        if is_lua_source(path) {
            files.push(path.to_path_buf());
        }
        return;
    }
    let Ok(entries) = fs::read_dir(path) else { return };
    for entry in entries.flatten() {
        let child = entry.path();
        if child.is_dir() {
            visit_files(&child, files);
        } else if is_lua_source(&child) {
            files.push(child);
        }
    }
}

fn corpus_command(paths: &[String]) {
    let mut total = 0usize;
    let mut ok = 0usize;
    let mut failures: BTreeMap<String, usize> = BTreeMap::new();
    for arg in paths {
        let path = PathBuf::from(arg);
        let mut files = Vec::new();
        visit_files(&path, &mut files);
        files.sort();
        let path_total = files.len();
        let mut path_ok = 0usize;
        let mut path_failed = 0usize;
        for file in files {
            total += 1;
            let text = match fs::read_to_string(&file) {
                Ok(text) => text,
                Err(error) => {
                    path_failed += 1;
                    let reason = format!("io: {error}");
                    println!("FAILFILE\t{}\t{}", file.display(), reason);
                    *failures.entry(reason).or_default() += 1;
                    continue;
                }
            };
            match parse(&text) {
                Ok(_) => {
                    ok += 1;
                    path_ok += 1;
                }
                Err(errors) => {
                    path_failed += 1;
                    let reason = errors
                        .first()
                        .map(|e| e.error_message().lines().next().unwrap_or("parse error").to_string())
                        .unwrap_or_else(|| "parse error".to_string());
                    println!("FAILFILE\t{}\t{}", file.display(), reason);
                    *failures.entry(reason).or_default() += 1;
                }
            }
        }
        println!("CORPUS\t{}\ttotal={} parsed={} failed={}", path.display(), path_total, path_ok, path_failed);
    }
    println!("TOTAL\ttotal={total} parsed={ok} failed={}", total - ok);
    for (reason, count) in failures.iter().take(25) {
        println!("REASON\t{count}\t{reason}");
    }
    if failures.len() > 25 {
        println!("REASON\t... {} additional distinct reason groups", failures.len() - 25);
    }
}

#[derive(Default)]
struct IdentifierVisitor {
    count: usize,
    found: Vec<(String, usize, usize, usize, usize)>,
}

impl Visitor for IdentifierVisitor {
    fn visit_identifier(&mut self, token: &Token) {
        self.count += 1;
        let start = token.start_position();
        let end = token.end_position();
        let text = token.to_string();
        self.found.push((text, start.bytes(), end.bytes(), start.line(), start.character()));
    }
}

fn positions_command(file: &str) {
    let source = fs::read_to_string(file).expect("read source file");
    let ast = match parse(&source) {
        Ok(ast) => ast,
        Err(errors) => {
            println!("PARSE FAIL {file}");
            show_errors(&errors);
            return;
        }
    };
    let round_trip = ast.to_string();
    println!("AST_ROUNDTRIP_IDENTICAL\t{}", round_trip == source);
    println!("SOURCE_BYTES\t{}", source.len());

    let lexer = Lexer::new(&source, LuaVersion::new()).collect();
    let tokens = match lexer {
        LexerResult::Ok(tokens) | LexerResult::Recovered(tokens, _) => tokens,
        LexerResult::Fatal(errors) => {
            println!("LEXER_FATAL\t{}", errors.len());
            return;
        }
    };
    let mut bad_spans = 0usize;
    let mut identifiers = 0usize;
    let mut trivia = 0usize;
    for token in &tokens {
        let start = token.start_position();
        let end = token.end_position();
        let a = start.bytes();
        let b = end.bytes();
        if b < a || b > source.len() || source.get(a..b) != Some(token.to_string().as_str()) {
            bad_spans += 1;
        }
        if token.token_kind() == TokenKind::Identifier {
            identifiers += 1;
        }
        if token.token_type().is_trivia() {
            trivia += 1;
        }
    }
    let mut visitor = IdentifierVisitor::default();
    visitor.visit_ast(&ast);
    println!("TOKENS\t{}\tidentifiers={} trivia={} bad_spans={}", tokens.len(), identifiers, trivia, bad_spans);
    println!("AST_IDENTIFIER_NODES\t{}", visitor.count);
    println!("FIRST_IDENTIFIERS (text, byte start/end, line, character):");
    for item in visitor.found.iter().take(12) {
        println!("  {:?}", item);
    }
}

fn body_test() {
    let mint = "extends Object\nclassName Player\n\nfunc Move(dt: number)\n    local n = 1\n    missing(n)\nend\n";
    let header = "func Move(dt: number)";
    let header_at = mint.find(header).expect("method header");
    let line = mint[..header_at].bytes().filter(|b| *b == b'\n').count() + 1;
    let body_start = header_at + header.len();
    let body_end = mint[body_start..].find("\nend").map(|n| body_start + n).unwrap();
    let body = &mint[body_start..body_end];
    let wrapped = format!("{}local function __mint_body(dt) {}\nend\n", "\n".repeat(line - 1), body);
    match parse(&wrapped) {
        Err(errors) => {
            println!("BODY_PARSE_FAIL");
            show_errors(&errors);
        }
        Ok(ast) => {
            let mut visitor = IdentifierVisitor::default();
            visitor.visit_ast(&ast);
            let missing = visitor.found.iter().find(|entry| entry.0 == "missing");
            println!("METHOD_HEADER_LINE\t{line}");
            println!("MINT_SOURCE\n{mint}WRAPPED\n{wrapped}");
            match missing {
                Some((name, _start, _end, token_line, character)) => {
                    println!("MAPPED_IDENTIFIER\t{name}\tline={token_line}\tcharacter={character}");
                    println!("EXPECTED\tmissing\tline=6\tcharacter=5 (1-based source column)");
                }
                None => println!("MISSING_IDENTIFIER_NOT_FOUND"),
            }
            println!("ROUNDTRIP_IDENTICAL\t{}", ast.to_string() == wrapped);
        }
    }
}

#[derive(Clone, Debug)]
struct SourceLocation {
    line: usize,
    column: usize,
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
        let end = body
            .end_token()
            .token()
            .end_position()
            .bytes();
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
struct ParamSpec {
    name: String,
    source_location: Option<SourceLocation>,
}

#[derive(Clone, Debug)]
struct ResolveDiagnostic {
    location: SourceLocation,
    message: String,
}

fn parse_param_specs(spec: &str) -> Vec<ParamSpec> {
    if spec.trim().is_empty() || spec.trim() == "-" {
        return Vec::new();
    }
    spec.split(',')
        .filter_map(|item| {
            let item = item.trim();
            if item.is_empty() || item == "..." {
                return None;
            }
            let (name, location) = match item.rsplit_once('@') {
                Some((name, at)) => {
                    let mut parts = at.split(':');
                    let line = parts.next()?.parse::<usize>().ok()?;
                    let column = parts.next()?.parse::<usize>().ok()?;
                    (name.trim(), Some(SourceLocation { line, column }))
                }
                None => (item, None),
            };
            Some(ParamSpec {
                name: name.to_string(),
                source_location: location,
            })
        })
        .collect()
}

fn resolve_body(
    body: &str,
    fields: &[String],
    params: &[ParamSpec],
    method_line: usize,
) -> Result<(String, usize), Vec<ResolveDiagnostic>> {
    let line = method_line.max(1);
    let param_names = params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ");
    let header = format!("{}local function __mint_body({param_names})", "\n".repeat(line - 1));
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
    let mut diagnostics = Vec::new();
    for binding in &collector.bindings {
        if field_set.contains(&binding.name) {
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
        if !field_set.contains(&reference.name) {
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
        } else {
            edits.push(reference.start);
        }
    }

    if !diagnostics.is_empty() {
        diagnostics.sort_by_key(|d| (d.location.line, d.location.column));
        return Err(diagnostics);
    }

    let mut output = wrapped;
    edits.sort_unstable();
    let edit_count = edits.len();
    for offset in edits.into_iter().rev() {
        output.insert_str(offset, "self.");
    }
    Ok((output, edit_count))
}

fn resolve_cli(fields_arg: &str, params_arg: &str, method_line: usize, file: &str) {
    let fields = fields_arg
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    let params = parse_param_specs(params_arg);
    let body = fs::read_to_string(file).expect("read method body file");
    match resolve_body(&body, &fields, &params, method_line) {
        Ok((output, _)) => {
            println!("{}", output);
        }
        Err(errors) => {
            for error in errors {
                eprintln!("{}:{}: error: {}", error.location.line, error.location.column, error.message);
            }
            std::process::exit(1);
        }
    }
}

fn resolver_tests() {
    let fields = ["x", "y", "hp"]
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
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
    match resolve_body(body, &fields, &[], 1) {
        Ok((output, _)) => {
            let checks = [
                ("plain read", "local a = self.x"),
                ("assignment", "self.x = a"),
                ("compound assignment", "self.x += dt"),
                ("nested closure", "function() return self.y end"),
                ("nested closure varargs", "function(...) return self.hp end"),
                ("local helper unchanged", "local function safeHelper(v)"),
                ("local helper call unchanged", "safeHelper(self.x)"),
                ("numeric for", "do self.x += i end"),
                ("generic for", "{x = 1, v = self.y}"),
                ("repeat-until", "until temp > 0 or self.y > 3"),
                ("table keys vs values", "{ x = 1, v = self.x, [self.x] = self.y }"),
                ("dot/colon member names", "obj.x = self.y\nobj:x()"),
                ("method call on field", "self.x:Method()"),
                ("interpolation", "`x={self.x}, hp={self.hp}`"),
                ("typeof type annotation is untouched", "typed: typeof(x) = self.x"),
                ("type cast", "self.y :: number"),
                ("global function", "print(self.x)"),
                ("varargs", "pass(self.x, self.y)"),
            ];
            let mut failures = 0;
            for (name, expected) in checks {
                if output.contains(expected) {
                    println!("PASS\t{name}");
                } else {
                    failures += 1;
                    println!("FAIL\t{name}\tmissing expected: {expected}");
                }
            }
            let original = format!("local function __mint_body() {}\nend\n", body);
            let line_preserving = output.lines().count() == original.lines().count();
            println!("{}\tline-preserving rewrite", if line_preserving { "PASS" } else { "FAIL" });
            if !line_preserving { failures += 1; }
            println!("--- transformed valid body ---\n{output}--- end ---");
            if failures != 0 {
                std::process::exit(1);
            }
        }
        Err(errors) => {
            for error in errors {
                println!("FAIL\tvalid resolver sample\t{}:{} {}", error.location.line, error.location.column, error.message);
            }
            std::process::exit(1);
        }
    }

    let local_shadow = "\n    local x = 1\n    return x\n";
    let locals = resolve_body(local_shadow, &fields, &[], 4).unwrap_err();
    println!("SHADOW_LOCAL\t{}:{}\t{}", locals[0].location.line, locals[0].location.column, locals[0].message);

    let param_shadow = resolve_body(
        "\n    return x\n",
        &fields,
        &[ParamSpec { name: "x".into(), source_location: Some(SourceLocation { line: 4, column: 11 }) }],
        4,
    ).unwrap_err();
    println!("SHADOW_PARAMETER\t{}:{}\t{}", param_shadow[0].location.line, param_shadow[0].location.column, param_shadow[0].message);

    let helper = resolve_body(
        "\n    local function helper()\n        return x\n    end\n    return helper()\n",
        &fields,
        &[],
        1,
    ).unwrap_err();
    println!("LOCAL_FUNCTION_FIELD_ERROR\t{}:{}\t{}", helper[0].location.line, helper[0].location.column, helper[0].message);
}

fn main() {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("syntax") => syntax_command(),
        Some("corpus") => corpus_command(&args[2..]),
        Some("positions") if args.len() >= 3 => positions_command(&args[2]),
        Some("body-test") => body_test(),
        Some("resolve-test") => resolver_tests(),
        Some("resolve") if args.len() >= 6 => {
            let method_line = args[4].parse::<usize>().unwrap_or(1);
            resolve_cli(&args[2], &args[3], method_line, &args[5]);
        }
        Some("parse") if args.len() >= 3 => {
            let text = fs::read_to_string(&args[2]).expect("read source file");
            match parse(&text) {
                Ok(_) => println!("PARSE OK {}", args[2]),
                Err(errors) => {
                    println!("PARSE FAIL {}", args[2]);
                    show_errors(&errors);
                }
            }
        }
        _ => {
            eprintln!("usage: fullmoon-spike <syntax|corpus PATH...|positions FILE|body-test|resolve-test|resolve FIELDS PARAMS LINE BODY_FILE|parse FILE>");
            std::process::exit(2);
        }
    }
}
