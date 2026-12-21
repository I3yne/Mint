//! Tool detection, shared by `mint setup`, `mint doctor` and `mint packages`.
//!
//! One module, one job: find the external programs a Mint command starts (or
//! whose absence the owner cares about), probe them with `--version` and
//! report. Nothing here installs, downloads, writes or edits anything; the
//! only processes started are the tools themselves, with their version flag,
//! under a timeout.
//!
//! Exit codes are decided by the caller; this module only reports. The
//! semantics the callers share (Round 13, M5; logged in docs/DECISIONS.md):
//!
//! - `found`: on PATH (or, for `mint doctor`'s luau-lsp, at the `mint.config`
//!   `analyzer` path) and `--version` exited `0` within the timeout.
//! - `missing`: not on PATH. For a required tool this is a finding (exit 1).
//! - `unusable`: on PATH but `--version` failed or timed out. Also a finding.
//! - a version that differs from `mint doctor`'s pin is reported, never an
//!   error here: `setup` says what is, `doctor` enforces the pin.
//!
//! Sources for every install line are named next to the line; none of those
//! commands was run in this sandbox (labelled "not run here" in the output).

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// A tool `mint setup` reports on.
pub(crate) struct ToolSpec {
    /// The program name looked up on PATH (also the display name).
    pub name: &'static str,
    /// Required = a core command needs it; optional = some feature, or only
    /// to build Mint from source, or only for packages.
    pub required: bool,
    /// Which Mint commands need it (for the "needed by" column).
    pub commands: &'static [&'static str],
    /// `mint doctor`'s pinned version, informational here.
    pub pinned: Option<&'static str>,
    /// How to get it, from the official docs; shown only when missing.
    pub install: &'static [InstallOption],
}

/// What an install route needs before it works.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Prerequisite {
    None,
    Rokit,
    Cargo,
}

impl Prerequisite {
    pub(crate) fn name(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Rokit => Some("rokit"),
            Self::Cargo => Some("cargo"),
        }
    }
}

pub(crate) struct InstallOption {
    /// Short label, e.g. "GitHub Releases".
    pub label: &'static str,
    pub prerequisite: Prerequisite,
    /// The commands, shown verbatim.
    pub lines: &'static [&'static str],
    /// The official source the route comes from.
    pub source: &'static str,
}

