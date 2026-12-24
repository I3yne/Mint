//! A Rojo-compatible sourcemap built inside Mint, without running `rojo`.
//!
//! The JSON shape and resolution rules follow Rojo 7.7.1's `rojo sourcemap`
//! output so that `luau-lsp` can resolve `require` paths from it: the same
//! `name`/`className`/`filePaths`/`children` nodes, `$path` directory and
//! file mappings, `init` scripts, `.server`/`.client` script classes,
//! `emitLegacyScripts`, nested project files, JSONC project files, models,
//! meta files, and the script-only filter.
//!
//! Rojo itself is MPL-2.0. This module is an independent implementation
//! written for Mint after observing Rojo's output; no Rojo source code is
//! copied. See `THIRD_PARTY_NOTICES.md`.
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

/// The `rojo` config/option value that selects this builder.
pub const INTERNAL_ROJO: &str = "internal";

/// One node of the sourcemap tree, in the shape Rojo writes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourcemapNode {
    pub name: String,
    pub class_name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub file_paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<SourcemapNode>,
}

fn is_service(name: &str) -> bool {
    static SERVICES: OnceLock<BTreeSet<String>> = OnceLock::new();
    SERVICES
        .get_or_init(|| {
            let data: Value = serde_json::from_str(include_str!("../../../data/services.json"))
                .unwrap_or(Value::Null);
            data["services"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .contains(name)
}

fn is_script_class(class_name: &str) -> bool {
    matches!(class_name, "Script" | "LocalScript" | "ModuleScript")
}

fn is_project_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".project.json") || name.ends_with(".project.jsonc"))
}

fn project_name(project: &Value, path: &Path) -> Result<String, String> {
    if let Some(name) = project
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
    {
        return Ok(name.to_owned());
    }
    let file = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "invalid Rojo project path".to_owned())?;
    if matches!(file, "default.project.json" | "default.project.jsonc") {
        return path
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .map(str::to_owned)
            .ok_or_else(|| "the folder of the Rojo project cannot be used as its name".to_owned());
    }
    for suffix in [".project.jsonc", ".project.json"] {
        if let Some(stem) = file.strip_suffix(suffix)
            && !stem.is_empty()
        {
            return Ok(stem.to_owned());
        }
    }
    Err(format!("the Rojo project name cannot be read from {file}"))
}

/// Parse JSONC (comments and trailing commas), as Rojo does for project,
/// model and meta files.
fn parse_jsonc(text: &str) -> Result<Value, serde_json::Error> {
    let without_comments = strip_comments(text);
    let clean = strip_trailing_commas(&without_comments);
    serde_json::from_str(&clean)
}

fn strip_comments(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut in_string = false;
    while i < bytes.len() {
        let byte = bytes[i];
        if in_string {
            out.push(byte);
            if byte == b'\\' && i + 1 < bytes.len() {
                out.push(bytes[i + 1]);
                i += 2;
                continue;
            }
            if byte == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if byte == b'"' {
            in_string = true;
            out.push(b'"');
            i += 1;
            continue;
        }
        if byte == b'/' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'/' {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                out.push(b' ');
                continue;
            }
            if bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    if bytes[i] == b'\n' {
                        out.push(b'\n');
                    }
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
                out.push(b' ');
                continue;
            }
        }
        out.push(byte);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_default()
}

fn strip_trailing_commas(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut in_string = false;
    while i < bytes.len() {
        let byte = bytes[i];
        if in_string {
            out.push(byte);
            if byte == b'\\' && i + 1 < bytes.len() {
                out.push(bytes[i + 1]);
                i += 2;
                continue;
            }
            if byte == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if byte == b'"' {
            in_string = true;
            out.push(b'"');
            i += 1;
            continue;
        }
        if byte == b',' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && matches!(bytes[j], b'}' | b']') {
                i += 1;
                continue;
            }
        }
        out.push(byte);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_default()
}

/// Serialize a path relative to `base` with `/` separators, as Rojo does.
fn relative_path(base: &Path, path: &Path) -> String {
    let base_parts: Vec<Component> = base.components().collect();
    let path_parts: Vec<Component> = path.components().collect();
    let mut common = 0;
    while common < base_parts.len()
        && common < path_parts.len()
        && base_parts[common] == path_parts[common]
    {
        common += 1;
    }
    let mut out = PathBuf::new();
    for _ in common..base_parts.len() {
        out.push("..");
    }
    for part in &path_parts[common..] {
        out.push(part.as_os_str());
    }
    out.to_string_lossy().replace('\\', "/")
}

/// The fixed priority order Rojo uses for init scripts in one folder.
fn init_info(file_name: &str) -> Option<(u8, &'static str)> {
    match file_name {
        "init.lua" => Some((0, "ModuleScript")),
        "init.luau" => Some((1, "ModuleScript")),
        "init.server.lua" => Some((2, "Script")),
        "init.server.luau" => Some((3, "Script")),
        "init.client.lua" => Some((4, "LocalScript")),
        "init.client.luau" => Some((5, "LocalScript")),
        "init.plugin.lua" => Some((6, "Script")),
        "init.plugin.luau" => Some((7, "Script")),
        _ => None,
    }
}

/// The meta file Rojo reads for a script file: `A.server.luau` reads
/// `A.meta.json`; `data.json` reads `data.meta.json`.
fn meta_path_for_file(path: &Path) -> Option<PathBuf> {
    let file_name = path.file_name()?.to_str()?;
    let stem = if let Some(base) = file_name
        .strip_suffix(".luau")
        .or_else(|| file_name.strip_suffix(".lua"))
    {
        base.strip_suffix(".server")
            .or_else(|| base.strip_suffix(".client"))
            .or_else(|| base.strip_suffix(".plugin"))
            .unwrap_or(base)
    } else {
        file_name.strip_suffix(".json")?
    };
    Some(path.with_file_name(format!("{stem}.meta.json")))
}

fn meta_class_name(meta_path: &Path) -> Result<Option<String>, String> {
    if !meta_path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(meta_path).map_err(|error| {
        format!(
            "File contained malformed .meta.json data: {}: {error}",
            meta_path.display()
        )
    })?;
    let json = parse_jsonc(&text).map_err(|error| {
        format!(
            "File contained malformed .meta.json data: {}: {error}",
            meta_path.display()
        )
    })?;
    Ok(json
        .get("className")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_owned))
}

