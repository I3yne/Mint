//! The package-source swap proof (plan §2.1, D183).
//!
//! A second, tiny package manager implemented entirely from the public API:
//! one `impl PackageSource` and nothing else. If this compiles and passes,
//! a manager can be swapped by adding one adapter — the compiler, the
//! mapping file format and the sync engine are untouched by it.

use std::{fs, path::Path};

use mint_core::packages::{
    EntrySource, Mapping, PackageSource, Realm, SourceDependency, desired_from_source, plan_sync,
};

/// A fictional manager whose manifest is `fancyman.txt`, one
/// `name = scope/package@version, shared|server|dev` line per dependency.
/// It exists only here, in the tests — never in `supported_sources()`.
struct FancyManager;

impl PackageSource for FancyManager {
    fn name(&self) -> &'static str {
        "fancyman"
    }

    fn manifest_name(&self) -> &'static str {
        "fancyman.txt"
    }

    fn detect(&self, project_root: &Path) -> bool {
        project_root.join("fancyman.txt").is_file()
    }

    fn dependencies(
        &self,
        project_root: &Path,
    ) -> Result<Vec<SourceDependency>, mint_core::diagnostics::Diagnostics> {
        let text = fs::read_to_string(project_root.join("fancyman.txt"))
            .map_err(|_| mint_core::diagnostics::Diagnostics::default())?;
        let mut dependencies = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (alias, rest) = match line.split_once('=') {
                Some(parts) => (parts.0.trim().to_owned(), parts.1.trim().to_owned()),
                None => continue,
            };
            let mut parts = rest.split(',').map(|part| part.trim().to_owned());
            let requirement = parts.next().unwrap_or_default();
            let realm = match parts.next().as_deref() {
                Some("server") => Realm::Server,
                _ => Realm::Shared,
            };
            let dev = parts.next().as_deref() == Some("dev");
            dependencies.push(SourceDependency {
                alias: alias.clone(),
                requirement,
                realm,
                dev,
                from: alias,
            });
        }
        Ok(dependencies)
    }

    fn link_path(&self, dependency: &SourceDependency) -> String {
        if dependency.dev {
            format!("fancyman-dev/{}.mod", dependency.alias)
        } else {
            match dependency.realm {
                Realm::Server => format!("fancyman-server/{}.mod", dependency.alias),
                Realm::Shared => format!("fancyman/{}.mod", dependency.alias),
            }
        }
    }
}

fn temp_root(name: &str) -> std::path::PathBuf {
    let root = mint_core::paths::canonical(&std::env::temp_dir())
        .unwrap()
        .join(format!("mint-swap-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn a_second_manager_drives_the_same_sync_end_to_end() {
    let root = temp_root("swap");
    fs::write(
        root.join("fancyman.txt"),
        "# fictional manifest\nPromise = evaera/promise@2.0.1, shared\nFastSpawn = example/fastspawn@1.0.0, server\nTestHelper = example/testhelper@0.1.0, shared, dev\n",
    )
    .unwrap();

    // Detected by the manager's own file, never by Wally's.
    assert!(FancyManager.detect(&root));
    assert!(
        !mint_core::packages::supported_sources()
            .iter()
            .any(|source| source.detect(&root))
    );

    let desired = desired_from_source(&FancyManager, &root).unwrap();
    assert_eq!(desired.len(), 3);

    let report = plan_sync(None, &desired, false, &|_| None);
    assert_eq!(report.added, vec!["Promise", "FastSpawn", "TestHelper"]);
    assert_eq!(report.entries["Promise"].path, "fancyman/Promise.mod");
    assert_eq!(
        report.entries["Promise"].source,
        EntrySource::Manager("fancyman".into())
    );
    assert_eq!(report.entries["FastSpawn"].realm, Realm::Server);
    assert!(report.entries["TestHelper"].dev);

    // The mapping file the sync would write round-trips through the strict
    // reader unchanged, for any manager name — once the manager has installed
    // the package (a mapped path that does not exist is a located error,
    // MINT1602).
    let mapping = Mapping {
        entries: report.entries,
    };
    let text = mapping.render();
    assert!(text.contains("\"source\": \"fancyman\""));
    for entry in mapping.entries.values() {
        let module = root.join(&entry.path);
        fs::create_dir_all(module.parent().unwrap()).unwrap();
        fs::write(&module, "return nil\n").unwrap();
    }
    let reparsed = Mapping::parse(&root, Path::new("mint-packages.json"), &text).unwrap();
    assert_eq!(mapping, reparsed);

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_stale_entry_from_the_second_manager_is_removed_with_the_flag() {
    let root = temp_root("swap-stale");
    fs::create_dir_all(root.join("fancyman-dev")).unwrap();
    // The file holds an entry from a dependency that is gone.
    let existing = "{\n  \"Promise\": {\n    \"$path\": \"fancyman/Promise.mod\",\n    \"source\": \"fancyman\",\n    \"from\": \"Promise\",\n    \"realm\": \"shared\"\n  }\n}\n";
    fs::create_dir_all(root.join("fancyman")).unwrap();
    fs::write(root.join("fancyman/Promise.mod"), "return nil\n").unwrap();
    fs::write(root.join("fancyman.txt"), "# nothing left\n").unwrap();
    fs::write(root.join("mint-packages.json"), existing).unwrap();

    let desired = desired_from_source(&FancyManager, &root).unwrap();
    let mapping = Mapping::load(&root).unwrap().unwrap();
    let report = plan_sync(Some(mapping), &desired, false, &|_| None);
    assert_eq!(report.removed, Vec::<String>::new());
    assert!(report.entries.contains_key("Promise"));

    let mapping = Mapping::load(&root).unwrap().unwrap();
    let report = plan_sync(Some(mapping), &desired, true, &|_| None);
    assert_eq!(report.removed, vec!["Promise"]);

    fs::remove_dir_all(root).unwrap();
}
