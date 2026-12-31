//! `textDocument/completion` from Mint's own index.
//!
//! What is offered, and where, is decided by `mint_core::complete`; this
//! file only gathers the project's text for it and writes the answer as LSP.
//! The text is the editor's buffers where a file is open and the last
//! check's text elsewhere, so the answer does not wait for a check and does
//! not need the project to compile.
use super::body::Want;
use super::features::At;
use super::rpc;
use super::server::Server;
use super::text;
use mint_core::complete::probe::{self, Probe};
use mint_core::complete::{self, File, ItemKind, Request};
use mint_core::plugins::PluginSet;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// LSP `CompletionItemKind`.
const METHOD: u8 = 2;
const CLASS: u8 = 7;
const INTERFACE: u8 = 8;
const MODULE: u8 = 9;
const PROPERTY: u8 = 10;
const KEYWORD: u8 = 14;
const EVENT: u8 = 23;
const FIELD: u8 = 5;
const ENUM: u8 = 13;
const STRUCT: u8 = 22;
const TYPE_PARAMETER: u8 = 25;

/// Rewrite a Mint keyword or annotation offered by completion to the
/// project's `mint.toml` spelling. Luau words are never in the table of
/// Mint keywords, so they stay unchanged.
fn renamed_keyword(syntax: &mint_core::syntax::SyntaxConfig, text: &str) -> String {
    let (prefix, rest) = text
        .strip_prefix('@')
        .map_or(("", text), |rest| ("@", rest));
    let end = rest
        .find(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
        .unwrap_or(rest.len());
    let word = &rest[..end];
    if mint_core::syntax::MINT_KEYWORDS.contains(&word)
        && syntax.keywords.contains_key(word)
    {
        format!("{prefix}{}{}", syntax.alias(word), &rest[end..])
    } else {
        text.to_owned()
    }
}

fn kind(kind: ItemKind) -> u8 {
    match kind {
        ItemKind::Keyword => KEYWORD,
        // Zed and VS Code have no kind for an annotation; `Property` keeps
        // them apart from the keywords in the menu.
        ItemKind::ClassAnnotation | ItemKind::MemberAnnotation => PROPERTY,
        ItemKind::Class | ItemKind::Service => CLASS,
        // A package is a module the generated `require` loads.
        ItemKind::Component | ItemKind::Package => MODULE,
        ItemKind::Interface => INTERFACE,
        ItemKind::Event | ItemKind::Signal => EVENT,
        ItemKind::Method => METHOD,
        ItemKind::Field => FIELD,
        ItemKind::Enum => ENUM,
        ItemKind::Struct => STRUCT,
        ItemKind::Type => TYPE_PARAMETER,
    }
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The answer for "nothing to offer". Complete, so the editor does not ask
/// again for every letter of the same word.
fn nothing() -> Value {
    json!({"isIncomplete": false, "items": []})
}

/// Every `.mint` file under `directory`, as the compiler would read it. A
/// file or directory that cannot be read is left out.
fn read_sources(root: &Path, directory: &Path, files: &mut Vec<(PathBuf, String)>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            read_sources(root, &path, files);
        } else if kind.is_file()
            && path
                .extension()
                .is_some_and(|extension| extension == "mint")
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            let original = mint_core::paths::normalise_text(&text);
            files.push((
                path.clone(),
                super::syntax::canonical_text(root, &path, &original),
            ));
        }
    }
}