struct Build<'a> {
    /// Folder relative paths are written against (the outer project's folder).
    out_base: &'a Path,
    /// Rojo's `emitLegacyScripts` (true when omitted, as in Rojo 7.7.1).
    legacy_scripts: bool,
    /// Project files being expanded, to reject a cycle.
    stack: Vec<PathBuf>,
}

impl Build<'_> {
    fn canonical(&self, path: &Path) -> Result<PathBuf, String> {
        std::fs::canonicalize(path).map_err(|error| {
            format!(
                "Rojo project referred to a path that could not be turned into an instance by Mint: {} ({error})",
                path.display()
            )
        })
    }

    fn script_class<'a>(&self, base: &'a str) -> (&'a str, &'static str) {
        if let Some(name) = base.strip_suffix(".server") {
            (name, "Script")
        } else if let Some(name) = base.strip_suffix(".client") {
            (
                name,
                if self.legacy_scripts {
                    "LocalScript"
                } else {
                    "Script"
                },
            )
        } else if let Some(name) = base.strip_suffix(".plugin") {
            (name, "Script")
        } else {
            (base, "ModuleScript")
        }
    }

    fn infer_class_name(name: &str, parent_class: Option<&str>) -> Option<String> {
        match parent_class {
            Some("DataModel") if is_service(name) => Some(name.to_owned()),
            Some("StarterPlayer")
                if matches!(name, "StarterPlayerScripts" | "StarterCharacterScripts") =>
            {
                Some(name.to_owned())
            }
            Some("Workspace") if name == "Terrain" => Some(name.to_owned()),
            _ => None,
        }
    }

    fn override_file_error(
        name: &str,
        project_class: &str,
        filesystem_class: &str,
        project_path: &Path,
        file_path: &Path,
    ) -> String {
        format!(
            "ClassName for Instance \"{name}\" was specified in both the project file (as \"{project_class}\") and from the filesystem (as \"{filesystem_class}\"). If $className and $path are both set, $path must refer to a Folder. Project path: {} Filesystem path: {}",
            project_path.display(),
            file_path.display()
        )
    }

    fn project_node(
        &mut self,
        name: &str,
        node: &serde_json::Map<String, Value>,
        base_dir: &Path,
        parent_class: Option<&str>,
    ) -> Result<Option<SourcemapNode>, String> {
        let class_override = node
            .get("$className")
            .and_then(Value::as_str)
            .filter(|class| !class.is_empty());
        let path_value = node.get("$path").and_then(Value::as_str);

        if let Some(path_text) = path_value {
            let resolved = base_dir.join(path_text);
            let metadata = match std::fs::metadata(&resolved) {
                Ok(metadata) => metadata,
                Err(error) => {
                    // A missing `$path` on a node whose class can be inferred
                    // (a service, or an explicit `$className`) is ignored by
                    // Rojo; the node still exists with its project children.
                    if let Some(class) = class_override
                        .map(str::to_owned)
                        .or_else(|| Self::infer_class_name(name, parent_class))
                    {
                        let children =
                            self.project_children(node, base_dir, Some(class.as_str()))?;
                        if !is_script_class(&class) && children.is_empty() {
                            return Ok(None);
                        }
                        return Ok(Some(SourcemapNode {
                            name: name.to_owned(),
                            class_name: class,
                            file_paths: Vec::new(),
                            children,
                        }));
                    }
                    return Err(self.canonical(&resolved).err().unwrap_or_else(|| {
                        format!("cannot read Rojo path {}: {error}", resolved.display())
                    }));
                }
            };
            let resolved = self.canonical(&resolved)?;
            if metadata.is_dir() {
                let mut dir = self.dir_node(name, &resolved)?;
                if let Some(dir) = &mut dir {
                    if let Some(project_class) = class_override {
                        if dir.class_name == "Folder" {
                            dir.class_name = project_class.to_owned();
                        } else {
                            return Err(format!(
                                "ClassName for Instance \"{name}\" was specified in both the project file (as \"{project_class}\") and by the filesystem (as \"{}\"); if $className and $path are both set, $path must refer to a Folder",
                                dir.class_name
                            ));
                        }
                    } else if dir.class_name == "Folder"
                        && let Some(inferred) = Self::infer_class_name(name, parent_class)
                    {
                        dir.class_name = inferred;
                    }
                    let extra = self.project_children(
                        node,
                        base_dir,
                        Some(dir.class_name.clone().as_str()),
                    )?;
                    dir.children.extend(extra);
                } else if let Some(project_class) = class_override {
                    // The directory has no script descendants on disk, but
                    // project children can still make it appear.
                    let children = self.project_children(node, base_dir, Some(project_class))?;
                    if !is_script_class(project_class) && children.is_empty() {
                        return Ok(None);
                    }
                    return Ok(Some(SourcemapNode {
                        name: name.to_owned(),
                        class_name: project_class.to_owned(),
                        file_paths: Vec::new(),
                        children,
                    }));
                }
                return Ok(dir);
            }
            if is_project_file(&resolved) {
                let extra = self.project_children(node, base_dir, None)?;
                return self.nested_project(name, &resolved, class_override, extra);
            }
            let mut file = self.file_node(name, &resolved, class_override)?;
            let extra = self.project_children(
                node,
                base_dir,
                file.as_ref().map(|f| f.class_name.clone()).as_deref(),
            )?;
            if let Some(file) = &mut file {
                file.children.extend(extra);
            }
            return Ok(file);
        }

        let class_name = match class_override
            .map(str::to_owned)
            .or_else(|| Self::infer_class_name(name, parent_class))
        {
            Some(class) => class,
            None => {
                return Err(format!(
                    "instance \"{name}\" is missing some required information: set $className, set $path, or use a known service (for example ReplicatedStorage)"
                ));
            }
        };
        let children = self.project_children(node, base_dir, Some(class_name.as_str()))?;
        if !is_script_class(&class_name) && children.is_empty() {
            return Ok(None);
        }
        Ok(Some(SourcemapNode {
            name: name.to_owned(),
            class_name,
            file_paths: Vec::new(),
            children,
        }))
    }

    fn project_children(
        &mut self,
        node: &serde_json::Map<String, Value>,
        base_dir: &Path,
        parent_class: Option<&str>,
    ) -> Result<Vec<SourcemapNode>, String> {
        let mut children = Vec::new();
        for (key, value) in node {
            if key.starts_with('$') {
                continue;
            }
            let object = value.as_object().ok_or_else(|| {
                format!("invalid Rojo project: instance `{key}` is not an object")
            })?;
            if let Some(child) = self.project_node(key, object, base_dir, parent_class)? {
                children.push(child);
            }
        }
        Ok(children)
    }

    fn nested_project(
        &mut self,
        name: &str,
        project_path: &Path,
        class_override: Option<&str>,
        extra: Vec<SourcemapNode>,
    ) -> Result<Option<SourcemapNode>, String> {
        if self.stack.contains(&project_path.to_path_buf()) {
            return Err(format!(
                "Rojo project refers to itself: {}",
                project_path.display()
            ));
        }
        let text = std::fs::read_to_string(project_path).map_err(|error| {
            format!(
                "cannot read Rojo project {}: {error}",
                project_path.display()
            )
        })?;
        let json = parse_jsonc(&text).map_err(|error| {
            format!(
                "invalid Rojo project JSON in {}: {error}",
                project_path.display()
            )
        })?;
        let object = json.as_object().ok_or_else(|| {
            format!(
                "invalid Rojo project {}: expected an object",
                project_path.display()
            )
        })?;
        let tree = object
            .get("tree")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                format!(
                    "invalid Rojo project {}: missing object `tree`",
                    project_path.display()
                )
            })?;
        let nested_dir = project_path.parent().unwrap_or(Path::new(".")).to_owned();
        let legacy = object
            .get("emitLegacyScripts")
            .and_then(Value::as_bool)
            .unwrap_or(self.legacy_scripts);
        let previous_legacy = self.legacy_scripts;
        self.legacy_scripts = legacy;
        self.stack.push(project_path.to_path_buf());
        let tree_class = tree
            .get("$className")
            .and_then(Value::as_str)
            .filter(|class| !class.is_empty())
            .map(str::to_owned);
        let result = if tree.contains_key("$path") {
            let mut node = tree.clone();
            let combined = class_override
                .map(str::to_owned)
                .or_else(|| tree_class.clone());
            if let Some(class) = combined {
                node.insert("$className".to_owned(), Value::String(class));
            }
            let built = self.project_node(name, &node, &nested_dir, None);
            built.map(|option| {
                option.map(|mut node| {
                    node.file_paths
                        .push(relative_path(self.out_base, project_path));
                    node.children.extend(extra.clone());
                    node
                })
            })
        } else {
            let class_name = class_override
                .map(str::to_owned)
                .or(tree_class)
                .unwrap_or_else(|| "Folder".to_owned());
            self.project_children(tree, &nested_dir, Some(class_name.as_str()))
                .map(|mut children| {
                    children.extend(extra.clone());
                    if !is_script_class(&class_name) && children.is_empty() {
                        None
                    } else {
                        Some(SourcemapNode {
                            name: name.to_owned(),
                            class_name,
                            file_paths: vec![relative_path(self.out_base, project_path)],
                            children,
                        })
                    }
                })
        };
        self.legacy_scripts = previous_legacy;
        self.stack.pop();
        result
    }

    fn file_node(
        &mut self,
        name: &str,
        path: &Path,
        class_override: Option<&str>,
    ) -> Result<Option<SourcemapNode>, String> {
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("invalid file name in Rojo path {}", path.display()))?;
        if file_name.ends_with(".model.json") {
            return self.model_node(name, path, class_override);
        }
        let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
        let class_from_extension = if matches!(extension, "lua" | "luau") {
            let stem = file_name
                .strip_suffix(".luau")
                .or_else(|| file_name.strip_suffix(".lua"))
                .unwrap_or(file_name);
            let (_, class) = self.script_class(stem);
            Some(class)
        } else if extension == "json" {
            Some("ModuleScript")
        } else {
            None
        };
        let Some(default_class) = class_from_extension else {
            return Ok(None);
        };
        if let Some(project_class) = class_override {
            return Err(Self::override_file_error(
                name,
                project_class,
                default_class,
                Path::new(""),
                path,
            ));
        }
        let mut file_paths = vec![relative_path(self.out_base, path)];
        if let Some(meta) = meta_path_for_file(path)
            && meta.is_file()
        {
            meta_class_name(&meta)?;
            file_paths.push(relative_path(self.out_base, &meta));
        }
        Ok(Some(SourcemapNode {
            name: name.to_owned(),
            class_name: default_class.to_owned(),
            file_paths,
            children: Vec::new(),
        }))
    }

    fn model_node(
        &mut self,
        name: &str,
        path: &Path,
        class_override: Option<&str>,
    ) -> Result<Option<SourcemapNode>, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read Rojo model {}: {error}", path.display()))?;
        let json = parse_jsonc(&text).map_err(|error| {
            format!(
                "File is not a valid JSON model: {}: {error}",
                path.display()
            )
        })?;
        let object = json.as_object().ok_or_else(|| {
            format!(
                "File is not a valid JSON model: {}: expected an object",
                path.display()
            )
        })?;
        let class_name = object
            .get("className")
            .and_then(Value::as_str)
            .filter(|class| !class.is_empty())
            .ok_or_else(|| {
                format!(
                    "File is not a valid JSON model: {}: missing field `className`",
                    path.display()
                )
            })?;
        if let Some(project_class) = class_override {
            return Err(Self::override_file_error(
                name,
                project_class,
                class_name,
                Path::new(""),
                path,
            ));
        }
        let mut children = Vec::new();
        if let Some(list) = object.get("children").and_then(Value::as_array) {
            for child in list {
                let child = child
                    .as_object()
                    .ok_or_else(|| format!("invalid child in Rojo model {}", path.display()))?;
                let child_name = child
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("missing child name in model {}", path.display()))?;
                let child_class =
                    child
                        .get("className")
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            format!("missing child className in model {}", path.display())
                        })?;
                let grandchildren = self.model_children(child, path)?;
                if !is_script_class(child_class) && grandchildren.is_empty() {
                    continue;
                }
                children.push(SourcemapNode {
                    name: child_name.to_owned(),
                    class_name: child_class.to_owned(),
                    file_paths: Vec::new(),
                    children: grandchildren,
                });
            }
        }
        if !is_script_class(class_name) && children.is_empty() {
            return Ok(None);
        }
        Ok(Some(SourcemapNode {
            name: name.to_owned(),
            class_name: class_name.to_owned(),
            file_paths: vec![relative_path(self.out_base, path)],
            children,
        }))
    }

    fn model_children(
        &mut self,
        object: &serde_json::Map<String, Value>,
        model_path: &Path,
    ) -> Result<Vec<SourcemapNode>, String> {
        let mut children = Vec::new();
        let Some(list) = object.get("children").and_then(Value::as_array) else {
            return Ok(children);
        };
        for child in list {
            let child = child
                .as_object()
                .ok_or_else(|| format!("invalid child in Rojo model {}", model_path.display()))?;
            let child_name = child
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("missing child name in model {}", model_path.display()))?;
            let child_class = child
                .get("className")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    format!("missing child className in model {}", model_path.display())
                })?;
            let grandchildren = self.model_children(child, model_path)?;
            if !is_script_class(child_class) && grandchildren.is_empty() {
                continue;
            }
            children.push(SourcemapNode {
                name: child_name.to_owned(),
                class_name: child_class.to_owned(),
                file_paths: Vec::new(),
                children: grandchildren,
            });
        }
        Ok(children)
    }

    fn dir_node(&mut self, name: &str, dir: &Path) -> Result<Option<SourcemapNode>, String> {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_err(|error| format!("cannot read Rojo path {}: {error}", dir.display()))?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        entries.sort_by(|a, b| {
            let a = a
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let b = b
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            a.cmp(&b)
        });

        let mut init_files: Vec<(u8, PathBuf, &'static str)> = Vec::new();
        let mut children: Vec<SourcemapNode> = Vec::new();
        for path in entries {
            let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if file_name == ".gitkeep" || file_name.ends_with(".meta.json") {
                continue;
            }
            if let Some((priority, class)) = init_info(file_name) {
                init_files.push((priority, path, class));
                continue;
            }
            let metadata = match std::fs::metadata(&path) {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };
            let child = if metadata.is_dir() {
                self.dir_node(file_name, &path)?
            } else if metadata.is_file() {
                if let Some(base) = file_name
                    .strip_suffix(".luau")
                    .or_else(|| file_name.strip_suffix(".lua"))
                {
                    let (instance_name, _) = self.script_class(base);
                    self.file_node(instance_name, &path, None)?
                } else if let Some(stem) = file_name.strip_suffix(".model.json") {
                    self.file_node(stem, &path, None)?
                } else if let Some(stem) = file_name.strip_suffix(".json") {
                    self.file_node(stem, &path, None)?
                } else {
                    self.file_node(file_name, &path, None)?
                }
            } else {
                None
            };
            if let Some(child) = child {
                children.push(child);
            }
        }
        init_files.sort_by_key(|(priority, _, _)| *priority);

        let init_meta = dir.join("init.meta.json");
        let meta_class = meta_class_name(&init_meta).map_err(|error| {
            error.replace("malformed .meta.json data", "malformed init.meta.json data")
        })?;
        let (class_name, file_paths) = if let Some((_, _, first_class)) = init_files.first() {
            if meta_class.is_some() {
                return Err(
                    "className in init.meta.json can only be specified if the affected directory would turn into a Folder instance."
                        .to_owned(),
                );
            }
            let has_base = init_files.iter().any(|(priority, _, _)| *priority <= 1);
            let has_server_or_plugin = init_files
                .iter()
                .any(|(priority, _, _)| *priority == 2 || *priority == 3 || *priority >= 6);
            let class = if has_base {
                "ModuleScript"
            } else if has_server_or_plugin {
                "Script"
            } else if self.legacy_scripts {
                "LocalScript"
            } else {
                "Script"
            };
            let _ = first_class;
            let mut paths: Vec<String> = init_files
                .iter()
                .map(|(_, path, _)| relative_path(self.out_base, path))
                .collect();
            if init_meta.is_file() {
                paths.push(relative_path(self.out_base, &init_meta));
            }
            (class.to_owned(), paths)
        } else {
            let class = meta_class.unwrap_or_else(|| "Folder".to_owned());
            let mut paths = Vec::new();
            if init_meta.is_file() {
                paths.push(relative_path(self.out_base, &init_meta));
            }
            (class, paths)
        };

        if !is_script_class(&class_name) && children.is_empty() {
            return Ok(None);
        }
        Ok(Some(SourcemapNode {
            name: name.to_owned(),
            class_name,
            file_paths,
            children,
        }))
    }
}

