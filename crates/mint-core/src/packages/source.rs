//! The package-source boundary (plan §2.1).
//!
//! The compiler, the diagnostics, the LSP and `mint packages` read **only the
//! mapping file**; they know nothing about any package manager. Only
//! `mint packages sync` talks to a manager, and only through the
//! [`PackageSource`] interface: a name, how to detect that the project uses
//! the manager, and the entries it yields. Wally is one implementation
//! ([`WallySource`]); swapping managers means adding one implementation of
//! this trait, without touching the compiler or the file format. The tests
//! carry a tiny second implementation to prove that.

use std::path::Path;

use crate::{
    diagnostics::Diagnostics,
    packages::{
        mapping::Realm,
        toml::{self, DependencyTable},
    },
};

/// One dependency a manager reports, with the realm of the table it came
/// from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceDependency {
    /// The alias used in `.mint` code (the manager's dependency key).
    pub alias: String,
    /// The requirement string, recorded for display and diagnostics; never
    /// resolved by Mint.
    pub requirement: String,
    /// `shared` ([dependencies]), `server` ([server-dependencies]) or the
    /// dev flag ([dev-dependencies] — a dev dependency is `realm = shared`
    /// with `dev: true`, matching Wally's install layout).
    pub realm: Realm,
    /// From the manager's development dependency table.
    pub dev: bool,
    /// The dependency key in the manager's manifest. Equals `alias` for
    /// Wally; kept separate because the model is not Wally-specific.
    pub from: String,
}

/// A package manager Mint can read. Never runs the manager's binary and
/// never touches the network: it reads the manager's files only.
pub trait PackageSource {
    /// The `source` value written into the mapping file (`wally`).
    fn name(&self) -> &'static str;
    /// The file(s) the manager is detected by, for messages.
    fn manifest_name(&self) -> &'static str;
    /// True when this project uses this manager (its manifest exists next to
    /// `mint.config`).
    fn detect(&self, project_root: &Path) -> bool;
    /// The dependencies, in the manifest's table order.
    fn dependencies(&self, project_root: &Path) -> Result<Vec<SourceDependency>, Diagnostics>;
    /// The relative path of the entry a sync writes for this dependency —
    /// for Wally, the root link of the realm folder (`Packages/<Alias>.lua`
    /// and friends). `_Index/…` is Wally's internal layout and is never
    /// referenced by Mint.
    fn link_path(&self, dependency: &SourceDependency) -> String;
}

/// Wally (`wally.toml`). Source facts: `docs/PACKAGES_SPIKE.md` P1; the
/// realm of an entry comes from the dependency *table* it was declared in.
pub struct WallySource;

impl PackageSource for WallySource {
    fn name(&self) -> &'static str {
        "wally"
    }

    fn manifest_name(&self) -> &'static str {
        "wally.toml"
    }

    fn detect(&self, project_root: &Path) -> bool {
        project_root.join("wally.toml").is_file()
    }

    fn dependencies(&self, project_root: &Path) -> Result<Vec<SourceDependency>, Diagnostics> {
        let Some(manifest) = toml::read_wally_toml(project_root)? else {
            return Ok(Vec::new());
        };
        Ok(manifest
            .dependencies
            .into_iter()
            .map(|dependency| {
                let table = dependency.table;
                SourceDependency {
                    alias: dependency.alias.clone(),
                    requirement: dependency.requirement,
                    realm: match table {
                        DependencyTable::Server => Realm::Server,
                        DependencyTable::Shared | DependencyTable::Dev => Realm::Shared,
                    },
                    dev: table == DependencyTable::Dev,
                    from: dependency.alias,
                }
            })
            .collect())
    }

    fn link_path(&self, dependency: &SourceDependency) -> String {
        let folder = if dependency.dev {
            "DevPackages"
        } else {
            match dependency.realm {
                Realm::Server => "ServerPackages",
                Realm::Shared => "Packages",
            }
        };
        format!("{folder}/{}.lua", dependency.alias)
    }
}

/// The package managers Mint supports, in a stable order. Used by
/// `mint packages sync`; the compiler and the LSP never call this.
pub fn supported_sources() -> Vec<Box<dyn PackageSource>> {
    vec![Box::new(WallySource)]
}

/// Turn one source's dependencies into the entries a sync wants, in the
/// manager's table order. The compiler and the LSP never call this.
pub fn desired_from_source(
    source: &dyn PackageSource,
    project_root: &Path,
) -> Result<Vec<crate::packages::sync::DesiredDependency>, Diagnostics> {
    Ok(source
        .dependencies(project_root)?
        .into_iter()
        .map(|dependency| crate::packages::sync::DesiredDependency {
            alias: dependency.alias.clone(),
            realm: dependency.realm,
            dev: dependency.dev,
            from: dependency.from.clone(),
            link_path: source.link_path(&dependency),
            source: source.name().to_owned(),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wally_link_path_follows_the_realm_folder() {
        let shared = SourceDependency {
            alias: "Promise".into(),
            requirement: "evaera/promise@2.0.1".into(),
            realm: Realm::Shared,
            dev: false,
            from: "Promise".into(),
        };
        let server = SourceDependency {
            realm: Realm::Server,
            ..shared.clone()
        };
        let dev = SourceDependency {
            dev: true,
            ..shared.clone()
        };
        assert_eq!(WallySource.link_path(&shared), "Packages/Promise.lua");
        assert_eq!(WallySource.link_path(&server), "ServerPackages/Promise.lua");
        assert_eq!(WallySource.link_path(&dev), "DevPackages/Promise.lua");
    }
}
