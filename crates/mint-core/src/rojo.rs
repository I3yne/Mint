//! Resolve generated filesystem modules through the configured Rojo project.
use crate::invariant::Invariant;
use crate::{
    config::{Side, valid_identifier},
    diagnostics::{Diagnostic, Diagnostics, Result, Span},
};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
struct Mapping {
    path: PathBuf,
    instance: Vec<String>,
}
#[derive(Clone, Debug)]
pub struct RojoMap {
    mappings: Vec<Mapping>,
    project: PathBuf,
}

use crate::paths::normalize;
fn invalid(project: &Path, message: impl Into<String>) -> Diagnostics {
    Diagnostic::error(
        "MINT0602",
        project,
        "",
        Span::new("", 0, 0),
        message,
        "map each output side in the configured Rojo project",
    )
    .into()
}

impl RojoMap {
    /// The `MINT0602` for a file no mapping covers. A file under a known
    /// package folder has an exact remedy: the JSON snippet for that folder
    /// in the configured Rojo project (never written silently). For
    /// `Packages` and `ManualPackages` the help also names the command that
    /// offers to write the mapping; for `ServerPackages` and `DevPackages`
    /// the snippet is read-only help — Mint does not offer to write it and
    /// does not create these folders.
    fn not_mapped(&self, output: &Path) -> Diagnostics {
        let message = format!(
            "{} is not mapped by the Rojo project",
            crate::paths::display_path(output)
        );
        if let Some((folder, folder_path)) = crate::packages::wally::folder_in_path(output) {
            let facts = crate::packages::wally::folder_facts(folder);
            let project_dir = self.project.parent().unwrap_or(Path::new("."));
            let rel = crate::packages::wally::relative_path(
                &normalize(project_dir),
                &normalize(&folder_path),
            );
            let parent = facts
                .map(|facts| facts.parent)
                .unwrap_or("ReplicatedStorage");
            let dev = facts.map(|facts| facts.dev).unwrap_or(false);
            let offered = facts.map(|facts| facts.offered).unwrap_or(false);
            let gap = crate::packages::wally::WallyGap {
                folder,
                parent,
                rel_path: rel,
                project: self.project.clone(),
                dev,
                offered,
            };
            let mut help = format!(
                "add {} under \"{}\" in {} to map the {} folder",
                gap.snippet(),
                parent,
                crate::paths::display_path(&self.project),
                folder
            );
            if offered {
                help.push_str("; `mint packages sync` offers to write the mapping");
            } else {
                help.push_str(
                    "; Mint does not offer to write it and does not create the folder — add it by hand",
                );
            }
            if dev {
                help.push_str(" (dev packages are tooling; place it where you use them)");
            }
            return Diagnostic::error(
                "MINT0602",
                &self.project,
                "",
                Span::new("", 0, 0),
                message,
                help,
            )
            .into();
        }
        invalid(&self.project, message)
    }
}
impl RojoMap {
    pub fn load(project: &Path) -> Result<Self> {
        let text = crate::paths::read_text(project)
            .map_err(|e| invalid(project, format!("cannot read Rojo project: {e}")))?;
        let json: serde_json::Value = serde_json::from_str(&text)
            .map_err(|e| invalid(project, format!("invalid Rojo project JSON: {e}")))?;
        let tree = json
            .get("tree")
            .and_then(|v| v.as_object())
            .ok_or_else(|| invalid(project, "Rojo project must contain an object tree"))?;
        let root = project.parent().unwrap_or(Path::new("."));
        let mut mappings = Vec::new();
        fn visit(
            node: &serde_json::Map<String, serde_json::Value>,
            root: &Path,
            instance: &mut Vec<String>,
            mappings: &mut Vec<Mapping>,
        ) {
            if let Some(path) = node.get("$path").and_then(|v| v.as_str()) {
                mappings.push(Mapping {
                    path: normalize(&root.join(path)),
                    instance: instance.clone(),
                });
            }
            for (name, value) in node {
                if !name.starts_with('$')
                    && let Some(child) = value.as_object()
                {
                    instance.push(name.clone());
                    visit(child, root, instance, mappings);
                    instance.pop();
                }
            }
        }
        visit(tree, root, &mut Vec::new(), &mut mappings);
        Ok(Self {
            mappings,
            project: project.to_owned(),
        })
    }
    fn instance_path(&self, output: &Path) -> Result<Vec<String>> {
        let output = normalize(output);
        let candidates: Vec<_> = self
            .mappings
            .iter()
            .filter_map(|mapping| {
                output
                    .strip_prefix(&mapping.path)
                    .ok()
                    .map(|rel| (mapping, rel))
            })
            .collect();
        let Some(length) = candidates
            .iter()
            .map(|(mapping, _)| mapping.path.components().count())
            .max()
        else {
            return Err(self.not_mapped(&output));
        };
        let nearest: Vec<_> = candidates
            .into_iter()
            .filter(|(mapping, _)| mapping.path.components().count() == length)
            .collect();
        if nearest.len() != 1 {
            return Err(invalid(
                &self.project,
                format!(
                    "{} has ambiguous Rojo mappings",
                    crate::paths::display_path(&output)
                ),
            ));
        }
        let (mapping, relative) = nearest[0];
        let mut instance = mapping.instance.clone();
        instance.extend(
            relative
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned()),
        );
        if mapping.path == output {
            // A project may map an individual file; its virtual node already names it.
        } else if matches!(
            instance.last().map(String::as_str),
            Some("init.luau" | "init.lua")
        ) {
            // Rojo collapses `<dir>/init.luau` onto `<dir>` itself as a ModuleScript.
            instance.pop();
        } else if let Some(last) = instance.last_mut()
            && let Some(stem) = last
                .strip_suffix(".luau")
                .or_else(|| last.strip_suffix(".lua"))
        {
            *last = stem.to_owned();
        }
        if instance.len() < 2 {
            return Err(invalid(
                &self.project,
                "mapped module must be under a DataModel service",
            ));
        }
        Ok(instance)
    }
    /// Return the first child of ReplicatedStorage that the generated output is
    /// mapped through, if any. The client bootstrap waits for exactly this
    /// instance before requiring shared modules (bounded by a timeout so a
    /// missing root warns instead of suspending forever). Mappings that place
    /// output directly in ReplicatedStorage return `None`: the service itself
    /// already exists, so no wait is needed.
    pub fn replicated_storage_child_for(&self, output: &Path) -> Option<String> {
        let instance = self.instance_path(output).ok()?;
        // `instance_path` guarantees at least [service, child]; the second
        // segment is the direct child of ReplicatedStorage that output lives in.
        (instance.first().map(String::as_str) == Some("ReplicatedStorage"))
            .then(|| instance.get(1).cloned())
            .flatten()
    }

    pub fn module_require(
        &self,
        from: &Path,
        to: &Path,
        from_side: &Side,
        to_side: &Side,
        wait: bool,
    ) -> Result<String> {
        let from = self.instance_path(from)?;
        let to = self.instance_path(to)?;
        let wait = wait && *from_side == Side::Client && *to_side == Side::Shared;
        let mut expr = if from[0] == to[0] && !wait {
            if to.len() > from.len() && to.starts_with(&from) {
                let mut s = "script".to_owned();
                for part in &to[from.len()..] {
                    access(&mut s, part);
                }
                s
            } else if from == to {
                "script".to_owned()
            } else {
                let dir = &from[..from.len() - 1];
                let common = dir.iter().zip(&to).take_while(|(a, b)| a == b).count();
                let mut s = "script.Parent".to_owned();
                for _ in common..dir.len() {
                    s.push_str(".Parent");
                }
                for part in &to[common..] {
                    access(&mut s, part);
                }
                s
            }
        } else {
            let mut s = format!(
                "game:GetService({})",
                serde_json::to_string(&to[0]).invariant("a string always serializes to JSON")
            );
            for part in &to[1..] {
                if wait {
                    s.push_str(&format!(
                        ":WaitForChild({})",
                        serde_json::to_string(part).invariant("a string always serializes to JSON")
                    ));
                } else {
                    access(&mut s, part);
                }
            }
            s
        };
        if wait {
            expr.push_str(" :: ModuleScript");
        }
        Ok(format!("require({expr})"))
    }
}
fn access(expr: &mut String, part: &str) {
    if valid_identifier(part)
        && !matches!(
            part,
            "and"
                | "break"
                | "do"
                | "else"
                | "elseif"
                | "end"
                | "false"
                | "for"
                | "function"
                | "if"
                | "in"
                | "local"
                | "nil"
                | "not"
                | "or"
                | "repeat"
                | "return"
                | "then"
                | "true"
                | "until"
                | "while"
        )
    {
        expr.push('.');
        expr.push_str(part);
    } else {
        expr.push_str(&format!(
            "[{}]",
            serde_json::to_string(part).invariant("a string always serializes to JSON")
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn map() -> RojoMap {
        RojoMap {
            project: "/p/default.project.json".into(),
            mappings: vec![
                Mapping {
                    path: "/p/out/shared".into(),
                    instance: vec!["ReplicatedStorage".into(), "Shared".into()],
                },
                Mapping {
                    path: "/p/out/server".into(),
                    instance: vec!["ServerScriptService".into(), "Server".into()],
                },
                Mapping {
                    path: "/p/out/client".into(),
                    instance: vec![
                        "StarterPlayer".into(),
                        "StarterPlayerScripts".into(),
                        "Client".into(),
                    ],
                },
            ],
        }
    }
    #[test]
    fn resolves_same_and_cross_root_paths() {
        let m = map();
        assert_eq!(
            m.module_require(
                Path::new("/p/out/shared/combat/A.luau"),
                Path::new("/p/out/shared/util/B.luau"),
                &Side::Shared,
                &Side::Shared,
                false
            )
            .unwrap(),
            "require(script.Parent.Parent.util.B)"
        );
        assert_eq!(
            m.module_require(
                Path::new("/p/out/server/A.luau"),
                Path::new("/p/out/shared/util/B.luau"),
                &Side::Server,
                &Side::Shared,
                false
            )
            .unwrap(),
            "require(game:GetService(\"ReplicatedStorage\").Shared.util.B)"
        );
        assert_eq!(
            m.module_require(
                Path::new("/p/out/client/A.luau"),
                Path::new("/p/out/shared/util/B.luau"),
                &Side::Client,
                &Side::Shared,
                true
            )
            .unwrap(),
            "require(game:GetService(\"ReplicatedStorage\"):WaitForChild(\"Shared\"):WaitForChild(\"util\"):WaitForChild(\"B\") :: ModuleScript)"
        );
        assert!(
            m.module_require(
                Path::new("/p/out/client/A.luau"),
                Path::new("/p/unmapped/B.luau"),
                &Side::Client,
                &Side::Shared,
                false
            )
            .is_err()
        );
    }
    #[test]
    fn ambiguous_mappings_fail_instead_of_guessing() {
        let mut m = map();
        m.mappings.push(Mapping {
            path: "/p/out/shared".into(),
            instance: vec!["ReplicatedStorage".into(), "Other".into()],
        });
        let error = m
            .module_require(
                Path::new("/p/out/server/A.luau"),
                Path::new("/p/out/shared/B.luau"),
                &Side::Server,
                &Side::Shared,
                false,
            )
            .unwrap_err();
        assert_eq!(error.0[0].code, "MINT0602");
        assert!(error.0[0].message.contains("ambiguous"));
    }
}
