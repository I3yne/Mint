//! A Rojo-compatible sourcemap built inside Mint, without running `rojo`.
//!
//! The JSON shape and resolution rules follow Rojo 7.7.1's `rojo sourcemap`
//! output so that `luau-lsp` can resolve `require` paths from it: the same
//! `name`/`className`/`filePaths`/`children` nodes, `$path` directory and
//! file mappings, `init` scripts, `.server`/`.client` script classes,
//! `emitLegacyScripts`, nested project files, and the script-only filter.
//!
//! Rojo itself is MPL-2.0. This module is an independent implementation
//! written for Mint after observing Rojo's output; no Rojo source code is
//! copied. See `THIRD_PARTY_NOTICES.md`.
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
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
            let resolved = self.canonical(&base_dir.join(path_text))?;
            let metadata = std::fs::metadata(&resolved).map_err(|error| error.to_string())?;
            if metadata.is_dir() {
                let mut dir = self.dir_node(name, &resolved, None, BTreeMap::new())?;
                if let Some(dir) = &mut dir {
                    if let Some(project_class) = class_override {
                        if dir.class_name == "Folder" {
                            dir.class_name = project_class.to_owned();
                        } else if dir.class_name != project_class {
                            return Err(format!(
                                "className for instance \"{name}\" was set in the project file ({project_class}) and by the filesystem ({}); if $className and $path are both set, $path must refer to a Folder",
                                dir.class_name
                            ));
                        }
                    } else if dir.class_name == "Folder"
                        && let Some(inferred) = Self::infer_class_name(name, parent_class)
                    {
                        dir.class_name = inferred;
                    }
                }
                let extra = self.project_children(
                    node,
                    base_dir,
                    dir.as_ref().map(|d| d.class_name.as_str()),
                )?;
                if let Some(dir) = &mut dir {
                    let mut children: BTreeMap<String, SourcemapNode> = dir
                        .children
                        .drain(..)
                        .map(|child| (child.name.clone(), child))
                        .collect();
                    for (key, child) in extra {
                        children.insert(key, child);
                    }
                    dir.children = children.into_values().collect();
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
                file.as_ref().map(|f| f.class_name.as_str()),
            )?;
            if let Some(file) = &mut file {
                file.children.extend(extra.into_values());
                file.children.sort_by(|a, b| a.name.cmp(&b.name));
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
        let extra = self.project_children(node, base_dir, Some(class_name.as_str()))?;
        let mut children: Vec<SourcemapNode> = extra.into_values().collect();
        children.sort_by(|a, b| a.name.cmp(&b.name));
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
    ) -> Result<BTreeMap<String, SourcemapNode>, String> {
        let mut children = BTreeMap::new();
        for (key, value) in node {
            if key.starts_with('$') {
                continue;
            }
            let object = value.as_object().ok_or_else(|| {
                format!("invalid Rojo project: instance `{key}` is not an object")
            })?;
            if let Some(child) = self.project_node(key, object, base_dir, parent_class)? {
                children.insert(key.clone(), child);
            }
        }
        Ok(children)
    }

    fn nested_project(
        &mut self,
        name: &str,
        project_path: &Path,
        class_override: Option<&str>,
        extra: BTreeMap<String, SourcemapNode>,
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
        let json: Value = serde_json::from_str(&text).map_err(|error| {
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
        let class_name = class_override
            .map(str::to_owned)
            .or_else(|| {
                tree.get("$className")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "Folder".to_owned());
        self.stack.push(project_path.to_path_buf());
        let previous_legacy = self.legacy_scripts;
        self.legacy_scripts = legacy;
        let result = self.project_children(tree, &nested_dir, Some(class_name.as_str()));
        self.legacy_scripts = previous_legacy;
        self.stack.pop();
        let mut children = result?;
        for (key, child) in extra {
            children.insert(key, child);
        }
        let children: Vec<SourcemapNode> = children.into_values().collect();
        if !is_script_class(&class_name) && children.is_empty() {
            return Ok(None);
        }
        Ok(Some(SourcemapNode {
            name: name.to_owned(),
            class_name,
            file_paths: vec![relative_path(self.out_base, project_path)],
            children,
        }))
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
        let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
        let class_from_extension = if matches!(extension, "lua" | "luau") {
            let stem = file_name
                .strip_suffix(".luau")
                .or_else(|| file_name.strip_suffix(".lua"))
                .unwrap_or(file_name);
            let (_, class) = self.script_class(stem);
            Some(class)
        } else if extension == "json" && !file_name.ends_with(".model.json") {
            Some("ModuleScript")
        } else {
            None
        };
        let Some(default_class) = class_from_extension else {
            return Ok(None);
        };
        let class_name = class_override.unwrap_or(default_class).to_owned();
        let mut file_paths = vec![relative_path(self.out_base, path)];
        if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
            let meta = path.with_file_name(format!("{stem}.meta.json"));
            if meta.is_file() {
                file_paths.push(relative_path(self.out_base, &meta));
            }
        }
        if !is_script_class(&class_name) {
            return Ok(None);
        }
        Ok(Some(SourcemapNode {
            name: name.to_owned(),
            class_name,
            file_paths,
            children: Vec::new(),
        }))
    }

    fn dir_node(
        &mut self,
        name: &str,
        dir: &Path,
        class_override: Option<&str>,
        extra: BTreeMap<String, SourcemapNode>,
    ) -> Result<Option<SourcemapNode>, String> {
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

        let mut init: Option<(PathBuf, &'static str)> = None;
        let mut children: BTreeMap<String, SourcemapNode> = BTreeMap::new();
        for path in entries {
            let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if let Some(class) = init_class(file_name) {
                if init.is_none() {
                    init = Some((path, class));
                }
                continue;
            }
            if file_name == ".gitkeep" || file_name.ends_with(".meta.json") {
                continue;
            }
            let metadata = match std::fs::metadata(&path) {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };
            let child = if metadata.is_dir() {
                self.dir_node(file_name, &path, None, BTreeMap::new())?
            } else if metadata.is_file() {
                if let Some(base) = file_name
                    .strip_suffix(".luau")
                    .or_else(|| file_name.strip_suffix(".lua"))
                {
                    let (instance_name, _) = self.script_class(base);
                    self.file_node(instance_name, &path, None)?
                } else if let Some(stem) = file_name.strip_suffix(".json") {
                    self.file_node(stem, &path, None)?
                } else {
                    self.file_node(file_name, &path, None)?
                }
            } else {
                None
            };
            if let Some(child) = child
                && children.insert(child.name.clone(), child).is_some()
            {
                return Err(format!(
                    "duplicate instance name \"{}\" in {}",
                    file_name,
                    dir.display()
                ));
            }
        }
        for (key, child) in extra {
            children.insert(key, child);
        }

        let (class_name, file_paths) = if let Some((init_path, mut class)) = init {
            if class == "LocalScript" && !self.legacy_scripts {
                class = "Script";
            }
            let mut paths = vec![relative_path(self.out_base, &init_path)];
            let meta = dir.join("init.meta.json");
            if meta.is_file() {
                paths.push(relative_path(self.out_base, &meta));
            }
            (class_override.unwrap_or(class).to_owned(), paths)
        } else {
            (class_override.unwrap_or("Folder").to_owned(), Vec::new())
        };
        let children: Vec<SourcemapNode> = children.into_values().collect();
        if !is_script_class(&class_name) && children.is_empty() && file_paths.is_empty() {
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

fn init_class(file_name: &str) -> Option<&'static str> {
    match file_name {
        "init.luau" | "init.lua" => Some("ModuleScript"),
        "init.server.luau" | "init.server.lua" => Some("Script"),
        "init.client.luau" | "init.client.lua" => Some("LocalScript"),
        "init.plugin.luau" | "init.plugin.lua" => Some("Script"),
        _ => None,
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
    let json: Value = serde_json::from_str(&text)
        .map_err(|error| format!("invalid Rojo project JSON: {error}"))?;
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
    let children_map = build.project_children(tree, &dir, Some(class_name.as_str()))?;
    let children: Vec<SourcemapNode> = children_map.into_values().collect();
    Ok(SourcemapNode {
        name,
        class_name,
        file_paths: vec![relative_path(&dir, &project_path)],
        children,
    })
}

/// Build the sourcemap and serialize it the way Rojo writes it (compact JSON).
pub fn generate_json(project_file: &Path) -> Result<String, String> {
    let node = generate(project_file)?;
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
        let map = generate(&root.0.join("default.project.json")).unwrap();
        let server = &map.children[0];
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
            let ours = serde_json::to_value(generate(&project).unwrap()).unwrap();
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
