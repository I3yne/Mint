//! Packages from a package manager, behind one boundary (Round 13).
//!
//! Mint supports Wally as the first package manager, behind a small
//! [`source::PackageSource`] interface so the manager can be replaced. The
//! compiler, the diagnostics and the LSP never see any manager: they read
//! the mapping file (`mint-packages.json`, D183) through [`Mapping::load`].
//!
//! Layout: [`mapping`] (the file: model, strict reader, writer), [`toml`]
//! (the strict `wally.toml` reader), [`source`] (the manager boundary),
//! [`sync`] (the pure engine behind `mint packages sync`), [`wally`]
//! (the package-folder ⇄ Rojo mapping gap; shared by the build diagnostic,
//! `mint doctor` and the read-only `mint packages` list) and [`folders`]
//! (the folder names, declared once).

pub mod folders;
pub mod mapping;
pub mod scan;
pub mod source;
pub mod sync;
pub mod toml;
pub mod wally;

pub use folders::{
    DEV_PACKAGES_DIR, MANUAL_PACKAGES_DIR, PACKAGES_DIR, SERVER_PACKAGES_DIR, WALLY_MANAGED_DIRS,
};
pub use mapping::{
    ClassNameSite, EntrySource, MANUAL_SOURCE, MAPPING_FILE_NAME, Mapping, PackageEntry, Realm,
    manual_wally_folder_entries, manual_wally_folder_warnings, validate_class_clash,
};
pub use scan::{
    FolderFindings, MissingWallyLink, ScanEntryKind, UnrecognisedEntry, WALLY_INDEX_DIR,
    WallyAliases, WallyFolderScan, check_wally_links, format_missing_links_note,
    scan_wally_folders,
};
pub use source::{PackageSource, SourceDependency, desired_from_source, supported_sources};
pub use sync::{DesiredDependency, SyncAction, SyncReport, plan_sync};