/// Build the sourcemap for the Rojo project file at `project_file`.
///
/// Paths are relative to the project file's folder and use `/` separators,
/// like Rojo's `sourcemap` command.
pub fn generate(project_file: &Path) -> Result<SourcemapNode, String> {
    let project_path = std::fs::canonicalize(project_file).map_err(|error| {
        format!(
            "cannot read Rojo project {}: {error}",
            project_file.display()
        )
    })?;
    let text = std::fs::read_to_string(&project_path).map_err(|error| {
        format!(
            "cannot read Rojo project {}: {error}",
            project_path.display()
        )
    })?;
    let json = parse_jsonc(&text).map_err(|error| format!("invalid Rojo project JSON: {error}"))?;
    let object = json
        .as_object()
        .ok_or_else(|| "invalid Rojo project: expected a JSON object".to_owned())?;
    let tree = object
        .get("tree")
        .and_then(Value::as_object)
        .ok_or_else(|| "invalid Rojo project: missing object `tree`".to_owned())?;
    let dir = project_path.parent().unwrap_or(Path::new(".")).to_owned();
    let legacy_scripts = object
        .get("emitLegacyScripts")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let name = project_name(&json, &project_path)?;
    let class_name = tree
        .get("$className")
        .and_then(Value::as_str)
        .unwrap_or("DataModel")
        .to_owned();
    let mut build = Build {
        out_base: &dir,
        legacy_scripts,
        stack: vec![project_path.clone()],
    };
    let children = build.project_children(tree, &dir, Some(class_name.as_str()))?;
    Ok(SourcemapNode {
        name,
        class_name,
        file_paths: vec![relative_path(&dir, &project_path)],
        children,
    })
}

