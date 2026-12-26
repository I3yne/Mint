//! How the extension decides what to run. Plain functions over plain data:
//! nothing here knows about Zed, so the same file is compiled into the
//! repository's own tests (crates/mint-cli/tests/zed_extension.rs).

/// The id of the language server in `extension.toml`, and the key of its
/// settings in Zed: `"lsp": { "mint-lsp": { ... } }`.
pub const SERVER_ID: &str = "mint-lsp";

/// The program looked up on the user's PATH.
pub const BINARY_NAME: &str = "mint";

/// How to get the program; part of the message shown when it is missing.
pub const INSTALL_COMMAND: &str = "cargo install --path crates/mint-cli --locked";

/// The keys `mint lsp` reads from `initializationOptions`
/// (crates/mint-cli/src/lsp/server.rs). The extension forwards the user's
/// `initialization_options` unchanged; this list exists for the documentation
/// and for the test that keeps it equal to what the server reads
/// (crates/mint-cli/tests/zed_extension.rs), so the extension itself never
/// reads it.
#[cfg_attr(not(test), allow(dead_code))]
pub const INITIALIZATION_OPTION_KEYS: [&str; 10] = [
    "debounceMs",
    "onChange",
    "buildOnSave",
    "luauLsp",
    "luauDiagnostics",
    "bodyCompletion",
    "luauEngine",
    "inlayHints",
    "rojo",
    "trace",
];

/// What the user wrote under `lsp.mint-lsp.binary` in Zed's settings.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BinarySettings {
    pub path: Option<String>,
    pub arguments: Option<Vec<String>>,
    pub env: Vec<(String, String)>,
}

/// The process Zed starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerCommand {
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// Arguments when the user gives none: `mint lsp`.
pub fn default_arguments() -> Vec<String> {
    vec!["lsp".to_string()]
}

/// The command for the language server.
///
/// `binary.path` from the settings wins; otherwise `found_on_path`, which is
/// what the worktree's PATH lookup of `mint` returned. Nothing is downloaded
/// and nothing is bundled: with neither, the result is the message that tells
/// the user how to install `mint`.
///
/// The environment is the worktree's shell environment with the user's
/// `binary.env` entries on top, so `mint lsp` finds `luau-lsp` and `rojo`
/// the way a terminal in the project does.
pub fn server_command(
    settings: &BinarySettings,
    found_on_path: Option<String>,
    shell_env: Vec<(String, String)>,
) -> Result<ServerCommand, String> {
    let configured = settings
        .path
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(str::to_string);
    let command = configured
        .or_else(|| found_on_path.filter(|path| !path.trim().is_empty()))
        .ok_or_else(missing_binary_message)?;
    let args = settings.arguments.clone().unwrap_or_else(default_arguments);
    Ok(ServerCommand {
        command,
        args,
        env: merge_env(shell_env, &settings.env),
    })
}

/// `base` with every entry of `overrides` replacing the entry of the same
/// name, or added at the end. Order is kept so the result is stable.
pub fn merge_env(
    mut base: Vec<(String, String)>,
    overrides: &[(String, String)],
) -> Vec<(String, String)> {
    for (name, value) in overrides {
        match base.iter_mut().find(|(existing, _)| existing == name) {
            Some(entry) => entry.1 = value.clone(),
            None => base.push((name.clone(), value.clone())),
        }
    }
    base
}