impl Server {
    /// Every `.mint` file of the project other than the one at `at`, as
    /// (path, text): the buffer of an open document, else `Check::inputs` of
    /// the last check when no watched-file notification is pending, else the
    /// files as they are on disk.
    fn other_files(&self, at: &At, src: &Path) -> Vec<(PathBuf, String)> {
        let inputs = self.projects.get(&at.root).and_then(|project| {
            if project.watched_pending {
                None
            } else {
                project.last.as_ref().map(|check| &check.inputs)
            }
        });
        let mut files: Vec<(PathBuf, String)> = vec![];
        match inputs {
            Some(list) => files.extend(list.iter().cloned()),
            None => read_sources(&at.root, &at.root.join(src), &mut files),
        }
        files.retain(|(path, _)| *path != at.path && self.open_document(path).is_none());
        // Open documents: the text as it is now, also for a file that no
        // check has seen yet.
        for document in self.documents.values() {
            if document.root.as_deref() == Some(at.root.as_path()) && document.path != at.path {
                let original = mint_core::paths::normalise_text(&document.text);
                files.push((
                    document.path.clone(),
                    super::syntax::canonical_text(&at.root, &document.path, &original),
                ));
            }
        }
        files.sort();
        files
    }

    /// `textDocument/completion`. `Some` is the reply; `None` means it is
    /// sent later: the request is in a function body and luau-lsp is asked
    /// (`body.rs`).
    pub(super) fn completion(&mut self, id: &Value, params: &Value) -> Option<Value> {
        let Some(at) = self.at(params) else {
            return Some(rpc::response(id, nothing()));
        };
        let trigger_desc = match params["context"]["triggerKind"].as_u64() {
            Some(1) => "Invoked".to_owned(),
            Some(2) => format!(
                "TriggerCharacter({:?})",
                params["context"]["triggerCharacter"].as_str().unwrap_or("")
            ),
            Some(3) => "TriggerForIncompleteCompletions".to_owned(),
            Some(other) => format!("TriggerKind({other})"),
            None => "none".to_owned(),
        };
        let space_trigger = params["context"]["triggerKind"].as_u64() == Some(2)
            && params["context"]["triggerCharacter"].as_str() == Some(" ");
        let mut space_after_assign = false;
        if space_trigger {
            let starts = text::line_starts(&at.text);
            let line_content = text::line_text(&at.text, &starts, at.line - 1);
            let before_cursor: String = line_content
                .chars()
                .take(at.column.saturating_sub(1))
                .collect();
            let trimmed = before_cursor.trim_end();
            if trimmed.is_empty() {
                super::trace::trace!(
                    "completion {}:{}:{} trigger={} -> suppressed (blank space trigger)",
                    super::trace::shown(&at.path, Some(&at.root)),
                    at.line,
                    at.column,
                    trigger_desc
                );
                return Some(rpc::response(id, nothing()));
            }
            if let Some(prefix) = trimmed.strip_suffix('=') {
                space_after_assign = !prefix.ends_with(['=', '~', '<', '>']);
            }
        }
        let (items, mint_matched, probe, probe_skip) = self.own_items(&at, Want::Completion);
        if space_trigger && probe.is_some() && !space_after_assign {
            super::trace::trace!(
                "completion {}:{}:{} trigger={} -> suppressed (space trigger in probed expression)",
                super::trace::shown(&at.path, Some(&at.root)),
                at.line,
                at.column,
                trigger_desc
            );
            return Some(rpc::response(id, nothing()));
        }
        let Some(probe) = probe else {
            super::trace::trace!(
                "completion {}:{}:{} trigger={} -> {} mint item(s) (mint_context={}, no_probe={})",
                super::trace::shown(&at.path, Some(&at.root)),
                at.line,
                at.column,
                trigger_desc,
                items.len(),
                if mint_matched { "matched" } else { "unmatched" },
                probe_skip
            );
            return Some(rpc::response(
                id,
                json!({"isIncomplete": false, "items": items}),
            ));
        };
        // The buffer as the editor has it, which the probe puts back.
        let buffer = at.text.clone();
        self.body_ask(id, &at, buffer, probe, items, Want::Completion)
            .map(|items| rpc::response(id, json!({"isIncomplete": false, "items": items})))
    }