/// Filesystem paths the project tree maps into the DataModel, each with the
/// node path it becomes: a `$path` directory maps to the node the directory
/// is placed at (for example `out/shared` -> `game/ReplicatedStorage/Shared`),
/// and a `$path` file maps to the node that file is placed at. Paths are
/// canonical when they exist; a `$path` directory that does not exist yet is
/// kept as written, joined to the project folder. Used to place generated
/// modules without reading them from disk.
pub fn node_paths(project_file: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    let project_path = std::fs::canonicalize(project_file).map_err(|error| {
        format!(
            "cannot read Rojo project {}: {error}",
            project_file.display()
        )
    })?;
    let mut out = Vec::new();
    let mut stack = vec![project_path.clone()];
    collect_node_paths(&project_path, "game", &mut out, &mut stack)?;
    Ok(out)
}

fn collect_node_paths(
    project_path: &Path,
    root_node: &str,
    out: &mut Vec<(PathBuf, String)>,
    stack: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let dir = project_path.parent().unwrap_or(Path::new(".")).to_owned();
    let text = std::fs::read_to_string(project_path).map_err(|error| {
        format!(
            "cannot read Rojo project {}: {error}",
            project_path.display()
        )
    })?;
    let json = parse_jsonc(&text).map_err(|error| format!("invalid Rojo project JSON: {error}"))?;
    let tree = json
        .get("tree")
        .and_then(Value::as_object)
        .ok_or_else(|| "invalid Rojo project: missing object `tree`".to_owned())?;
    walk_node_paths(tree, &dir, root_node, out, stack)?;
    Ok(())
}