/// Shown by Zed when the server cannot be started because `mint` is missing.
pub fn missing_binary_message() -> String {
    format!(
        "`{BINARY_NAME}` was not found on PATH, so the Mint language server cannot start. \
         Install it from a clone of the Mint repository with `{INSTALL_COMMAND}`, \
         or set \"lsp\": {{ \"{SERVER_ID}\": {{ \"binary\": {{ \"path\": \"/path/to/mint\" }} }} }} \
         in Zed's settings. Highlighting and the outline work without it."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(name: &str, value: &str) -> (String, String) {
        (name.to_string(), value.to_string())
    }

    #[test]
    fn mint_on_path_runs_mint_lsp() {
        let command = server_command(
            &BinarySettings::default(),
            Some("/home/me/.cargo/bin/mint".to_string()),
            vec![pair("PATH", "/usr/bin")],
        );
        assert_eq!(
            command,
            Ok(ServerCommand {
                command: "/home/me/.cargo/bin/mint".to_string(),
                args: vec!["lsp".to_string()],
                env: vec![pair("PATH", "/usr/bin")],
            })
        );
    }

    #[test]
    fn missing_mint_gives_the_install_hint() {
        let error = server_command(&BinarySettings::default(), None, Vec::new())
            .expect_err("no mint on PATH and no configured path");
        assert_eq!(error, missing_binary_message());
        assert!(
            error.contains("cargo install --path crates/mint-cli --locked"),
            "{error}"
        );
        assert!(error.contains("`mint` was not found on PATH"), "{error}");
        assert!(error.contains("\"mint-lsp\""), "{error}");
        assert!(error.contains("\"binary\": { \"path\""), "{error}");
        assert!(
            !error.contains('\n'),
            "one line, so Zed's log keeps it together"
        );
    }

    #[test]
    fn an_empty_lookup_result_counts_as_missing() {
        let error = server_command(
            &BinarySettings::default(),
            Some("  ".to_string()),
            Vec::new(),
        );
        assert_eq!(error, Err(missing_binary_message()));
    }

    #[test]
    fn a_configured_path_wins_over_path_lookup() {
        let settings = BinarySettings {
            path: Some("/opt/mint/mint".to_string()),
            ..Default::default()
        };
        let command = server_command(&settings, Some("/usr/bin/mint".to_string()), Vec::new())
            .expect("configured path");
        assert_eq!(command.command, "/opt/mint/mint");
        assert_eq!(command.args, vec!["lsp".to_string()]);
    }

    #[test]
    fn a_configured_path_works_without_mint_on_path() {
        let settings = BinarySettings {
            path: Some("C:\\tools\\mint.exe".to_string()),
            ..Default::default()
        };
        let command = server_command(&settings, None, Vec::new()).expect("configured path");
        assert_eq!(command.command, "C:\\tools\\mint.exe");
    }

    #[test]
    fn a_blank_configured_path_falls_back_to_path_lookup() {
        let settings = BinarySettings {
            path: Some("   ".to_string()),
            ..Default::default()
        };
        let command = server_command(&settings, Some("/usr/bin/mint".to_string()), Vec::new())
            .expect("mint on PATH");
        assert_eq!(command.command, "/usr/bin/mint");
        assert_eq!(
            server_command(&settings, None, Vec::new()),
            Err(missing_binary_message())
        );
    }

    #[test]
    fn configured_arguments_replace_the_default() {
        let settings = BinarySettings {
            arguments: Some(vec!["lsp".to_string(), "--stdio".to_string()]),
            ..Default::default()
        };
        let command =
            server_command(&settings, Some("mint".to_string()), Vec::new()).expect("mint on PATH");
        assert_eq!(command.args, vec!["lsp".to_string(), "--stdio".to_string()]);
        // An empty list is the user's choice too; it is not replaced.
        let settings = BinarySettings {
            arguments: Some(Vec::new()),
            ..Default::default()
        };
        let command =
            server_command(&settings, Some("mint".to_string()), Vec::new()).expect("mint on PATH");
        assert!(command.args.is_empty());
    }

    #[test]
    fn configured_env_goes_on_top_of_the_shell_env() {
        let settings = BinarySettings {
            env: vec![pair("PATH", "/opt/luau:/usr/bin"), pair("MINT_LOG", "1")],
            ..Default::default()
        };
        let shell = vec![pair("HOME", "/home/me"), pair("PATH", "/usr/bin")];
        let command =
            server_command(&settings, Some("mint".to_string()), shell).expect("mint on PATH");
        assert_eq!(
            command.env,
            vec![
                pair("HOME", "/home/me"),
                pair("PATH", "/opt/luau:/usr/bin"),
                pair("MINT_LOG", "1")
            ]
        );
    }

    #[test]
    fn merge_env_keeps_order_and_the_last_override() {
        let merged = merge_env(
            vec![pair("A", "1"), pair("B", "2")],
            &[pair("B", "3"), pair("C", "4"), pair("B", "5")],
        );
        assert_eq!(merged, vec![pair("A", "1"), pair("B", "5"), pair("C", "4")]);
    }

    #[test]
    fn the_option_keys_are_distinct() {
        let mut keys = INITIALIZATION_OPTION_KEYS.to_vec();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), INITIALIZATION_OPTION_KEYS.len());
    }
}
