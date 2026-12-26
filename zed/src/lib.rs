//! Zed extension for Mint.
//!
//! The grammar and the queries in `languages/mint` give highlighting, the
//! outline, brackets and indentation. This crate does one more thing: it
//! tells Zed how to start the Mint language server, `mint lsp`, which the
//! user installs themselves. Nothing is downloaded or bundled.
//!
//! The decisions are in `logic.rs`; this file only moves values between
//! Zed's types and that module.

mod logic;

use logic::BinarySettings;
use zed_extension_api::{
    self as zed, Command, LanguageServerId, Result, Worktree, serde_json, settings::LspSettings,
};

struct MintExtension;

/// `lsp.mint-lsp.binary` from Zed's settings, in the shape `logic` takes.
fn binary_settings(settings: Option<&LspSettings>) -> BinarySettings {
    let Some(binary) = settings.and_then(|settings| settings.binary.as_ref()) else {
        return BinarySettings::default();
    };
    let mut env: Vec<(String, String)> =
        binary.env.clone().unwrap_or_default().into_iter().collect();
    env.sort();
    BinarySettings {
        path: binary.path.clone(),
        arguments: binary.arguments.clone(),
        env,
    }
}

/// What is sent as `initializationOptions`: the user's
/// `lsp.mint-lsp.initialization_options` object, unchanged. `mint lsp` reads
/// the keys in `logic::INITIALIZATION_OPTION_KEYS` and ignores the rest.
/// Anything that is not an object is dropped, because the server would
/// ignore it anyway and an object is what the protocol expects here.
fn initialization_options(settings: Option<&LspSettings>) -> Option<serde_json::Value> {
    settings
        .and_then(|settings| settings.initialization_options.clone())
        .filter(serde_json::Value::is_object)
}

impl zed::Extension for MintExtension {
    fn new() -> Self {
        MintExtension
    }

    fn language_server_command(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Command> {
        let settings = LspSettings::for_worktree(language_server_id.as_ref(), worktree).ok();
        let command = logic::server_command(
            &binary_settings(settings.as_ref()),
            worktree.which(logic::BINARY_NAME),
            worktree.shell_env(),
        )?;
        Ok(Command {
            command: command.command,
            args: command.args,
            env: command.env,
        })
    }

    fn language_server_initialization_options(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Option<serde_json::Value>> {
        let settings = LspSettings::for_worktree(language_server_id.as_ref(), worktree).ok();
        Ok(initialization_options(settings.as_ref()))
    }

    fn language_server_workspace_configuration(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Option<serde_json::Value>> {
        // `mint lsp` does not read workspace configuration today. The user's
        // `settings` object is passed on as Zed's other extensions do, so a
        // later server version can use it without a change here.
        let settings = LspSettings::for_worktree(language_server_id.as_ref(), worktree).ok();
        Ok(settings.and_then(|settings| settings.settings))
    }
}

zed::register_extension!(MintExtension);

#[cfg(test)]
mod tests {
    use super::*;
    use zed_extension_api::settings::CommandSettings;

    fn settings(json: &str) -> LspSettings {
        serde_json::from_str(json).expect("valid LSP settings")
    }

    #[test]
    fn initialization_options_pass_through_unchanged() {
        let settings = settings(
            r#"{ "initialization_options": { "debounceMs": 300, "onChange": "all", "buildOnSave": true, "luauLsp": false, "luauDiagnostics": "on-save", "bodyCompletion": false, "luauEngine": "internal", "inlayHints": false, "rojo": "/opt/rojo", "trace": "/tmp/mint-lsp-trace.log", "future": [1, 2] } }"#,
        );
        let options = initialization_options(Some(&settings)).expect("an object");
        assert_eq!(
            options,
            serde_json::json!({ "debounceMs": 300, "onChange": "all", "buildOnSave": true, "luauLsp": false, "luauDiagnostics": "on-save", "bodyCompletion": false, "luauEngine": "internal", "inlayHints": false, "rojo": "/opt/rojo", "trace": "/tmp/mint-lsp-trace.log", "future": [1, 2] })
        );
        for key in logic::INITIALIZATION_OPTION_KEYS {
            assert!(options.get(key).is_some(), "{key} is forwarded");
        }
    }

    #[test]
    fn no_settings_means_no_initialization_options() {
        assert_eq!(initialization_options(None), None);
        assert_eq!(initialization_options(Some(&settings("{}"))), None);
    }

    #[test]
    fn initialization_options_that_are_not_an_object_are_dropped() {
        assert_eq!(
            initialization_options(Some(&settings(r#"{ "initialization_options": "fast" }"#))),
            None
        );
        assert_eq!(
            initialization_options(Some(&settings(r#"{ "initialization_options": [1] }"#))),
            None
        );
    }

    #[test]
    fn the_settings_object_is_not_mixed_into_initialization_options() {
        let settings = settings(r#"{ "settings": { "debounceMs": 1 } }"#);
        assert_eq!(initialization_options(Some(&settings)), None);
    }

    #[test]
    fn binary_settings_are_read_from_zed_settings() {
        let settings = settings(
            r#"{ "binary": { "path": "/opt/mint", "arguments": ["lsp", "--stdio"], "env": { "B": "2", "A": "1" } } }"#,
        );
        assert_eq!(
            binary_settings(Some(&settings)),
            BinarySettings {
                path: Some("/opt/mint".to_string()),
                arguments: Some(vec!["lsp".to_string(), "--stdio".to_string()]),
                env: vec![
                    ("A".to_string(), "1".to_string()),
                    ("B".to_string(), "2".to_string())
                ],
            }
        );
    }

    #[test]
    fn missing_binary_settings_are_the_defaults() {
        assert_eq!(binary_settings(None), BinarySettings::default());
        assert_eq!(
            binary_settings(Some(&settings("{}"))),
            BinarySettings::default()
        );
        let empty = LspSettings {
            binary: Some(CommandSettings {
                path: None,
                arguments: None,
                env: None,
            }),
            ..settings("{}")
        };
        assert_eq!(binary_settings(Some(&empty)), BinarySettings::default());
    }
}
