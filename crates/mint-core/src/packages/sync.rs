//! The sync engine (`mint packages sync`, plan §2.4).
//!
//! Sync only ever **adds**. Everything else is kept:
//!
//! * an entry the developer renamed (recognisable by the `from` key Mint
//!   wrote) is kept untouched;
//! * an entry whose `$path` (or realm, or dev flag) the developer edited is
//!   kept untouched;
//! * an entry whose source dependency is gone is reported **stale** and kept,
//!   unless `--remove-stale` is passed;
//! * a `manual` entry is never touched, not even for stale detection;
//! * an alias a manager wants but the file already maps (a manual entry, or a
//!   different manager's) is a reported **conflict**, never an overwrite;
//! * a `--check` run writes nothing;
//! * when the file does not parse, nothing is written.
//!
//! The engine is pure: it takes the parsed mapping (or its absence) and the
//! desired dependencies, and returns the actions and the resulting file. The
//! command layer decides when to write and what exit code to take.

use std::collections::BTreeMap;

use crate::packages::mapping::{EntrySource, Mapping, PackageEntry, Realm};

/// A dependency a detected source wants, with the path the sync would write
/// for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesiredDependency {
    pub alias: String,
    /// `shared`/`server`, as the source reports it.
    pub realm: Realm,
    pub dev: bool,
    /// The dependency key in the source's manifest (Wally: the table key).
    pub from: String,
    /// The `$path` a fresh entry would carry (the manager's link).
    pub link_path: String,
    /// The `source` value a fresh entry would carry (the manager's name).
    pub source: String,
}

/// Which part of an entry the developer edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeptField {
    Path,
    Realm,
    Dev,
}

impl KeptField {
    fn as_str(self) -> &'static str {
        match self {
            KeptField::Path => "path",
            KeptField::Realm => "realm",
            KeptField::Dev => "dev",
        }
    }
}

/// One thing the sync did or decided, in a deterministic order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncAction {
    /// A new entry was (or would be) added for a missing dependency.
    Added { alias: String },
    /// An entry Mint wrote, unchanged.
    KeptUnchanged { alias: String },
    /// The developer renamed the alias; recognised by `from`, kept untouched.
    KeptRenamed { alias: String, from: String },
    /// The developer edited the path, realm or dev flag; kept untouched.
    KeptEdited { alias: String, field: KeptField },
    /// The source dependency is gone; the entry was kept.
    Stale { alias: String, from: String },
    /// The source dependency is gone; the entry was removed (`--remove-stale`).
    StaleRemoved { alias: String },
    /// A manual entry; never touched.
    Manual { alias: String },
    /// A dependency the file already maps (or an alias that clashes); nothing
    /// was added, nothing was overwritten.
    Conflict { alias: String, note: String },
}

impl SyncAction {
    /// The line `mint packages sync` prints for this action.
    pub fn describe(&self) -> String {
        match self {
            SyncAction::Added { alias } => format!("added {alias}"),
            SyncAction::KeptUnchanged { alias } => format!("kept {alias}"),
            SyncAction::KeptRenamed { alias, .. } => format!("kept {alias} (renamed by you)"),
            SyncAction::KeptEdited { alias, field } => {
                format!("kept {alias} ({} overridden by you)", field.as_str())
            }
            SyncAction::Stale { alias, from } => format!(
                "stale: {alias} (source dependency {from} gone; kept; pass --remove-stale to drop)"
            ),
            SyncAction::StaleRemoved { alias } => format!("removed stale: {alias}"),
            SyncAction::Manual { alias } => format!("manual {alias}"),
            SyncAction::Conflict { alias, note } => format!("conflict: {alias}: {note}"),
        }
    }
}

/// The result of a sync plan.
#[derive(Clone, Debug)]
pub struct SyncReport {
    /// The actions, in a stable order.
    pub actions: Vec<SyncAction>,
    /// The resulting file, sorted by alias.
    pub entries: BTreeMap<String, PackageEntry>,
    /// The aliases that were added (or would be added by `--check`).
    pub added: Vec<String>,
    /// The aliases removed with `--remove-stale`.
    pub removed: Vec<String>,
    /// Whether the resulting file differs from the input.
    pub changed: bool,
}