    /// `textDocument/signatureHelp`: luau-lsp's answer for the call the
    /// cursor is in, found the way completion finds its place (`body.rs`).
    /// `Some` is the reply (`null`: nothing to show); `None` means it is
    /// sent later.
    pub(super) fn signature_help(&mut self, id: &Value, params: &Value) -> Option<Value> {
        let nothing = || Some(rpc::response(id, Value::Null));
        let Some(at) = self.at(params) else {
            return nothing();
        };
        let (_, _, Some(probe), _) = self.own_items(&at, Want::Signature) else {
            return nothing();
        };
        let buffer = at.text.clone();
        self.body_ask(id, &at, buffer, probe, Vec::new(), Want::Signature)
            .map(|_| rpc::response(id, Value::Null))
    }

    /// Mint's own items at a position, whether Mint matched a completion
    /// context, the probe for luau-lsp, and why no probe was built when `None`.
    fn own_items(&self, at: &At, want: Want) -> (Vec<Value>, bool, Option<Probe>, &'static str) {
        let config = self
            .projects
            .get(&at.root)
            .and_then(|project| project.last.as_ref())
            .and_then(|check| check.config.clone())
            .or_else(|| {
                mint_core::config::Config::load(&at.root)
                    .ok()
                    .map(|(config, _)| config)
            });
        // Without a configuration the side of a file is not known, and the
        // side decides most of what fits.
        let Some(config) = config else {
            return (Vec::new(), false, None, "no_config");
        };
        // A plugin that does not load is a diagnostic of the check; here its
        // annotations are simply not offered.
        let plugins = PluginSet::load(&at.root, &config.plugins).unwrap_or_default();
        // The aliases of the mapping file, for `package` lines. A file that
        // does not load is a diagnostic of the check; here the completion
        // simply has no aliases to offer.
        let aliases: Vec<mint_core::complete::PackageAlias> =
            mint_core::packages::Mapping::load(&at.root)
                .ok()
                .flatten()
                .map(|mapping| {
                    mapping
                        .entries
                        .into_values()
                        .map(|entry| mint_core::complete::PackageAlias {
                            alias: entry.alias,
                            server: entry.realm == mint_core::packages::Realm::Server,
                        })
                        .collect()
                })
                .unwrap_or_default();
        let others = self.other_files(at, &config.src);
        let stems: Vec<String> = others.iter().map(|(path, _)| stem(path)).collect();
        let files: Vec<File<'_>> = others
            .iter()
            .zip(&stems)
            .map(|((_, text), stem)| File { stem, text })
            .collect();
        let own = stem(&at.path);
        let request = Request {
            text: &at.text,
            stem: &own,
            line: at.line,
            column: at.column,
            default_side: config.default_side,
            files: &files,
            plugins: &plugins,
            packages: &aliases,
        };
        if want == Want::Signature {
            return (
                Vec::new(),
                false,
                probe::probe_in_call(&request),
                "signature",
            );
        }
        let probe = probe::probe(&request);
        let probe_skip = if probe.is_some() {
            "probed"
        } else {
            probe::skip_reason(&request)
        };
        let Some(answer) = complete::complete(&request) else {
            return (Vec::new(), false, probe, probe_skip);
        };
        // The typed word, from its first character to its end.
        let range = self.range_at(&at, at.line, answer.start, answer.end);
        let syntax = mint_core::syntax::SyntaxConfig::load(&at.root).unwrap_or_default();
        let items: Vec<Value> = answer
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let rename = matches!(
                    item.kind,
                    ItemKind::Keyword
                        | ItemKind::ClassAnnotation
                        | ItemKind::MemberAnnotation
                );
                let label = if rename {
                    renamed_keyword(&syntax, &item.label)
                } else {
                    item.label.clone()
                };
                let insert = if rename {
                    renamed_keyword(&syntax, &item.insert)
                } else {
                    item.insert.clone()
                };
                json!({
                    "label": label,
                    "kind": kind(item.kind),
                    "detail": item.detail,
                    // The order of the list is the order to show.
                    "sortText": format!("{index:04}"),
                    "filterText": label,
                    // 1 = plain text
                    "insertTextFormat": 1,
                    "textEdit": {"range": range, "newText": insert},
                })
            })
            .collect();
        (items, true, probe, probe_skip)
    }
}