fn walk_node_paths(
    tree: &serde_json::Map<String, Value>,
    dir: &Path,
    node_path: &str,
    out: &mut Vec<(PathBuf, String)>,
    stack: &mut Vec<PathBuf>,
) -> Result<(), String> {
    for (name, value) in tree {
        if name.starts_with('$') {
            continue;
        }
        let Some(object) = value.as_object() else {
            continue;
        };
        let child_path = format!("{node_path}/{name}");
        if let Some(path_text) = object.get("$path").and_then(Value::as_str) {
            let resolved = dir.join(path_text);
            let nested_project =
                path_text.ends_with(".project.json") || path_text.ends_with(".project.jsonc");
            if nested_project {
                let canonical = std::fs::canonicalize(&resolved).unwrap_or(resolved);
                if !stack.contains(&canonical) && stack.len() < 32 {
                    stack.push(canonical.clone());
                    collect_node_paths(&canonical, &child_path, out, stack)?;
                    stack.pop();
                }
            } else {
                let exists = resolved.is_file() || resolved.is_dir();
                let canonical = if exists {
                    std::fs::canonicalize(&resolved).unwrap_or(resolved)
                } else {
                    resolved
                };
                let is_file =
                    canonical.is_file() || (canonical.extension().is_some() && !canonical.is_dir());
                if is_file || canonical.is_dir() || canonical.extension().is_none() {
                    out.push((canonical, child_path.clone()));
                }
            }
        }
        walk_node_paths(object, dir, &child_path, out, stack)?;
    }
    Ok(())
}