/// Every tool `mint setup` reports, in output order: required first.
pub(crate) const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "luau-lsp",
        required: true,
        commands: &["check", "lsp", "doctor"],
        pinned: Some("1.70.1"),
        install: &[
            InstallOption {
                label: "GitHub Releases (pre-built binaries)",
                prerequisite: Prerequisite::None,
                lines: &[
                    "# download `luau-lsp-<target>.zip` for your system from:",
                    "#   https://github.com/JohnnyMorganz/luau-lsp/releases",
                    "# targets published with the latest release (fetched 2026-12-01):",
                    "#   luau-lsp-linux-x86_64.zip  luau-lsp-linux-arm64.zip",
                    "#   luau-lsp-macos.zip         luau-lsp-win64.zip",
                    "unzip the archive and put the `luau-lsp` binary on PATH",
                    "(or point mint.config's `analyzer` at the binary directly)",
                ],
                source: "github.com/JohnnyMorganz/luau-lsp (README \"Standalone\" + the Releases page; fetched 2026-12-01)",
            },
            InstallOption {
                label: "From source (needs CMake and a C++ toolchain)",
                prerequisite: Prerequisite::None,
                lines: &[
                    "cmake .. -DCMAKE_BUILD_TYPE=Release",
                    "cmake --build . --target Luau.LanguageServer.CLI --config Release",
                ],
                source: "github.com/JohnnyMorganz/luau-lsp (README, building section; fetched 2026-12-01)",
            },
        ],
    },
    ToolSpec {
        name: "rojo",
        required: false,
        commands: &[
            "rojo build / Studio sync; check and lsp only when `rojo` is set to the program",
        ],
        pinned: Some("7.7.1"),
        install: &[
            InstallOption {
                label: "Rokit (the Rojo docs list this route first)",
                prerequisite: Prerequisite::Rokit,
                lines: &["rokit add rojo-rbx/rojo", "rokit install"],
                source: "rojo.space/docs/getting-started/installation (fetched 2026-12-01)",
            },
            InstallOption {
                label: "GitHub Releases (pre-built binaries)",
                prerequisite: Prerequisite::None,
                lines: &[
                    "# download the binary for your system from:",
                    "#   https://github.com/rojo-rbx/rojo/releases",
                    "# put the `rojo` binary on PATH",
                ],
                source: "rojo.space/docs/getting-started/installation (fetched 2026-12-01)",
            },
            InstallOption {
                label: "crates.io (compiles Rojo from source)",
                prerequisite: Prerequisite::Cargo,
                lines: &["cargo install rojo --version ^7"],
                source: "rojo.space/docs/getting-started/installation (fetched 2026-12-01)",
            },
        ],
    },
    ToolSpec {
        name: "rustc",
        required: false,
        commands: &["(nothing; building Mint from source only)"],
        pinned: None,
        install: &[InstallOption {
            label: "rustup (installs the toolchain, and cargo)",
            prerequisite: Prerequisite::None,
            lines: &["curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"],
            source: "Rustup user guide, doc/user-guide/src/installation/index.md (github.com/rust-lang/rustup.rs; fetched 2026-12-01); www.rust-lang.org/tools/install is unreachable from this sandbox",
        }],
    },
    ToolSpec {
        name: "cargo",
        required: false,
        commands: &["(nothing; building Mint or cargo-installing tools)"],
        pinned: None,
        install: &[InstallOption {
            label: "rustup (this is how cargo is installed)",
            prerequisite: Prerequisite::None,
            lines: &["curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"],
            source: "Rustup user guide, doc/user-guide/src/installation/index.md (github.com/rust-lang/rustup.rs; fetched 2026-12-01); www.rust-lang.org/tools/install is unreachable from this sandbox",
        }],
    },
    ToolSpec {
        name: "rokit",
        required: false,
        commands: &["(nothing; installs and pins the tools above)"],
        pinned: None,
        install: &[
            InstallOption {
                label: "Install script (macOS and Linux)",
                prerequisite: Prerequisite::None,
                lines: &[
                    "curl -sSf https://raw.githubusercontent.com/rojo-rbx/rokit/main/scripts/install.sh | bash",
                ],
                source: "github.com/rojo-rbx/rokit (README, \"Installation\"; fetched 2026-12-01)",
            },
            InstallOption {
                label: "Install script (Windows, PowerShell)",
                prerequisite: Prerequisite::None,
                lines: &[
                    "Invoke-RestMethod https://raw.githubusercontent.com/rojo-rbx/rokit/main/scripts/install.ps1 | Invoke-Expression",
                ],
                source: "github.com/rojo-rbx/rokit (README, \"Installation\"; fetched 2026-12-01)",
            },
            InstallOption {
                label: "From source",
                prerequisite: Prerequisite::Cargo,
                lines: &["cargo install rokit --locked", "rokit self-install"],
                source: "github.com/rojo-rbx/rokit (README, \"Installing from source\"; fetched 2026-12-01)",
            },
        ],
    },
    ToolSpec {
        name: "wally",
        required: false,
        commands: &["(nothing; installing Roblox packages; Mint never runs it)"],
        pinned: None,
        install: &[
            InstallOption {
                label: "Rokit (Wally's docs call this the preferred route)",
                prerequisite: Prerequisite::Rokit,
                lines: &[
                    "rokit init",
                    "rokit add wally        # in your project, or:",
                    "rokit add --global wally",
                ],
                source: "github.com/UpliftGames/wally (README, \"Installation\"; fetched 2026-12-01)",
            },
            InstallOption {
                label: "GitHub Releases (pre-built binaries)",
                prerequisite: Prerequisite::None,
                lines: &[
                    "# download the binary for your system from:",
                    "#   https://github.com/UpliftGames/wally/releases",
                ],
                source: "github.com/UpliftGames/wally (README, \"From GitHub\"; fetched 2026-12-01)",
            },
            InstallOption {
                label: "From source",
                prerequisite: Prerequisite::Cargo,
                lines: &["cargo install --locked --path ."],
                source: "github.com/UpliftGames/wally (README, \"From Source\"; fetched 2026-12-01; Wally is tested with Rust 1.98.1 or newer)",
            },
        ],
    },
    ToolSpec {
        name: "lune",
        required: false,
        commands: &["(nothing; running `mint build --target lune` output)"],
        pinned: None,
        install: &[
            InstallOption {
                label: "Rokit (the Lune docs' preferred route)",
                prerequisite: Prerequisite::Rokit,
                lines: &[
                    "rokit add lune",
                    "rokit update lune      # to upgrade later",
                ],
                source: "lune-org.github.io/docs/getting-started/1-installation (fetched 2026-12-01)",
            },
            InstallOption {
                label: "GitHub Releases (pre-built binaries)",
                prerequisite: Prerequisite::None,
                lines: &[
                    "# download the binary for your system from:",
                    "#   https://github.com/lune-org/lune/releases",
                ],
                source: "lune-org.github.io/docs/getting-started/1-installation (fetched 2026-12-01)",
            },
            InstallOption {
                label: "crates.io (compiles Lune from source)",
                prerequisite: Prerequisite::Cargo,
                lines: &["cargo install lune --locked"],
                source: "lune-org.github.io/docs/getting-started/1-installation (fetched 2026-12-01)",
            },
        ],
    },
];

/// The outcome for one tool.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Status {
    /// On PATH (or at the given absolute path) and `--version` exited 0.
    Found,
    /// Not on PATH.
    Missing,
    /// On PATH but `--version` failed or timed out.
    Unusable(String),
}

impl Status {
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::Found => "found",
            Self::Missing => "missing",
            Self::Unusable(_) => "unusable",
        }
    }
}

/// The detection result for one tool.
pub(crate) struct Detection {
    pub spec: &'static ToolSpec,
    pub status: Status,
    pub path: Option<PathBuf>,
    /// The trimmed first line of `--version` output, when it ran.
    pub version: Option<String>,
}

