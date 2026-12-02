//! Every package folder name Mint knows, declared once. Mint never writes
//! inside these folders and never creates them for a mapping, with two
//! logged exceptions: a fresh `mint init` may create the mapped folder (and
//! a `.gitkeep`) when the configured Rojo project is proven to reject a
//! missing `$path`, and `mint init` creates `ManualPackages/` when the
//! developer asks for it. `wally install` is authoritative for the
//! Wally-managed folders: it deletes and recreates them on every run, so
//! anything a developer keeps there by hand is lost (verified by the owner
//! on the real tool, 2026-12; `UpliftGames/wally` `src/installation.rs`,
//! `InstallationContext::clean`, `remove_dir_all` on all three).
//!
//! The owner may rename `ManualPackages` by editing this one line; nothing
//! else in the tree spells the folder.

/// The folder Wally fills with shared (`[dependencies]`) packages.
pub const PACKAGES_DIR: &str = "Packages";

/// The folder Wally fills with server (`[server-dependencies]`) packages.
/// Mint does not offer to map it, never creates it and never writes it;
/// it exists only because `wally install` creates it.
pub const SERVER_PACKAGES_DIR: &str = "ServerPackages";

/// The folder Wally fills with development (`[dev-dependencies]`) packages.
/// Mint does not map dev-dependencies at all (D194), never offers to map
/// the folder, never creates it and never writes it.
pub const DEV_PACKAGES_DIR: &str = "DevPackages";

/// The folder for packages the developer keeps by hand (not from a package
/// manager). Mint never touches its contents; `manual` entries in
/// `mint-packages.json` are expected to live here.
pub const MANUAL_PACKAGES_DIR: &str = "ManualPackages";

/// The folders `wally install` deletes and recreates on every run —
/// everything inside them is lost, including hand-made files.
pub const WALLY_MANAGED_DIRS: &[&str] = &[PACKAGES_DIR, SERVER_PACKAGES_DIR, DEV_PACKAGES_DIR];