/// Build the sourcemap and serialize it the way Rojo writes it (compact JSON;
/// `null` when the project has no scripts).
pub fn generate_json(project_file: &Path) -> Result<String, String> {
    let node = generate(project_file)?;
    if !is_script_class(&node.class_name) && node.children.is_empty() {
        return Ok("null".to_owned());
    }
    serde_json::to_string(&node).map_err(|error| format!("cannot serialize sourcemap: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn temp_project() -> Temp {
        let root = std::env::temp_dir().join(format!(
            "mint-rojo-sourcemap-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Temp(root)
    }

    fn write(root: &Path, name: &str, text: &str) {
        let path = root.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn node_paths_map_output_directories_without_files_on_disk() {
        let root = Temp(std::env::temp_dir().join(format!(
            "mint-node-paths-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )));
        std::fs::create_dir_all(&root.0).unwrap();
        let project = root.0.join("default.project.json");
        std::fs::write(
            &project,
            r#"{"name":"L","tree":{"$className":"DataModel","ReplicatedStorage":{"Shared":{"$path":"out/shared"}},"ServerScriptService":{"Main":{"$path":"out/server/Main.luau"}}}}"#,
        )
        .unwrap();
        let paths = node_paths(&project).unwrap();
        let shared = root.0.join("out/shared");
        let main = root.0.join("out/server/Main.luau");
        assert!(
            paths.contains(&(shared, "game/ReplicatedStorage/Shared".to_owned())),
            "{paths:?}"
        );
        assert!(
            paths.contains(&(main, "game/ServerScriptService/Main".to_owned())),
            "{paths:?}"
        );
    }

    #[test]
    fn builds_the_rojo_shape_for_directories_scripts_and_services() {
        let root = temp_project();
        write(
            &root.0,
            "default.project.json",
            r#"{
              "name": "Probe",
              "tree": {
                "$className": "DataModel",
                "ReplicatedStorage": { "Mapped": { "$path": "out/shared" } },
                "ServerScriptService": { "$path": "out/server" },
                "StarterPlayer": { "StarterPlayerScripts": { "$path": "out/client" } },
                "Workspace": { "$properties": { "FilteringEnabled": true } }
              }
            }"#,
        );
        write(&root.0, "out/shared/A.luau", "return {}\n");
        write(&root.0, "out/shared/B.server.luau", "print(1)\n");
        write(&root.0, "out/shared/C.client.luau", "print(2)\n");
        write(&root.0, "out/shared/data.json", "{}\n");
        write(&root.0, "out/shared/.dot.luau", "return {}\n");
        write(&root.0, "out/shared/note.txt", "ignored\n");
        write(&root.0, "out/shared/sub/init.luau", "return {}\n");
        write(&root.0, "out/shared/sub/Child.luau", "return {}\n");
        write(&root.0, "out/server/S.luau", "return {}\n");
        write(&root.0, "out/client/Main.client.luau", "print(3)\n");

        let map = generate(&root.0.join("default.project.json")).unwrap();
        let value = serde_json::to_value(&map).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "name": "Probe",
                "className": "DataModel",
                "filePaths": ["default.project.json"],
                "children": [
                    {
                        "name": "ReplicatedStorage",
                        "className": "ReplicatedStorage",
                        "children": [{
                            "name": "Mapped",
                            "className": "Folder",
                            "children": [
                                {"name": ".dot", "className": "ModuleScript", "filePaths": ["out/shared/.dot.luau"]},
                                {"name": "A", "className": "ModuleScript", "filePaths": ["out/shared/A.luau"]},
                                {"name": "B", "className": "Script", "filePaths": ["out/shared/B.server.luau"]},
                                {"name": "C", "className": "LocalScript", "filePaths": ["out/shared/C.client.luau"]},
                                {"name": "data", "className": "ModuleScript", "filePaths": ["out/shared/data.json"]},
                                {"name": "sub", "className": "ModuleScript", "filePaths": ["out/shared/sub/init.luau"], "children": [
                                    {"name": "Child", "className": "ModuleScript", "filePaths": ["out/shared/sub/Child.luau"]}
                                ]}
                            ]
                        }]
                    },
                    {
                        "name": "ServerScriptService",
                        "className": "ServerScriptService",
                        "children": [
                            {"name": "S", "className": "ModuleScript", "filePaths": ["out/server/S.luau"]}
                        ]
                    },
                    {
                        "name": "StarterPlayer",
                        "className": "StarterPlayer",
                        "children": [{
                            "name": "StarterPlayerScripts",
                            "className": "StarterPlayerScripts",
                            "children": [
                                {"name": "Main", "className": "LocalScript", "filePaths": ["out/client/Main.client.luau"]}
                            ]
                        }]
                    }
                ]
            })
        );
    }

    #[test]
    fn emit_legacy_scripts_false_makes_client_scripts_plain_scripts() {
        let root = temp_project();
        write(
            &root.0,
            "default.project.json",
            r#"{"name":"Legacy","emitLegacyScripts":false,"tree":{"$className":"DataModel","ServerScriptService":{"$path":"out"}}}"#,
        );
        write(&root.0, "out/Main.client.luau", "print(1)\n");
        write(&root.0, "out/init.client.luau", "print(1)\n");
        let map = generate(&root.0.join("default.project.json")).unwrap();
        let server = &map.children[0];
        assert_eq!(server.class_name, "Script");
        let main = &server.children[0];
        assert_eq!(main.class_name, "Script");
        assert_eq!(main.file_paths, vec!["out/Main.client.luau"]);
    }

    #[test]
    fn a_missing_path_is_an_error() {
        let root = temp_project();
        write(
            &root.0,
            "default.project.json",
            r#"{"name":"Bad","tree":{"$className":"DataModel","ReplicatedStorage":{"X":{"$path":"nope"}}}}"#,
        );
        let error = generate(&root.0.join("default.project.json")).unwrap_err();
        assert!(
            error.contains("could not be turned into an instance"),
            "{error}"
        );
    }

    #[test]
    fn nested_projects_are_expanded_relative_to_their_own_folder() {
        let root = temp_project();
        write(
            &root.0,
            "default.project.json",
            r#"{"name":"Outer","tree":{"$className":"DataModel","ReplicatedStorage":{"Nested":{"$path":"sub/nested.project.json"}}}}"#,
        );
        write(
            &root.0,
            "sub/nested.project.json",
            r#"{"name":"Inner","tree":{"$className":"Folder","Mapped":{"$path":"scripts"}}}"#,
        );
        write(&root.0, "sub/scripts/Hello.luau", "return {}\n");
        let map = generate(&root.0.join("default.project.json")).unwrap();
        let nested = &map.children[0].children[0];
        assert_eq!(nested.name, "Nested");
        assert_eq!(nested.class_name, "Folder");
        assert_eq!(nested.file_paths, vec!["sub/nested.project.json"]);
        let mapped = &nested.children[0];
        assert_eq!(mapped.name, "Mapped");
        let hello = &mapped.children[0];
        assert_eq!(hello.file_paths, vec!["sub/scripts/Hello.luau"]);
    }

    #[test]
    fn jsonc_projects_and_trailing_commas_are_accepted() {
        let root = temp_project();
        write(
            &root.0,
            "default.project.jsonc",
            r#"// comment
            {
              "name": "http://example.test/*not a comment*/",
              "tree": {
                /* block */
                "$className": "DataModel",
                "ReplicatedStorage": { "$path": "out" },
              },
            }"#,
        );
        write(&root.0, "out/A.luau", "return {}\n");
        let map = generate(&root.0.join("default.project.jsonc")).unwrap();
        assert_eq!(map.name, "http://example.test/*not a comment*/");
        assert_eq!(map.children[0].children[0].file_paths, vec!["out/A.luau"]);
    }

    #[test]
    fn all_init_scripts_are_listed_in_rojo_order() {
        let root = temp_project();
        write(
            &root.0,
            "default.project.json",
            r#"{"name":"P","tree":{"$className":"DataModel","ReplicatedStorage":{"$path":"out"}}}"#,
        );
        write(&root.0, "out/init.lua", "return {}\n");
        write(&root.0, "out/init.luau", "return {}\n");
        write(&root.0, "out/init.server.lua", "print(1)\n");
        write(&root.0, "out/init.server.luau", "print(1)\n");
        write(&root.0, "out/init.client.lua", "print(1)\n");
        write(&root.0, "out/init.client.luau", "print(1)\n");
        write(&root.0, "out/init.meta.json", r#"{"properties":{}}"#);
        let map = generate(&root.0.join("default.project.json")).unwrap();
        let node = &map.children[0];
        assert_eq!(node.class_name, "ModuleScript");
        assert_eq!(
            node.file_paths,
            vec![
                "out/init.lua",
                "out/init.luau",
                "out/init.server.lua",
                "out/init.server.luau",
                "out/init.client.lua",
                "out/init.client.luau",
                "out/init.meta.json"
            ]
        );
        let root2 = temp_project();
        write(
            &root2.0,
            "default.project.json",
            r#"{"name":"P","tree":{"$className":"DataModel","ReplicatedStorage":{"$path":"out"}}}"#,
        );
        write(&root2.0, "out/init.server.luau", "print(1)\n");
        write(&root2.0, "out/init.client.luau", "print(1)\n");
        let map = generate(&root2.0.join("default.project.json")).unwrap();
        let node = &map.children[0];
        assert_eq!(node.class_name, "Script");
        assert_eq!(
            node.file_paths,
            vec!["out/init.server.luau", "out/init.client.luau"]
        );
    }

    #[test]
    fn init_meta_class_is_applied_or_rejected_like_rojo() {
        let root = temp_project();
        write(
            &root.0,
            "default.project.json",
            r#"{"name":"P","tree":{"$className":"DataModel","ReplicatedStorage":{"$path":"out"}}}"#,
        );
        write(&root.0, "out/init.luau", "return {}\n");
        write(&root.0, "out/init.meta.json", r#"{"className":"Script"}"#);
        let error = generate(&root.0.join("default.project.json")).unwrap_err();
        assert!(error.contains("className in init.meta.json"), "{error}");
        let root2 = temp_project();
        write(
            &root2.0,
            "default.project.json",
            r#"{"name":"P","tree":{"$className":"DataModel","ReplicatedStorage":{"$path":"out"}}}"#,
        );
        write(&root2.0, "out/init.meta.json", r#"{"className":"Script"}"#);
        write(&root2.0, "out/A.luau", "return {}\n");
        let map = generate(&root2.0.join("default.project.json")).unwrap();
        let node = &map.children[0];
        assert_eq!(node.class_name, "Script");
        assert_eq!(node.file_paths, vec!["out/init.meta.json"]);
    }

    #[test]
    fn script_meta_files_use_the_instance_stem_and_are_validated() {
        let root = temp_project();
        write(
            &root.0,
            "default.project.json",
            r#"{"name":"P","tree":{"$className":"DataModel","ReplicatedStorage":{"$path":"out"}}}"#,
        );
        write(&root.0, "out/A.server.luau", "print(1)\n");
        write(&root.0, "out/A.meta.json", r#"{"properties":{}}"#);
        let map = generate(&root.0.join("default.project.json")).unwrap();
        assert_eq!(
            map.children[0].children[0].file_paths,
            vec!["out/A.server.luau", "out/A.meta.json"]
        );
        write(&root.0, "out/A.meta.json", "{bad");
        assert!(generate(&root.0.join("default.project.json")).is_err());
    }

    #[test]
    fn a_file_path_with_a_class_override_is_an_error() {
        let root = temp_project();
        write(
            &root.0,
            "default.project.json",
            r#"{"name":"P","tree":{"$className":"DataModel","ReplicatedStorage":{"A":{"$path":"out/A.luau","$className":"ModuleScript"}}}}"#,
        );
        write(&root.0, "out/A.luau", "return {}\n");
        let error = generate(&root.0.join("default.project.json")).unwrap_err();
        assert!(error.contains("specified in both"), "{error}");
    }

    #[test]
    fn duplicate_names_and_project_extras_follow_rojo_order() {
        let root = temp_project();
        write(
            &root.0,
            "default.project.json",
            r#"{"name":"P","tree":{"$className":"DataModel","ReplicatedStorage":{"$path":"out","B":{"$className":"Script"},"A":{"$className":"Script"}}}}"#,
        );
        write(&root.0, "out/A-b.luau", "return {}\n");
        write(&root.0, "out/A.luau", "return {}\n");
        write(&root.0, "out/C.luau", "return {}\n");
        let map = generate(&root.0.join("default.project.json")).unwrap();
        let children = &map.children[0].children;
        let names: Vec<&str> = children.iter().map(|node| node.name.as_str()).collect();
        assert_eq!(names, vec!["A-b", "A", "C", "A", "B"]);
    }

    #[test]
    fn models_keep_only_script_subtrees() {
        let root = temp_project();
        write(
            &root.0,
            "default.project.json",
            r#"{"name":"P","tree":{"$className":"DataModel","ReplicatedStorage":{"$path":"out"}}}"#,
        );
        write(
            &root.0,
            "out/M.model.json",
            r#"{"className":"Model","children":[{"name":"Part","className":"Part","properties":{},"children":[]},{"name":"F","className":"Folder","properties":{},"children":[{"name":"S","className":"LocalScript","properties":{},"children":[]}]}]}"#,
        );
        let map = generate(&root.0.join("default.project.json")).unwrap();
        let model = &map.children[0].children[0];
        assert_eq!(model.name, "M");
        assert_eq!(model.class_name, "Model");
        assert_eq!(model.file_paths, vec!["out/M.model.json"]);
        assert_eq!(model.children.len(), 1);
        assert_eq!(model.children[0].name, "F");
        assert_eq!(model.children[0].children[0].name, "S");
    }

    #[test]
    fn an_empty_project_serializes_to_null() {
        let root = temp_project();
        write(
            &root.0,
            "default.project.json",
            r#"{"name":"P","tree":{"$className":"DataModel","ReplicatedStorage":{"$path":"out"}}}"#,
        );
        write(&root.0, "out/note.txt", "not a script\n");
        assert_eq!(
            generate_json(&root.0.join("default.project.json")).unwrap(),
            "null"
        );
    }

    #[test]
    fn a_service_with_a_missing_path_falls_back_to_its_inferred_class() {
        let root = temp_project();
        write(
            &root.0,
            "default.project.json",
            r#"{"name":"P","tree":{"$className":"DataModel","ReplicatedStorage":{"$path":"missing","Child":{"$className":"Script"}}}}"#,
        );
        let map = generate(&root.0.join("default.project.json")).unwrap();
        let service = &map.children[0];
        assert_eq!(service.class_name, "ReplicatedStorage");
        assert_eq!(service.children[0].name, "Child");
    }

    #[test]
    fn nested_project_tree_path_maps_a_directory_or_file() {
        let root = temp_project();
        write(
            &root.0,
            "default.project.json",
            r#"{"name":"P","tree":{"$className":"DataModel","ReplicatedStorage":{"N":{"$path":"sub/n.project.json"}}}}"#,
        );
        write(
            &root.0,
            "sub/n.project.json",
            r#"{"tree":{"$path":"data","Extra":{"$className":"Folder","S":{"$className":"Script"}}}}"#,
        );
        write(&root.0, "sub/data/init.luau", "return {}\n");
        write(&root.0, "sub/data/B.luau", "return {}\n");
        let map = generate(&root.0.join("default.project.json")).unwrap();
        let node = &map.children[0].children[0];
        assert_eq!(node.name, "N");
        assert_eq!(node.class_name, "ModuleScript");
        assert_eq!(
            node.file_paths,
            vec!["sub/data/init.luau", "sub/n.project.json"]
        );
        let names: Vec<&str> = node.children.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, vec!["B", "Extra"]);
    }

    #[test]
    #[ignore = "compares with the installed rojo on built examples"]
    fn matches_rojo_sourcemap_on_built_examples() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        for example in [
            "arena", "basic", "combat", "explain", "shop", "plugin", "packages",
        ] {
            let project = root.join(example).join("default.project.json");
            if !project.is_file() || !root.join(example).join("out").is_dir() {
                continue;
            }
            let ours: Value = serde_json::from_str(&generate_json(&project).unwrap()).unwrap();
            let output = std::process::Command::new("rojo")
                .args(["sourcemap", project.to_str().unwrap()])
                .output()
                .expect("run rojo");
            assert!(output.status.success(), "rojo failed for {example}");
            let theirs: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(ours, theirs, "sourcemap differs for {example}");
        }
    }
}
