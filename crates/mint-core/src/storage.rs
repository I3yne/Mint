//! Safe compiler-owned manifest, stale cleanup, and content-addressed artifacts.
use crate::diagnostics::{Diagnostic, Diagnostics, Result, Span};
use crate::invariant::Invariant;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
};

fn error(path: &Path, message: impl std::fmt::Display) -> Diagnostics {
    Diagnostic::error(
        "MINT0002",
        path,
        "",
        Span::new("", 0, 0),
        format!("build storage: {message}"),
        "check the cache and output paths and permissions",
    )
    .into()
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Artifact {
    pub version: u32,
    pub hash: String,
    pub key: String,
    pub output: String,
    pub map: String,
    pub output_hash: String,
    pub map_hash: String,
}
#[derive(Default, Serialize, Deserialize)]
struct Manifest {
    version: u32,
    outputs: Vec<PathBuf>,
    #[serde(default)]
    system_startup: BTreeMap<String, Vec<Vec<String>>>,
}
/// Stable non-cryptographic hash; cached keys are also compared byte-for-byte,
/// so collisions cannot cause an incorrect cache hit.
pub fn hash(bytes: &[u8]) -> String {
    let mut value = 0xcbf29ce484222325u64;
    for byte in bytes {
        value = (value ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
    }
    format!("{value:016x}")
}
fn safe(root: &Path, path: &Path) -> Result<()> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| error(path, "path escapes project"))?;
    let mut current = root.to_owned();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return Err(error(path, "path contains non-normal components"));
        };
        current.push(name);
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(error(
                    &current,
                    "symbolic links are not allowed in build storage",
                ));
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(error(&current, e)),
        }
    }
    Ok(())
}
pub fn load_artifact(root: &Path, path: &Path, key: &str) -> Result<Option<Artifact>> {
    safe(root, path)?;
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(error(path, e)),
    };
    // A corrupt/old cache is an ordinary cache miss, not a compiler failure.
    let entry: Artifact = match serde_json::from_slice(&bytes) {
        Ok(entry) => entry,
        Err(_) => return Ok(None),
    };
    if entry.version == 1
        && entry.hash == hash(key.as_bytes())
        && entry.key == key
        && entry.output_hash == hash(entry.output.as_bytes())
        && entry.map_hash == hash(entry.map.as_bytes())
    {
        Ok(Some(entry))
    } else {
        Ok(None)
    }
}
fn write_changed(root: &Path, path: &Path, bytes: &[u8]) -> Result<bool> {
    safe(root, path)?;
    if fs::read(path).is_ok_and(|existing| existing == bytes) {
        return Ok(false);
    }
    let parent = path.parent().invariant("file parent");
    fs::create_dir_all(parent).map_err(|e| error(parent, e))?;
    safe(root, path)?;
    fs::write(path, bytes).map_err(|e| error(path, e))?;
    Ok(true)
}
/// The `.luaurc` of the output directory: every file under it without a mode
/// comment of its own is checked in strict mode. `mint init` writes these
/// bytes, and a build of a `typeStrict = true` project writes them again when
/// the file is missing (D177).
pub const STRICT_OUT_LUAURC: &str = "{\"languageMode\":\"strict\"}\n";

/// Writes `<out>/.luaurc` when nothing is there, and says whether it did.
///
/// The file belongs to the project, not to the build: it is not in the
/// manifest, so no build removes it, and one that exists is never read,
/// compared or overwritten, whatever it says.
pub fn ensure_strict_luaurc(root: &Path, out: &Path) -> Result<Option<PathBuf>> {
    let path = out.join(".luaurc");
    safe(root, &path)?;
    match fs::symlink_metadata(&path) {
        Ok(_) => return Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(error(&path, e)),
    }
    fs::create_dir_all(out).map_err(|e| error(out, e))?;
    safe(root, &path)?;
    fs::write(&path, STRICT_OUT_LUAURC).map_err(|e| error(&path, e))?;
    Ok(Some(path))
}

/// Apply a fully validated set of files, remove only stale paths recorded in
/// the previous manifest, and update the manifest last. With `write` unset
/// the files are validated and nothing on disk changes.
pub fn persist(
    root: &Path,
    out: &Path,
    cache: &Path,
    files: &[(PathBuf, Vec<u8>)],
    system_startup: &BTreeMap<String, Vec<Vec<String>>>,
    write: bool,
) -> Result<usize> {
    let manifest_path = cache.join("manifest.json");
    safe(root, &manifest_path)?;
    let old: Manifest = match fs::read(&manifest_path) {
        Ok(bytes) => {
            let manifest: Manifest = serde_json::from_slice(&bytes)
                .map_err(|e| error(&manifest_path, format!("invalid manifest: {e}")))?;
            if manifest.version != 1 {
                return Err(error(&manifest_path, "unsupported manifest version"));
            }
            manifest
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Manifest::default(),
        Err(e) => return Err(error(&manifest_path, e)),
    };
    let allowed = |p: &Path| {
        p.starts_with(out)
            || p.starts_with(cache.join("maps"))
            || p.starts_with(cache.join("artifacts"))
    };
    let mut current = BTreeSet::new();
    for (path, _) in files {
        if !allowed(path) {
            return Err(error(path, "output is outside compiler-owned roots"));
        }
        safe(root, path)?;
        let relative = path
            .strip_prefix(root)
            .map_err(|_| error(path, "path escapes project"))?
            .to_owned();
        if !current.insert(relative) {
            return Err(error(path, "duplicate output path"));
        }
    }
    let mut stale = Vec::new();
    for relative in old.outputs {
        if relative.is_absolute()
            || relative
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(error(&manifest_path, "manifest contains an unsafe path"));
        }
        if current.contains(&relative) {
            continue;
        }
        let path = root.join(&relative);
        // Old roots can differ after config changes; leave them alone rather than
        // deleting outside the currently configured compiler-owned directories.
        if !allowed(&path) {
            continue;
        }
        safe(root, &path)?;
        stale.push(path);
    }
    if !write {
        // Everything above is validation; a check stops before the first write.
        return Ok(0);
    }
    let mut written = 0;
    for (path, contents) in files {
        written += usize::from(write_changed(root, path, contents)?);
    }
    for path in stale {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(error(&path, e)),
        }
    }
    let manifest = Manifest {
        version: 1,
        outputs: current.into_iter().collect(),
        system_startup: system_startup.clone(),
    };
    let bytes = serde_json::to_vec_pretty(&manifest).invariant("manifest serializes");
    if !fs::read(&manifest_path).is_ok_and(|existing| existing == bytes) {
        let parent = manifest_path.parent().invariant("manifest parent");
        fs::create_dir_all(parent).map_err(|e| error(parent, e))?;
        let temporary = cache.join(".manifest.json.tmp");
        safe(root, &manifest_path)?;
        safe(root, &temporary)?;
        fs::write(&temporary, &bytes).map_err(|e| error(&temporary, e))?;
        fs::rename(&temporary, &manifest_path).map_err(|e| error(&manifest_path, e))?;
    }
    Ok(written)
}
