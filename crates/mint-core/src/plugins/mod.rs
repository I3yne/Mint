//! Declarative plugins: configuration, dependency validation, and safe templates.
use crate::invariant::Invariant;
pub mod template;

use crate::{
    config::{Side, valid_identifier},
    diagnostics::{Diagnostic, Diagnostics, Result, Span},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize)]
pub struct Annotation {
    pub name: String,
    pub target: String,
    /// Also accepted on the class header, for annotations whose arguments
    /// configure the class as a whole (`@replicated(rate = 10)`).
    pub class_header: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct ProvidedModule {
    pub name: String,
    pub side: Side,
    pub path: PathBuf,
    pub source: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct AddedField {
    pub name: String,
    pub type_name: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct Plugin {
    pub name: String,
    pub annotations: Vec<Annotation>,
    pub fields: Vec<AddedField>,
    pub modules: Vec<ProvidedModule>,
    pub hooks: BTreeMap<String, String>,
    pub templates: Vec<(String, String)>,
    pub requires: Vec<String>,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct PluginSet {
    pub plugins: Vec<Plugin>,
}
fn error(path: &Path, text: &str, line: usize, message: impl Into<String>) -> Diagnostics {
    Diagnostic::error(
        "MINT0001",
        path,
        text,
        Span::line(text, line),
        message,
        "correct the plugin configuration or its files",
    )
    .into()
}
fn list(value: &str) -> impl Iterator<Item = &str> {
    value.split(',').map(str::trim).filter(|s| !s.is_empty())
}
fn read_plugin_file(
    root: &Path,
    config: &Path,
    source: &str,
    line: usize,
    name: &str,
) -> Result<(PathBuf, String)> {
    let relative = Path::new(name);
    if relative.is_absolute()
        || relative
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(error(
            config,
            source,
            line,
            format!("invalid plugin path '{name}'"),
        ));
    }
    let base =
        crate::paths::canonical(root).map_err(|e| error(config, source, line, e.to_string()))?;
    let path = crate::paths::canonical(&root.join(relative))
        .map_err(|e| error(config, source, line, format!("plugin file '{name}': {e}")))?;
    if !path.starts_with(&base) {
        return Err(error(
            config,
            source,
            line,
            "plugin file escapes its directory",
        ));
    }
    let text =
        std::fs::read_to_string(&path).map_err(|e| error(config, source, line, e.to_string()))?;
    if text.len() > 1_000_000 {
        return Err(error(
            config,
            source,
            line,
            "plugin file exceeds one megabyte",
        ));
    }
    Ok((path, text))
}
fn builtin(name: &str) -> Option<Plugin> {
    let (module_name, side, source, annotations, hooks) = match name {
        "input" => (
            "Input",
            Side::Client,
            include_str!("../../../../plugins/input/Input.luau"),
            vec![],
            BTreeMap::new(),
        ),
        "component" => (
            "ComponentService",
            Side::Shared,
            include_str!("../../../../plugins/component/ComponentService.luau"),
            vec![Annotation {
                name: "component".into(),
                target: "class".into(),
                class_header: false,
            }],
            BTreeMap::from([(
                "epilogue".into(),
                include_str!("../../../../plugins/component/register.luau.template").into(),
            )]),
        ),
        "replication" => (
            "Net",
            Side::Shared,
            include_str!("../../../../runtime/Net.luau"),
            vec![
                Annotation {
                    name: "bind".into(),
                    target: "class".into(),
                    class_header: false,
                },
                Annotation {
                    name: "remote".into(),
                    target: "func".into(),
                    class_header: false,
                },
                Annotation {
                    name: "replicated".into(),
                    // Valid on a field, and on the class header for options
                    // (`@replicated(rate = 10)`), which is the form the plan's
                    // §3.1 shows. The schema keeps them apart: field
                    // annotations live on `Field`, header ones on the class.
                    target: "field".into(),
                    class_header: true,
                },
            ],
            BTreeMap::new(),
        ),
        _ => return None,
    };
    Some(Plugin {
        name: name.into(),
        annotations,
        fields: vec![],
        modules: vec![ProvidedModule {
            name: module_name.into(),
            side,
            path: PathBuf::from(format!("plugins/{name}/{module_name}.luau")),
            source: source.into(),
        }],
        hooks,
        templates: Vec::new(),
        requires: vec![],
    })
}
fn parse_plugin(root: &Path, expected: &str) -> Result<Plugin> {
    let path = root.join("plugin.config");
    let text = std::fs::read_to_string(&path).map_err(|e| {
        error(
            &path,
            "",
            1,
            format!("cannot read plugin '{expected}': {e}"),
        )
    })?;
    let mut values = BTreeMap::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.split("--").next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| error(&path, &text, index + 1, "expected key = value"))?;
        let key = key.trim();
        if !matches!(
            key,
            "name"
                | "annotations"
                | "provides"
                | "adds.field"
                | "hook.init"
                | "hook.ready"
                | "hook.destroy"
                | "hook.epilogue"
                | "templates"
                | "requires"
        ) {
            return Err(error(
                &path,
                &text,
                index + 1,
                format!("unknown plugin key '{key}'"),
            ));
        }
        if values
            .insert(key.to_owned(), (index + 1, value.trim().to_owned()))
            .is_some()
        {
            return Err(error(
                &path,
                &text,
                index + 1,
                format!("duplicate plugin key '{key}'"),
            ));
        }
    }
    let (name_line, name) = values
        .get("name")
        .ok_or_else(|| error(&path, &text, 1, "plugin name is required"))?;
    if name != expected || !valid_identifier(name) {
        return Err(error(
            &path,
            &text,
            *name_line,
            format!("plugin name must match directory '{expected}'"),
        ));
    }
    let mut plugin = Plugin {
        name: name.clone(),
        annotations: vec![],
        fields: vec![],
        modules: vec![],
        hooks: BTreeMap::new(),
        templates: Vec::new(),
        requires: vec![],
    };
    if let Some((line, value)) = values.get("annotations") {
        for item in list(value) {
            let (name, target) = item.split_once(':').ok_or_else(|| {
                error(
                    &path,
                    &text,
                    *line,
                    "annotations use name:field, name:func, or name:class",
                )
            })?;
            if !valid_identifier(name)
                || !matches!(target, "field" | "func" | "class")
                || matches!(
                    name,
                    "ready" | "server" | "client" | "remote" | "replicated" | "bind"
                )
            {
                return Err(error(
                    &path,
                    &text,
                    *line,
                    format!("invalid or reserved annotation '{item}'"),
                ));
            }
            plugin.annotations.push(Annotation {
                name: name.into(),
                target: target.into(),
                class_header: false,
            });
        }
    }
    if let Some((line, value)) = values.get("adds.field") {
        for item in list(value) {
            let (name, type_name) = item
                .split_once(':')
                .ok_or_else(|| error(&path, &text, *line, "fields use name:Type"))?;
            let (name, type_name) = (name.trim(), type_name.trim());
            if !valid_identifier(name) || type_name.is_empty() {
                return Err(error(
                    &path,
                    &text,
                    *line,
                    format!("invalid added field '{item}'"),
                ));
            }
            plugin.fields.push(AddedField {
                name: name.into(),
                type_name: type_name.into(),
            });
        }
    }
    if let Some((line, value)) = values.get("provides") {
        for item in list(value) {
            let mut parts = item.splitn(3, ':');
            let (Some(name), Some(side), Some(file)) = (parts.next(), parts.next(), parts.next())
            else {
                return Err(error(
                    &path,
                    &text,
                    *line,
                    "provides uses Name:shared|server|client:path",
                ));
            };
            if !valid_identifier(name) {
                return Err(error(&path, &text, *line, "invalid provided module name"));
            }
            let side = match side {
                "shared" => Side::Shared,
                "server" => Side::Server,
                "client" => Side::Client,
                _ => return Err(error(&path, &text, *line, "invalid provided module side")),
            };
            let (file, source) = read_plugin_file(root, &path, &text, *line, file)?;
            plugin.modules.push(ProvidedModule {
                name: name.into(),
                side,
                path: file,
                source,
            });
        }
    }
    for key in ["hook.init", "hook.ready", "hook.destroy", "hook.epilogue"] {
        if let Some((line, file)) = values.get(key) {
            let (_, content) = read_plugin_file(root, &path, &text, *line, file)?;
            plugin.hooks.insert(key[5..].into(), content);
        }
    }
    if let Some((line, files)) = values.get("templates") {
        for file in list(files) {
            let (_, content) = read_plugin_file(root, &path, &text, *line, file)?;
            if plugin.templates.iter().any(|(name, _)| name == file) {
                return Err(error(
                    &path,
                    &text,
                    *line,
                    format!("duplicate template '{file}'"),
                ));
            }
            plugin.templates.push((file.into(), content));
        }
    }
    if let Some((line, requires)) = values.get("requires") {
        for dependency in list(requires) {
            if !valid_identifier(dependency) {
                return Err(error(
                    &path,
                    &text,
                    *line,
                    format!("invalid dependency '{dependency}'"),
                ));
            }
            plugin.requires.push(dependency.into());
        }
    }
    Ok(plugin)
}
impl PluginSet {
    pub fn annotation(&self, name: &str) -> Option<&Annotation> {
        self.plugins
            .iter()
            .flat_map(|plugin| &plugin.annotations)
            .find(|annotation| annotation.name == name)
    }
    pub fn module(&self, name: &str) -> Option<&ProvidedModule> {
        self.plugins
            .iter()
            .flat_map(|plugin| &plugin.modules)
            .find(|module| module.name == name)
    }
    /// Add plugin fields before project indexing and lexical name resolution.
    pub fn apply_fields(
        &self,
        path: &Path,
        source: &str,
        class: &mut crate::skeleton::ParsedClass,
    ) -> Result<()> {
        if class.header.kind != crate::parser::FileKind::Class {
            return Ok(());
        }
        if class
            .header
            .schema
            .annotations
            .iter()
            .any(|annotation| annotation == "component")
            && self.plugins.iter().any(|plugin| plugin.name == "component")
        {
            let args = &class.header.schema.annotation_args["component"];
            let tokens = crate::lexer::tokenize(path, args)?;
            let nontrivia: Vec<_> = tokens
                .iter()
                .filter(|token| !token.trivia && !token.text.is_empty())
                .collect();
            let valid_tag = nontrivia.len() == 1
                && nontrivia[0].kind == full_moon::tokenizer::TokenKind::StringLiteral
                && args.len() > 2
                && (args.starts_with('\'') || args.starts_with('"'));
            if !valid_tag {
                let span = class.header.annotation_ranges.first().map_or_else(
                    || Span::new(source, 0, 0),
                    |range| Span::new(source, range.start, range.end),
                );
                return Err(Diagnostic::error(
                    "MINT0120",
                    path,
                    source,
                    span,
                    "@component requires a non-empty literal tag",
                    "write @component(\"TagName\") and define the constructor parameter",
                )
                .into());
            }
        }
        if class
            .header
            .schema
            .annotations
            .iter()
            .any(|annotation| annotation == "bind")
            && self
                .plugins
                .iter()
                .any(|plugin| plugin.name == "replication")
        {
            let target_type = class.header.schema.annotation_args["bind"].trim();
            // Header and collision validation occurs in project indexing before
            // this injection; direct plugin callers still fail closed.
            if !valid_identifier(target_type)
                || class
                    .header
                    .schema
                    .fields
                    .iter()
                    .any(|f| f.name == "target")
                || class
                    .header
                    .schema
                    .methods
                    .iter()
                    .any(|m| m.name == "target")
                || class
                    .header
                    .schema
                    .signals
                    .iter()
                    .any(|signal| signal.name == "target")
            {
                return Err(Diagnostic::error(
                    "MINT1501",
                    path,
                    source,
                    Span::new(source, 0, 0),
                    "invalid binding target field",
                    "use a single class name and do not declare target",
                )
                .into());
            }
            class.header.schema.fields.push(crate::schema::Field {
                name: "target".into(),
                type_name: Some(target_type.into()),
                private: false,
                is_static: false,
                reactive: false,
                ready: false,
                annotations: vec![],
                annotation_args: Default::default(),
                line: 1,
                replication_index: None,
                inferred_type: None,
            });
            class.fields.push(crate::skeleton::FieldDecl {
                name: "target".into(),
                initializer: None,
                inferred: false,
                type_range: None,
                init_range: None,
                range: source.len()..source.len(),
                synthetic: true,
            });
        }
        for plugin in &self.plugins {
            for added in &plugin.fields {
                if class.header.schema.parent != "Object" {
                    continue;
                }
                let schema = &mut class.header.schema;
                if schema.fields.iter().any(|f| f.name == added.name)
                    || schema.methods.iter().any(|f| f.name == added.name)
                    || schema.signals.iter().any(|f| f.name == added.name)
                {
                    return Err(Diagnostic::error(
                        "MINT0101",
                        path,
                        source,
                        Span::new(source, 0, 0),
                        format!(
                            "plugin '{}' field '{}' conflicts with a class member",
                            plugin.name, added.name
                        ),
                        "rename the member or the plugin-added field",
                    )
                    .into());
                }
                if full_moon::parse(&format!("type __MintPluginField = {}", added.type_name))
                    .is_err()
                {
                    return Err(Diagnostic::error(
                        "MINT0101",
                        path,
                        source,
                        Span::new(source, 0, 0),
                        format!(
                            "plugin '{}' field '{}' has an invalid type",
                            plugin.name, added.name
                        ),
                        "correct the plugin field type",
                    )
                    .into());
                }
                schema.fields.push(crate::schema::Field {
                    name: added.name.clone(),
                    type_name: Some(added.type_name.clone()),
                    private: false,
                    is_static: false,
                    reactive: false,
                    ready: false,
                    annotations: vec![],
                    annotation_args: Default::default(),
                    line: 1,
                    replication_index: None,
                    inferred_type: None,
                });
                class.fields.push(crate::skeleton::FieldDecl {
                    name: added.name.clone(),
                    initializer: None,
                    inferred: false,
                    type_range: None,
                    init_range: None,
                    range: source.len()..source.len(),
                    synthetic: true,
                });
            }
        }
        for phase in ["init", "ready", "destroy"] {
            for hook in self.render_hooks(path, source, &class.header.schema, phase)? {
                let tokens = crate::lexer::tokenize(path, &hook)?;
                let tokens: Vec<_> = tokens
                    .iter()
                    .filter(|token| !token.trivia)
                    .map(|token| token.text)
                    .collect();
                if tokens
                    .windows(3)
                    .any(|window| window == ["self", ".", "maid"])
                {
                    class.header.schema.uses_maid = true;
                }
            }
        }
        Ok(())
    }
    pub fn validate_component_init(
        &self,
        path: &Path,
        source: &str,
        class: &crate::skeleton::ParsedClass,
        parent: Option<&crate::skeleton::ParsedClass>,
    ) -> Result<()> {
        if !class
            .header
            .schema
            .annotations
            .iter()
            .any(|annotation| annotation == "component")
            || !self.plugins.iter().any(|plugin| plugin.name == "component")
        {
            return Ok(());
        }
        let init = class
            .functions
            .iter()
            .find(|function| function.name == "_init")
            .or_else(|| {
                parent.and_then(|parent| {
                    parent
                        .functions
                        .iter()
                        .find(|function| function.name == "_init")
                })
            });
        let valid = init.is_some_and(|function| {
            function.params.len() == 1
                && function.params[0].type_name.as_deref() == Some("Instance")
                && function.params[0].default.is_none()
                && !matches!(
                    function.kind,
                    crate::schema::MethodKind::Static | crate::schema::MethodKind::Private
                )
        });
        if !valid {
            let span = class.header.annotation_ranges.first().map_or_else(
                || Span::new(source, 0, 0),
                |range| Span::new(source, range.start, range.end),
            );
            return Err(Diagnostic::error(
                "MINT0120",
                path,
                source,
                span,
                "@component requires _init(instance: Instance)",
                "define or inherit a public _init with exactly one Instance parameter",
            )
            .into());
        }
        Ok(())
    }
    pub fn render_hooks(
        &self,
        path: &Path,
        source: &str,
        class: &crate::schema::ClassSchema,
        phase: &str,
    ) -> Result<Vec<String>> {
        let schema = serde_json::to_value(class).invariant("schema serializes");
        let order: Box<dyn Iterator<Item = &Plugin>> = if phase == "destroy" {
            Box::new(self.plugins.iter().rev())
        } else {
            Box::new(self.plugins.iter())
        };
        let mut rendered = Vec::new();
        for plugin in order {
            let mut templates: Vec<&str> = plugin
                .hooks
                .get(phase)
                .map(|template| vec![template.as_str()])
                .unwrap_or_default();
            if phase == "epilogue" {
                templates.extend(
                    plugin
                        .templates
                        .iter()
                        .map(|(_, template)| template.as_str()),
                );
            }
            for template in templates {
                let value = template::render(template, &schema).map_err(|message| {
                    Diagnostic::error(
                        "MINT0101",
                        path,
                        source,
                        Span::new(source, 0, 0),
                        format!("plugin '{}' {phase} template: {message}", plugin.name),
                        "correct the plugin template",
                    )
                })?;
                let wrapped = if phase == "epilogue" {
                    value.clone()
                } else {
                    format!("local function __mint_plugin_test(self: any)\n{value}\nend")
                };
                if let Err(error) = full_moon::parse(&wrapped) {
                    return Err(Diagnostic::error(
                        "MINT0101",
                        path,
                        source,
                        Span::new(source, 0, 0),
                        format!(
                            "plugin '{}' {phase} emits invalid Luau: {error:?}",
                            plugin.name
                        ),
                        "correct the plugin template",
                    )
                    .into());
                }
                rendered.push(value);
            }
        }
        Ok(rendered)
    }
    pub fn load(root: &Path, names: &[String]) -> Result<Self> {
        let config = root.join("mint.config");
        let mut seen = BTreeSet::new();
        let mut plugins = Vec::new();
        for name in names {
            if !valid_identifier(name) {
                return Err(error(
                    &config,
                    "",
                    1,
                    format!("invalid or reserved plugin '{name}'"),
                ));
            }
            if !seen.insert(name.clone()) {
                return Err(error(&config, "", 1, format!("duplicate plugin '{name}'")));
            }
            let directory = root.join("plugins").join(name);
            if directory.is_dir() {
                plugins.push(parse_plugin(&directory, name)?);
            } else if let Some(plugin) = builtin(name) {
                plugins.push(plugin);
            } else {
                plugins.push(parse_plugin(&directory, name)?);
            }
        }
        let mut annotations = BTreeSet::new();
        let mut modules = BTreeSet::new();
        for plugin in &plugins {
            for annotation in &plugin.annotations {
                if !annotations.insert(annotation.name.clone()) {
                    return Err(error(
                        &config,
                        "",
                        1,
                        format!("annotation '{}' has multiple owners", annotation.name),
                    ));
                }
            }
            for module in &plugin.modules {
                if matches!(
                    module.name.as_str(),
                    "Object"
                        | "Mint"
                        | "Services"
                        | "Scheduler"
                        | "Maid"
                        | "Signal"
                        | "Pool"
                        | "Timer"
                        | "Spring"
                        | "TweenHelper"
                        | "TableUtil"
                ) {
                    return Err(error(
                        &config,
                        "",
                        1,
                        format!(
                            "plugin module '{}' collides with a Mint runtime module",
                            module.name
                        ),
                    ));
                }
                if !modules.insert(module.name.clone()) {
                    return Err(error(
                        &config,
                        "",
                        1,
                        format!(
                            "duplicate provided module '{}' on {}",
                            module.name,
                            module.side.as_str()
                        ),
                    ));
                }
            }
            for dependency in &plugin.requires {
                if !seen.contains(dependency) {
                    return Err(error(
                        &config,
                        "",
                        1,
                        format!(
                            "plugin '{}' requires enabled plugin '{dependency}'",
                            plugin.name
                        ),
                    ));
                }
            }
        }
        fn visit(
            index: usize,
            plugins: &[Plugin],
            marks: &mut [u8],
        ) -> std::result::Result<(), String> {
            if marks[index] == 1 {
                return Err(format!(
                    "plugin dependency cycle involving '{}'",
                    plugins[index].name
                ));
            }
            if marks[index] == 2 {
                return Ok(());
            }
            marks[index] = 1;
            for dependency in &plugins[index].requires {
                let next = plugins
                    .iter()
                    .position(|p| &p.name == dependency)
                    .invariant("dependencies checked");
                visit(next, plugins, marks)?;
            }
            marks[index] = 2;
            Ok(())
        }
        let mut marks = vec![0; plugins.len()];
        for index in 0..plugins.len() {
            visit(index, &plugins, &mut marks).map_err(|e| error(&config, "", 1, e))?;
        }
        Ok(Self { plugins })
    }
}

/// Parse optional annotation arguments `( ... )` across one or more lines,
/// preserving their Luau spelling.
pub(crate) fn annotation_args(
    path: &Path,
    source: &str,
    tokens: &[&crate::lexer::Token<'_>],
    mut pos: usize,
    end: usize,
) -> Result<(String, usize)> {
    if pos >= end
        || tokens[pos].text != "("
        || (pos > 0 && tokens[pos].span.line != tokens[pos - 1].span.line)
    {
        return Ok((String::new(), pos));
    }
    let open = pos;
    let mut stack: Vec<&str> = Vec::new();
    while pos < end {
        match tokens[pos].text {
            "(" => stack.push(")"),
            "{" => stack.push("}"),
            "[" => stack.push("]"),
            ")" | "}" | "]" => {
                if stack.pop() != Some(tokens[pos].text) {
                    return Err(Diagnostic::error(
                        "MINT0120",
                        path,
                        source,
                        tokens[pos].span.clone(),
                        "mismatched delimiter in annotation arguments",
                        "match every '(', '{', and '[' inside the annotation",
                    )
                    .into());
                }
                if stack.is_empty() {
                    break;
                }
            }
            _ => {}
        }
        pos += 1;
    }
    if pos == end {
        return Err(Diagnostic::error(
            "MINT0120",
            path,
            source,
            tokens[open].span.clone(),
            "unclosed annotation arguments",
            "close the annotation parentheses with ')'",
        )
        .into());
    }
    let args = source[tokens[open].span.end..tokens[pos].span.start]
        .trim()
        .to_owned();
    if full_moon::parse(&format!("local __mint_annotation = {{ {args} }}")).is_err() {
        return Err(Diagnostic::error(
            "MINT0120",
            path,
            source,
            tokens[open].span.clone(),
            "invalid annotation arguments",
            "use valid Luau expressions inside the annotation",
        )
        .into());
    }
    Ok((args, pos + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Tests run in parallel in one process and the clock can repeat (see
    /// `temp` in `crates/mint-cli/tests/vertical_slice.rs`); the counter
    /// keeps their directories apart.
    static NEXT_TEMP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    fn temp() -> PathBuf {
        let path = crate::paths::canonical(&std::env::temp_dir())
            .unwrap()
            .join(format!(
                "mint-plugin-test-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT_TEMP.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
        std::fs::create_dir_all(path.join("plugins")).unwrap();
        path
    }
    fn plugin(root: &Path, name: &str, text: &str) {
        let directory = root.join("plugins").join(name);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("plugin.config"), text).unwrap();
    }
    #[test]
    fn loads_templates_modules_fields_and_validates_graph() {
        let root = temp();
        plugin(
            &root,
            "alpha",
            "name = alpha\nannotations = stamp:field\nadds.field = Counter:number\nprovides = Helper:shared:helper.luau\nhook.init = init.txt\nrequires = beta\n",
        );
        plugin(&root, "beta", "name = beta\n");
        std::fs::write(root.join("plugins/alpha/helper.luau"), "return {}\n").unwrap();
        std::fs::write(root.join("plugins/alpha/init.txt"), "self.Counter = 0\n").unwrap();
        let set = PluginSet::load(&root, &["alpha".into(), "beta".into()]).unwrap();
        assert_eq!(set.plugins[0].fields[0].name, "Counter");
        assert_eq!(set.plugins[0].annotations[0].target, "field");
        assert_eq!(set.plugins[0].modules[0].side, Side::Shared);
        assert_eq!(set.plugins[0].hooks["init"], "self.Counter = 0\n");
        assert!(PluginSet::load(&root, &["alpha".into()]).is_err());
        // `replication` became an embedded plugin with the @remote round, so it
        // now loads by name like input and component (D056).
        let replication = PluginSet::load(&root, &["replication".into()]).unwrap();
        assert_eq!(replication.plugins[0].name, "replication");
        assert!(
            replication.plugins[0]
                .annotations
                .iter()
                .any(|a| a.name == "remote" && a.target == "func")
        );
        plugin(&root, "beta", "name = beta\nrequires = alpha\n");
        assert!(PluginSet::load(&root, &["alpha".into(), "beta".into()]).is_err());
        plugin(&root, "beta", "name = beta\nannotations = stamp:func\n");
        assert!(PluginSet::load(&root, &["alpha".into(), "beta".into()]).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn binding_injects_synthetic_typed_target() {
        let plugins = PluginSet::load(Path::new("."), &["replication".into()]).unwrap();
        let path = Path::new("View.mint");
        let source =
            "@client\n@bind(Enemy)\nclassName View\nfunc _init()\n print(target.Id)\nend\n";
        let mut class =
            crate::skeleton::parse_class_with_plugins(path, source, None, &plugins).unwrap();
        plugins.apply_fields(path, source, &mut class).unwrap();
        let target = class
            .header
            .schema
            .fields
            .iter()
            .find(|field| field.name == "target")
            .unwrap();
        assert_eq!(target.type_name.as_deref(), Some("Enemy"));
        assert!(
            class
                .fields
                .iter()
                .any(|field| field.name == "target" && field.synthetic)
        );
    }

    #[test]
    fn rejects_invalid_configuration_and_path_traversal() {
        let root = temp();
        plugin(&root, "alpha", "name = alpha\nhook.init = ../outside\n");
        assert!(PluginSet::load(&root, &["alpha".into()]).is_err());
        plugin(&root, "alpha", "name = alpha\nannotations = remote:func\n");
        assert!(PluginSet::load(&root, &["alpha".into()]).is_err());
        plugin(&root, "alpha", "name = alpha\nunknown = value\n");
        assert!(PluginSet::load(&root, &["alpha".into()]).is_err());
        plugin(&root, "alpha", "name = wrong\n");
        assert!(PluginSet::load(&root, &["alpha".into()]).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
