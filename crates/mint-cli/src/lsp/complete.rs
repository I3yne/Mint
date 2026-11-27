//! `textDocument/completion` from Mint's own index.
//!
//! What is offered, and where, is decided by `mint_core::complete`; this
//! file only gathers the project's text for it and writes the answer as LSP.
//! The text is the editor's buffers where a file is open and the last
//! check's text elsewhere, so the answer does not wait for a check and does
//! not need the project to compile.
use super::features::At;
use super::server::Server;
use super::text;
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

fn kind(kind: ItemKind) -> u8 {
    match kind {
        ItemKind::Keyword => KEYWORD,
        // Zed and VS Code have no kind for an annotation; `Property` keeps
        // them apart from the keywords in the menu.
        ItemKind::ClassAnnotation | ItemKind::MemberAnnotation => PROPERTY,
        ItemKind::Class | ItemKind::Service => CLASS,
        ItemKind::Component => MODULE,
        ItemKind::Interface => INTERFACE,
        ItemKind::Event | ItemKind::Signal => EVENT,
        ItemKind::Method => METHOD,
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
fn read_sources(directory: &Path, files: &mut Vec<(PathBuf, String)>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            read_sources(&path, files);
        } else if kind.is_file()
            && path
                .extension()
                .is_some_and(|extension| extension == "mint")
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            files.push((path, mint_core::paths::normalise_text(&text)));
        }
    }
}

impl Server {
    /// Every `.mint` file of the project other than the one at `at`, as
    /// (path, text): the buffer of an open document, else the text of the
    /// last check that indexed the project, else (a project that has not
    /// been indexed since the server started, because a file in it does not
    /// parse) the files as they are on disk.
    fn other_files(&self, at: &At, src: &Path) -> Vec<(PathBuf, String)> {
        let checked = self.projects.get(&at.root).and_then(|project| {
            project
                .last
                .as_ref()
                .filter(|check| !check.sources.is_empty())
                .or(project.compiled.as_ref())
        });
        let mut files: Vec<(PathBuf, String)> = vec![];
        match checked {
            Some(check) => files.extend(
                check
                    .sources
                    .iter()
                    .map(|source| (source.path.clone(), source.text.clone())),
            ),
            None => read_sources(&at.root.join(src), &mut files),
        }
        files.retain(|(path, _)| *path != at.path && self.open_document(path).is_none());
        // Open documents: the text as it is now, also for a file that no
        // check has seen yet.
        for document in self.documents.values() {
            if document.root.as_deref() == Some(at.root.as_path()) && document.path != at.path {
                files.push((
                    document.path.clone(),
                    mint_core::paths::normalise_text(&document.text),
                ));
            }
        }
        files.sort();
        files
    }

    pub(super) fn completion(&self, params: &Value) -> Value {
        let Some(at) = self.at(params) else {
            return nothing();
        };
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
            return nothing();
        };
        // A plugin that does not load is a diagnostic of the check; here its
        // annotations are simply not offered.
        let plugins = PluginSet::load(&at.root, &config.plugins).unwrap_or_default();
        let others = self.other_files(&at, &config.src);
        let stems: Vec<String> = others.iter().map(|(path, _)| stem(path)).collect();
        let files: Vec<File<'_>> = others
            .iter()
            .zip(&stems)
            .map(|((_, text), stem)| File { stem, text })
            .collect();
        let answer = complete::complete(&Request {
            text: &at.text,
            stem: &stem(&at.path),
            line: at.line,
            column: at.column,
            default_side: config.default_side,
            files: &files,
            plugins: &plugins,
        });
        let Some(answer) = answer else {
            return nothing();
        };
        let starts = text::line_starts(&at.text);
        let content = text::line_text(&at.text, &starts, at.line - 1);
        // The typed word, from its first character to the cursor.
        let range = json!({
            "start": text::position(at.line - 1, text::character(content, answer.start, self.encoding)),
            "end": text::position(at.line - 1, text::character(content, at.column, self.encoding)),
        });
        let items: Vec<Value> = answer
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                json!({
                    "label": item.label,
                    "kind": kind(item.kind),
                    "detail": item.detail,
                    // The order of the list is the order to show.
                    "sortText": format!("{index:04}"),
                    "filterText": item.label,
                    // 1 = plain text
                    "insertTextFormat": 1,
                    "textEdit": {"range": range, "newText": item.insert},
                })
            })
            .collect();
        json!({"isIncomplete": false, "items": items})
    }
}
