//! Resolve owned fields and copy delegated signatures before body resolution.
use crate::invariant::Invariant;
use crate::{
    diagnostics::{Diagnostic, Result, Span},
    project::ProjectIndex,
    schema::MethodKind,
    skeleton::ParsedClass,
};
use std::path::PathBuf;

fn builtin_type(name: &str) -> bool {
    use std::{collections::BTreeSet, sync::OnceLock};
    static GLOBALS: OnceLock<BTreeSet<String>> = OnceLock::new();
    matches!(
        name,
        "number"
            | "string"
            | "boolean"
            | "nil"
            | "any"
            | "unknown"
            | "never"
            | "thread"
            | "buffer"
            | "table"
            | "function"
            | "RBXScriptSignal"
            | "RBXScriptConnection"
    ) || GLOBALS
        .get_or_init(|| {
            serde_json::from_str::<serde_json::Value>(include_str!(
                "../../../data/reserved-globals.json"
            ))
            .invariant("global names")["names"]
                .as_array()
                .invariant("names")
                .iter()
                .filter_map(|value| value.as_str().map(str::to_owned))
                .collect()
        })
        .contains(name)
}

pub(crate) fn resolve(
    inputs: &[(PathBuf, String)],
    parsed: &mut [ParsedClass],
    index: &mut ProjectIndex,
) -> Result<()> {
    let class_names: Vec<String> = index
        .classes()
        .iter()
        .filter_map(|c| c.schema.class_name.clone())
        .collect();
    let class_refs: Vec<&str> = class_names.iter().map(String::as_str).collect();
    // Resolve delegate providers before dependents, independent of file order.
    // A direct ownership cycle would recursively construct forever at runtime.
    let mut waiting: Vec<usize> = (0..parsed.len())
        .filter(|id| {
            !parsed[*id].header.schema.owned_fields.is_empty()
                && !parsed[*id].header.schema.is_system()
                && !parsed[*id].header.schema.is_component()
        })
        .collect();
    let mut ordered = Vec::new();
    while !waiting.is_empty() {
        let next = waiting.iter().position(|id| {
            let schema = &parsed[*id].header.schema;
            !schema.owned_fields.iter().any(|owned| {
                let init = parsed[*id]
                    .fields
                    .iter()
                    .find(|field| field.name == owned.name)
                    .and_then(|field| field.initializer.as_deref());
                let target = init
                    .and_then(|init| crate::codegen::infer_type(init, &class_refs, &[]))
                    .and_then(|name| index.resolve(&name, &schema.side));
                let mut current = target;
                let mut visited = std::collections::BTreeSet::new();
                while let Some(target) = current {
                    if !visited.insert(target) {
                        break;
                    }
                    if waiting.contains(&target) {
                        return true;
                    }
                    let parent = &parsed[target].header.schema.parent;
                    current = if matches!(parent.as_str(), "Object" | "System" | "Component") {
                        None
                    } else {
                        index.resolve(parent, &parsed[target].header.schema.side)
                    };
                }
                false
            }) && {
                let parent = &schema.parent;
                matches!(parent.as_str(), "Object" | "System" | "Component")
                    || !index
                        .resolve(parent, &schema.side)
                        .is_some_and(|id| waiting.contains(&id))
            }
        });
        let Some(next) = next else {
            let id = waiting[0];
            let owned = &parsed[id].header.schema.owned_fields[0];
            return Err(Diagnostic::error(
                "MINT1315",
                &inputs[id].0,
                &inputs[id].1,
                Span::at_line_column(&inputs[id].1, owned.line, owned.column),
                "owned field construction cycle",
                "break the ownership cycle",
            )
            .into());
        };
        ordered.push(waiting.remove(next));
    }
    for id in ordered {
        let schema = &parsed[id].header.schema;
        if schema.is_system() || schema.is_component() {
            continue;
        }
        let owned = schema.owned_fields.clone();
        let side = schema.side;
        for field in owned {
            let declaration = parsed[id]
                .fields
                .iter()
                .find(|f| f.name == field.name)
                .invariant("owned field declaration");
            let initializer = declaration
                .initializer
                .as_deref()
                .invariant("owned initializer");
            let inferred = crate::codegen::infer_type(initializer, &class_refs, &[]);
            let target = inferred
                .as_deref()
                .and_then(|name| index.resolve(name, &side))
                .filter(|target| {
                    parsed[*target].header.kind == crate::parser::FileKind::Class
                        && !parsed[*target].header.schema.is_component()
                        && !parsed[*target].header.schema.is_system()
                });
            if !field.delegates.is_empty() && target.is_none() {
                return Err(Diagnostic::error(
                    "MINT1315",
                    &inputs[id].0,
                    &inputs[id].1,
                    Span::at_line_column(&inputs[id].1, field.line, field.column),
                    format!(
                        "cannot infer a visible class for owned field '{}'",
                        field.name
                    ),
                    "delegate from a visible Class.new(...) initializer",
                )
                .into());
            }
            if let Some(target) = target {
                parsed[id]
                    .header
                    .schema
                    .fields
                    .iter_mut()
                    .find(|f| f.name == field.name)
                    .invariant("owned schema")
                    .type_name = inferred;
                index
                    .add_value_import(id, target)
                    .invariant("visible owned class");
                for name in &field.delegates {
                    if matches!(
                        name.as_str(),
                        "new"
                            | "is"
                            | "cast"
                            | "Destroy"
                            | "HasTag"
                            | "AddTag"
                            | "RemoveTag"
                            | "maid"
                    ) || name.starts_with("__")
                    {
                        return Err(Diagnostic::error(
                            "MINT1315",
                            &inputs[id].0,
                            &inputs[id].1,
                            Span::at_line_column(&inputs[id].1, field.line, field.column),
                            format!(
                                "delegate '{}' conflicts with generated class machinery",
                                name
                            ),
                            "choose a different delegated method",
                        )
                        .into());
                    }
                    let mut current = Some(target);
                    let mut method = None;
                    let mut visited = std::collections::BTreeSet::new();
                    while let Some(candidate) = current {
                        if !visited.insert(candidate) {
                            break;
                        }
                        let schema = &parsed[candidate].header.schema;
                        if let Some(found) = schema.methods.iter().find(|m| m.name == *name) {
                            method = Some(found.clone());
                            break;
                        }
                        current = if matches!(
                            schema.parent.as_str(),
                            "Object" | "System" | "Component"
                        ) {
                            None
                        } else {
                            index.resolve(&schema.parent, &schema.side)
                        };
                    }
                    let Some(mut method) = method.filter(|m| {
                        matches!(m.kind, MethodKind::Public | MethodKind::Override)
                            && !matches!(m.name.as_str(), "_init" | "_ready" | "_destroy")
                    }) else {
                        return Err(Diagnostic::error(
                            "MINT1315",
                            &inputs[id].0,
                            &inputs[id].1,
                            Span::at_line_column(&inputs[id].1, field.line, field.column),
                            format!(
                                "owned field '{}' has no public delegate method '{}'",
                                field.name, name
                            ),
                            "delegate an existing public instance method",
                        )
                        .into());
                    };
                    for ty in method
                        .params
                        .iter()
                        .filter_map(|param| param.type_name.as_deref())
                        .chain(method.returns.as_deref())
                    {
                        let chunk = format!("type __MintDelegate = {ty}");
                        for reference in crate::body::type_references(&chunk).unwrap_or_default() {
                            if let Some(dependency) = index.resolve(&reference.name, &side) {
                                if dependency != id {
                                    index
                                        .add_value_import(id, dependency)
                                        .invariant("visible delegate type");
                                }
                            } else if class_names.contains(&reference.name)
                                || !builtin_type(&reference.name)
                            {
                                return Err(Diagnostic::error("MINT1315", &inputs[id].0, &inputs[id].1, Span::at_line_column(&inputs[id].1, field.line, field.column), format!("delegate '{}' requires type '{}' that is not visible to the host", name, reference.name), "export the type from a visible project module or use a Roblox type").into());
                            }
                        }
                    }
                    method.kind = MethodKind::Public;
                    method.line = field.line;
                    method.annotations.clear();
                    method.annotation_args.clear();
                    method.remote = None;
                    parsed[id].header.schema.methods.push(method);
                }
            }
        }
        index.classes_mut()[id].schema = parsed[id].header.schema.clone();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{config::Side, project_loader::index_sources};
    fn source(path: &str, text: &str) -> (std::path::PathBuf, String) {
        (path.into(), text.into())
    }
    #[test]
    fn delegate_rejects_generated_class_method_collisions() {
        let inventory = source(
            "Inventory.mint",
            "className Inventory\nfunc Destroy()\nend\n",
        );
        let host = source(
            "Hero.mint",
            "className Hero\nhas inventory := Inventory.new() delegates Destroy\n",
        );
        let error = index_sources(&[inventory, host], Some(Side::Shared)).unwrap_err();
        assert_eq!((error.0[0].code, error.0[0].span.line), ("MINT1315", 2));
    }

    #[test]
    fn delegate_rejects_unimportable_signature_types() {
        let inventory = source(
            "Inventory.mint",
            "className Inventory\ntype Hidden = {n: number}\nfunc Add(item: Hidden)\nend\n",
        );
        let host = source(
            "Hero.mint",
            "className Hero\nhas inventory := Inventory.new() delegates Add\n",
        );
        let error = index_sources(&[inventory, host], Some(Side::Shared)).unwrap_err();
        assert_eq!(error.0[0].code, "MINT1315");
        assert!(error.0[0].message.contains("Hidden"));
        let inventory = source(
            "Inventory.mint",
            "className Inventory\nfunc Add(item: Vector3, signal: RBXScriptSignal)\nend\n",
        );
        let host = source(
            "Hero.mint",
            "className Hero\nhas inventory := Inventory.new() delegates Add\n",
        );
        assert!(index_sources(&[inventory, host], Some(Side::Shared)).is_ok());
    }

    #[test]
    fn inherited_ownership_cycles_and_collisions_are_rejected() {
        let parent = source("Parent.mint", "className Parent\nhas item := Child.new()\n");
        let child = source("Child.mint", "extends Parent\nclassName Child\n");
        let error = index_sources(&[parent, child], Some(Side::Shared)).unwrap_err();
        assert_eq!(error.0[0].code, "MINT1315");
        assert!(error.0[0].message.contains("cycle"));
        let child = source(
            "Child.mint",
            "extends Parent\nclassName Child\nhas other := Inventory.new() delegates Add\n",
        );
        let parent = source(
            "Parent.mint",
            "className Parent\nhas inventory := Inventory.new() delegates Add\n",
        );
        let inventory = source("Inventory.mint", "className Inventory\nfunc Add()\nend\n");
        let error = index_sources(&[child, parent, inventory], Some(Side::Shared)).unwrap_err();
        assert_eq!(error.0[0].code, "MINT1315");
    }

    #[test]
    fn inherited_delegate_provider_resolves_before_dependent() {
        let host = source(
            "Host.mint",
            "className Host\nhas service := Child.new() delegates Add\n",
        );
        let child = source("Child.mint", "extends Parent\nclassName Child\n");
        let parent = source(
            "Parent.mint",
            "className Parent\nhas inventory := Inventory.new() delegates Add\n",
        );
        let inventory = source(
            "Inventory.mint",
            "className Inventory\nfunc Add(item: string)\nend\n",
        );
        let (_, parsed) =
            index_sources(&[host, child, parent, inventory], Some(Side::Shared)).unwrap();
        assert!(
            parsed[0]
                .header
                .schema
                .methods
                .iter()
                .any(|m| m.name == "Add")
        );
    }

    #[test]
    fn nested_delegates_resolve_regardless_of_file_order_and_cycles_fail() {
        let outer = source(
            "Outer.mint",
            "className Outer\nhas middle := Middle.new() delegates Add\n",
        );
        let middle = source(
            "Middle.mint",
            "className Middle\nhas inventory := Inventory.new() delegates Add\n",
        );
        let inventory = source(
            "Inventory.mint",
            "className Inventory\nfunc Add(item: string): number\n return 1\nend\n",
        );
        let (_, parsed) = index_sources(&[outer, middle, inventory], Some(Side::Shared)).unwrap();
        assert_eq!(parsed[0].header.schema.methods[0].name, "Add");
        let first = source("A.mint", "className A\nhas other := B.new()\n");
        let second = source("B.mint", "className B\nhas other := A.new()\n");
        let error = index_sources(&[first, second], Some(Side::Shared)).unwrap_err();
        assert_eq!(error.0[0].code, "MINT1315");
    }

    #[test]
    fn delegate_types_are_imported_and_inherited_conflicts_rejected() {
        let item = source("Item.mint", "struct Item\nvalue: number\nend\n");
        let inventory = source(
            "Inventory.mint",
            "className Inventory\nfunc Add(item: Item): Item\n return item\nend\n",
        );
        let host = source(
            "Hero.mint",
            "className Hero\nhas inventory := Inventory.new() delegates Add\n",
        );
        let (index, _) =
            index_sources(&[item.clone(), inventory.clone(), host], Some(Side::Shared)).unwrap();
        assert!(index.value_imports_from(2).any(|id| id == 0));
        let parent = source("Base.mint", "className Base\nfunc Add(item: string)\nend\n");
        let host = source(
            "Hero.mint",
            "extends Base\nhas inventory := Inventory.new() delegates Add\n",
        );
        let error =
            index_sources(&[item, inventory, parent, host], Some(Side::Shared)).unwrap_err();
        assert_eq!((error.0[0].code, error.0[0].span.line), ("MINT1315", 2));
    }

    #[test]
    fn owned_delegates_get_real_signatures_and_imports() {
        let inventory = source(
            "Inventory.mint",
            "className Inventory\nfunc Add(item: string, count: number): boolean\n return count > 0\nend\nprivate func Secret()\nend\n",
        );
        let host = source(
            "Hero.mint",
            "className Hero\nhas inventory := Inventory.new() delegates Add\nfunc Use()\n Add(\"item\", 3)\nend\n",
        );
        let (index, parsed) =
            index_sources(&[inventory.clone(), host], Some(Side::Shared)).unwrap();
        let schema = &parsed[1].header.schema;
        let add = schema.methods.iter().find(|m| m.name == "Add").unwrap();
        assert_eq!(add.params.len(), 2);
        assert_eq!(add.returns.as_deref(), Some("boolean"));
        assert_eq!(schema.fields[0].type_name.as_deref(), Some("Inventory"));
        assert!(index.value_imports_from(1).any(|id| id == 0));
        for statement in [
            "has inventory := Inventory.new() delegates Secret",
            "has inventory := Inventory.new() delegates Missing",
            "has inventory := makeInventory() delegates Add",
        ] {
            let error = index_sources(
                &[inventory.clone(), source("Hero.mint", statement)],
                Some(Side::Shared),
            )
            .unwrap_err();
            assert_eq!(error.0[0].code, "MINT1315", "{statement}");
        }
        assert!(
            index_sources(
                &[
                    inventory,
                    source("Hero.mint", "has inventory := Factory()\n")
                ],
                Some(Side::Shared)
            )
            .is_ok()
        );
    }
}