impl SyncReport {
    pub fn has_conflicts(&self) -> bool {
        self.actions
            .iter()
            .any(|action| matches!(action, SyncAction::Conflict { .. }))
    }
}

/// Compute the sync. `clash(alias)` returns a human-readable reason when the
/// alias may not be used (an existing Roblox service or class), or `None`.
pub fn plan_sync(
    existing: Option<Mapping>,
    desired: &[DesiredDependency],
    remove_stale: bool,
    clash: &dyn Fn(&str) -> Option<String>,
) -> SyncReport {
    let mut actions = Vec::new();
    let mut added = Vec::new();
    let mut removed = Vec::new();

    let existed = existing.is_some();
    let original = existing.map(|mapping| mapping.entries).unwrap_or_default();
    let mut entries = original.clone();

    // Pass 1: add what is missing; keep what is edited; recognise renames.
    for dependency in desired {
        // An entry Mint previously wrote for this dependency, wherever it is now.
        let recognised = entries
            .iter()
            .find(|(_, entry)| entry.from.as_deref() == Some(dependency.from.as_str()))
            .map(|(alias, _)| alias.clone());

        match recognised {
            Some(alias) => {
                // `recognised` came from `entries`, so the entry exists.
                let Some(entry) = entries.get(&alias) else {
                    continue;
                };
                if alias != dependency.alias {
                    actions.push(SyncAction::KeptRenamed {
                        alias,
                        from: dependency.from.clone(),
                    });
                } else if entry.path != dependency.link_path {
                    actions.push(SyncAction::KeptEdited {
                        alias,
                        field: KeptField::Path,
                    });
                } else if entry.realm != dependency.realm {
                    actions.push(SyncAction::KeptEdited {
                        alias,
                        field: KeptField::Realm,
                    });
                } else if entry.dev != dependency.dev {
                    actions.push(SyncAction::KeptEdited {
                        alias,
                        field: KeptField::Dev,
                    });
                } else {
                    actions.push(SyncAction::KeptUnchanged { alias });
                }
            }
            None => {
                if let Some(reason) = clash(&dependency.alias) {
                    actions.push(SyncAction::Conflict {
                        alias: dependency.alias.clone(),
                        note: format!("{reason}; the dependency was not added"),
                    });
                    continue;
                }
                if let Some(existing_entry) = entries.get(&dependency.alias) {
                    let note = match &existing_entry.source {
                        EntrySource::Manual => format!(
                            "mint-packages.json already maps '{}' with source = \"manual\"; the {} dependency was not added",
                            dependency.alias, dependency.source
                        ),
                        EntrySource::Manager(name) => format!(
                            "mint-packages.json already maps '{}' from the {name} source; nothing was overwritten",
                            dependency.alias
                        ),
                    };
                    actions.push(SyncAction::Conflict {
                        alias: dependency.alias.clone(),
                        note,
                    });
                    continue;
                }
                entries.insert(
                    dependency.alias.clone(),
                    PackageEntry {
                        alias: dependency.alias.clone(),
                        path: dependency.link_path.clone(),
                        source: EntrySource::Manager(dependency.source.clone()),
                        from: Some(dependency.from.clone()),
                        realm: dependency.realm,
                        dev: dependency.dev,
                    },
                );
                added.push(dependency.alias.clone());
                actions.push(SyncAction::Added {
                    alias: dependency.alias.clone(),
                });
            }
        }
    }

    // Pass 2: stale detection, from the manager entries whose dependency is
    // no longer in any detected manifest.
    let desired_froms: std::collections::BTreeSet<&str> = desired
        .iter()
        .map(|dependency| dependency.from.as_str())
        .collect();
    let stale: Vec<(String, String)> = entries
        .iter()
        .filter_map(|(alias, entry)| {
            if entry.source == EntrySource::Manual {
                return None;
            }
            let from = entry.from.as_deref()?;
            if desired_froms.contains(from) {
                return None;
            }
            Some((alias.clone(), from.to_owned()))
        })
        .collect();
    for (alias, from) in &stale {
        if remove_stale {
            actions.push(SyncAction::StaleRemoved {
                alias: alias.clone(),
            });
            removed.push(alias.clone());
        } else {
            actions.push(SyncAction::Stale {
                alias: alias.clone(),
                from: from.clone(),
            });
        }
    }
    if remove_stale {
        entries.retain(|alias, _| !removed.contains(alias));
    }

    // Manual entries are reported, never touched.
    for (alias, entry) in &entries {
        if entry.source == EntrySource::Manual {
            actions.push(SyncAction::Manual {
                alias: alias.clone(),
            });
        }
    }

    // `changed`: the file differs (or would be created).
    let changed = !existed || entries != original;

    SyncReport {
        actions,
        entries,
        added,
        removed,
        changed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> Mapping {
        Mapping {
            entries: std::collections::BTreeMap::new(),
        }
    }

    fn manual(alias: &str) -> Mapping {
        let mut mapping = empty();
        mapping.entries.insert(
            alias.to_owned(),
            PackageEntry {
                alias: alias.to_owned(),
                path: format!("lib/{alias}.luau"),
                source: EntrySource::Manual,
                from: None,
                realm: Realm::Shared,
                dev: false,
            },
        );
        mapping
    }

    fn manager_entry(alias: &str, from: &str) -> PackageEntry {
        PackageEntry {
            alias: alias.to_owned(),
            path: format!("Packages/{alias}.lua"),
            source: EntrySource::Manager("wally".into()),
            from: Some(from.to_owned()),
            realm: Realm::Shared,
            dev: false,
        }
    }

    fn mapping_with(entry: PackageEntry) -> Mapping {
        let mut mapping = empty();
        mapping.entries.insert(entry.alias.clone(), entry);
        mapping
    }

    fn manifest_entry(alias: &str, realm: Realm, dev: bool) -> DesiredDependency {
        DesiredDependency {
            alias: alias.to_owned(),
            realm,
            dev,
            from: alias.to_owned(),
            link_path: format!("Packages/{alias}.lua"),
            source: "wally".to_owned(),
        }
    }

    fn conflicts(report: &SyncReport) -> Vec<&SyncAction> {
        report
            .actions
            .iter()
            .filter(|a| matches!(a, SyncAction::Conflict { .. }))
            .collect()
    }

    #[test]
    fn a_missing_entry_is_added() {
        let report = plan_sync(
            Some(empty()),
            &[manifest_entry("Promise", Realm::Shared, false)],
            false,
            &|_| None,
        );
        assert_eq!(report.added, vec!["Promise"]);
        assert!(report.removed.is_empty());
        let entry = &report.entries["Promise"];
        assert_eq!(entry.path, "Packages/Promise.lua");
        assert_eq!(entry.from.as_deref(), Some("Promise"));
        assert_eq!(entry.source, EntrySource::Manager("wally".into()));
        assert!(report.changed);
    }

    #[test]
    fn an_entry_matching_the_manifest_is_kept() {
        let report = plan_sync(
            Some(mapping_with(manager_entry("Promise", "Promise"))),
            &[manifest_entry("Promise", Realm::Shared, false)],
            false,
            &|_| None,
        );
        assert!(report.added.is_empty());
        assert!(!report.changed);
        assert!(
            report
                .actions
                .iter()
                .any(|a| matches!(a, SyncAction::KeptUnchanged { alias } if alias == "Promise"))
        );
    }

    #[test]
    fn a_path_realm_or_dev_edit_is_kept() {
        for (path, realm, dev) in [
            ("custom/Promise.lua", Realm::Shared, false),
            ("Packages/Promise.lua", Realm::Server, false),
            ("Packages/Promise.lua", Realm::Shared, true),
        ] {
            let mut entry = manager_entry("Promise", "Promise");
            entry.path = path.to_owned();
            entry.realm = realm;
            entry.dev = dev;
            let report = plan_sync(
                Some(mapping_with(entry)),
                &[manifest_entry("Promise", Realm::Shared, false)],
                false,
                &|_| None,
            );
            assert!(!report.changed, "{path} {realm:?} {dev}");
            assert!(
                report.actions.iter().any(
                    |a| matches!(a, SyncAction::KeptEdited { alias, .. } if alias == "Promise")
                )
            );
        }
    }

    #[test]
    fn a_renamed_package_is_kept_under_its_new_name() {
        // The developer renamed the alias to `Promise2` but kept `from`.
        let mapping = mapping_with(manager_entry("Promise2", "evaera/promise"));
        let desired = DesiredDependency {
            alias: "Promise".to_owned(),
            realm: Realm::Shared,
            dev: false,
            from: "evaera/promise".to_owned(),
            link_path: "Packages/Promise.lua".to_owned(),
            source: "wally".to_owned(),
        };
        let report = plan_sync(Some(mapping), &[desired], false, &|_| None);
        assert_eq!(
            report.entries["Promise2"].from.as_deref(),
            Some("evaera/promise")
        );
        assert!(!report.entries.contains_key("Promise"));
        assert_eq!(report.added, Vec::<String>::new());
    }

    #[test]
    fn a_stale_manager_entry_is_kept_and_reported() {
        let mapping = mapping_with(manager_entry("Old", "example/old"));
        let report = plan_sync(Some(mapping), &[], false, &|_| None);
        assert!(report.entries.contains_key("Old"));
        assert!(report.removed.is_empty());
        assert!(report.actions.iter().any(|a| matches!(a, SyncAction::Stale { alias, from } if alias == "Old" && from == "example/old")));
        assert!(
            report
                .actions
                .iter()
                .any(|a| a.describe().contains("--remove-stale"))
        );
    }

    #[test]
    fn a_stale_manager_entry_is_removed_with_the_flag() {
        let mapping = mapping_with(manager_entry("Old", "example/old"));
        let report = plan_sync(Some(mapping), &[], true, &|_| None);
        assert!(!report.entries.contains_key("Old"));
        assert_eq!(report.removed, vec!["Old"]);
        assert!(report.changed);
    }

    #[test]
    fn a_manual_entry_is_never_removed_even_with_the_flag() {
        let report = plan_sync(Some(manual("Greeter")), &[], true, &|_| None);
        assert!(report.entries.contains_key("Greeter"));
        assert!(report.removed.is_empty());
    }

    #[test]
    fn an_alias_clash_means_nothing_is_added() {
        let desired = manifest_entry("Players", Realm::Shared, false);
        let report = plan_sync(Some(empty()), &[desired], false, &|a| {
            (a == "Players").then(|| "it is a Roblox service name".to_owned())
        });
        assert!(!report.entries.contains_key("Players"));
        assert_eq!(report.added, Vec::<String>::new());
        assert_eq!(conflicts(&report).len(), 1);
    }

    #[test]
    fn a_manual_entry_at_the_desired_alias_is_not_clobbered() {
        let report = plan_sync(
            Some(manual("Promise")),
            &[manifest_entry("Promise", Realm::Shared, false)],
            false,
            &|_| None,
        );
        assert_eq!(conflicts(&report).len(), 1);
        assert_eq!(report.entries["Promise"].source, EntrySource::Manual);
        assert_eq!(report.entries["Promise"].path, "lib/Promise.luau");
        assert!(report.added.is_empty());
    }

    #[test]
    fn a_manager_entry_at_the_desired_alias_is_not_clobbered() {
        let mapping = mapping_with(manager_entry("Promise", "other/promise"));
        let report = plan_sync(
            Some(mapping),
            &[manifest_entry("Promise", Realm::Shared, false)],
            false,
            &|_| None,
        );
        assert_eq!(conflicts(&report).len(), 1);
        assert_eq!(
            report.entries["Promise"].from.as_deref(),
            Some("other/promise")
        );
        assert!(report.added.is_empty());
    }

    #[test]
    fn missing_source_is_not_an_error_but_does_nothing() {
        // An absent file and no manifest entries produce an empty file.
        let report = plan_sync(None, &[], false, &|_| None);
        assert_eq!(report.entries.len(), 0);
        assert!(report.changed);
    }
}