/// Find `name` on `PATH` (PATHEXT-aware on Windows), checking that the
/// entry is a file. Does not run anything.
pub(crate) fn find_on_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    find_in_path_var(&path_var, name, std::env::consts::OS)
}

fn find_in_path_var(path_var: &std::ffi::OsStr, name: &str, os: &str) -> Option<PathBuf> {
    let extensions: Vec<String> = if os == "windows" {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned())
            .split(';')
            .map(|ext| ext.trim().to_ascii_lowercase())
            .filter(|ext| !ext.is_empty())
            .collect()
    } else {
        Vec::new()
    };
    for directory in std::env::split_paths(path_var) {
        if directory.as_os_str().is_empty() {
            continue;
        }
        let direct = directory.join(name);
        if is_executable(&direct, os) {
            return Some(direct);
        }
        for extension in &extensions {
            let candidate = directory.join(format!("{name}{extension}"));
            if is_executable(&candidate, os) {
                return Some(candidate);
            }
        }
    }
    None
}

fn is_executable(path: &Path, os: &str) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if os != "windows" {
            return std::fs::metadata(path)
                .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
                .unwrap_or(false);
        }
    }
    let _ = os;
    true
}

/// Run `path --version` with a timeout and return the trimmed first line of
/// its standard output (or standard error, when that is all it prints).
pub(crate) fn probe_version(path: &Path) -> Result<String, String> {
    let mut child = Command::new(path)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let deadline = Instant::now() + PROBE_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let output = child
                    .wait_with_output()
                    .map_err(|error| error.to_string())?;
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                let text = if stdout.trim().is_empty() {
                    stderr
                } else {
                    stdout
                };
                let first = text.lines().next().unwrap_or_default().trim().to_owned();
                if output.status.success() {
                    return Ok(first);
                }
                return Err(first);
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("timed out after {}s", PROBE_TIMEOUT.as_secs()));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

/// Detect one tool. `path` forces an absolute location instead of PATH.
pub(crate) fn detect(spec: &'static ToolSpec) -> Detection {
    match find_on_path(spec.name) {
        Some(path) => detect_at(spec, path),
        None => Detection {
            spec,
            status: Status::Missing,
            path: None,
            version: None,
        },
    }
}

pub(crate) fn detect_at(spec: &'static ToolSpec, path: PathBuf) -> Detection {
    match probe_version(&path) {
        Ok(version) => Detection {
            spec,
            status: Status::Found,
            path: Some(path),
            version: Some(version),
        },
        Err(reason) => Detection {
            spec,
            status: Status::Unusable(reason),
            path: Some(path),
            version: None,
        },
    }
}

/// Detect every tool in [`TOOLS`], in order.
pub(crate) fn detect_all() -> Vec<Detection> {
    TOOLS.iter().map(detect).collect()
}

/// `true` when the probed version line contains the pin (same comparison
/// `mint doctor` uses: split on non-digit/dot, look for the pin).
pub(crate) fn version_matches_pin(version: &str, pin: &str) -> bool {
    version
        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .any(|part| part == pin)
}

/// The `(major, minor)` of the first dotted numeric token in `text`
/// (`"Rojo 7.7.0"` → `(7, 7)`). A token longer than `major.minor.patch`
/// or with a non-numeric component is not a version. No version tokens at
/// all → `None`.
fn major_minor(text: &str) -> Option<(u64, u64)> {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .find_map(|part| {
            let numbers: Vec<&str> = part.split('.').collect();
            if numbers.len() < 2 || numbers.len() > 3 {
                return None;
            }
            if numbers.iter().any(|number| {
                number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit())
            }) {
                return None;
            }
            Some((numbers[0].parse().ok()?, numbers[1].parse().ok()?))
        })
}

/// The expectation text shared by `mint doctor` (error) and `mint setup`
/// (note): for rojo only, the tolerance window is named so the message
/// does not imply strict equality; everything else names the pin.
pub(crate) fn pin_expectation(tool: &str, pin: &str) -> String {
    if tool == "rojo" {
        format!("{pin} (same major, second number within 3)")
    } else {
        pin.to_owned()
    }
}

/// `true` when `version` satisfies a pinned tool. `luau-lsp` must match
/// exactly; for `rojo` only, the same major with the second number within
/// 3 of the pin's second number satisfies (D192) — the patch number is
/// irrelevant to Rojo's compatibility, and a strict equality refused the
/// 7.7.0 that `tools/` carries while pinning 7.7.1. Every other tool is
/// exact, like `version_matches_pin`.
pub(crate) fn version_matches_tool_pin(tool: &str, version: &str, pin: &str) -> bool {
    if tool != "rojo" {
        return version_matches_pin(version, pin);
    }
    match (major_minor(version), major_minor(pin)) {
        (Some((found_major, found_minor)), Some((pin_major, pin_minor))) => {
            found_major == pin_major && found_minor.abs_diff(pin_minor) <= 3
        }
        _ => false,
    }
}
