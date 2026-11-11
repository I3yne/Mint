//! Line-preserving generated-to-source locations. Columns are Unicode scalar
//! positions, matching the compiler's diagnostics; edits anchor synthetic text
//! to the source span that produced it.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceMap {
    pub source: String,
    pub version: u32,
    pub line_count: usize,
    /// Entries are [line, output-column, source-minus-output column].
    pub edits: Vec<[i64; 3]>,
    pub generated: Vec<GeneratedRange>,
    /// Whole generated lines that belong to one source line, overriding both
    /// `edits` and `generated`.
    ///
    /// `edits` cannot express this: a line whose text was inserted wholesale
    /// (the generated replication descriptor, which is spliced into the
    /// prologue above every source line) has no source span to anchor to, and
    /// `generated` only covers lines past the end of the source. Both would
    /// blame such a line on line 1. Skipped when empty so existing maps are
    /// byte-identical.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remap: Vec<(usize, usize)>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedRange {
    pub start: usize,
    pub end: usize,
    #[serde(rename = "ref")]
    pub reference: String,
    pub map_to: usize,
}
impl SourceMap {
    pub fn from_offsets(
        source_path: String,
        source: &str,
        output: &str,
        offsets: &[usize],
        class: &crate::skeleton::ParsedClass,
    ) -> Self {
        let line_count = source.lines().count();
        let mut edits = Vec::new();
        let mut positions = vec![(1usize, 1usize); source.len() + 1];
        let (mut line, mut column) = (1, 1);
        for (byte, ch) in source.char_indices() {
            for pos in &mut positions[byte..byte + ch.len_utf8()] {
                *pos = (line, column);
            }
            if ch == '\n' {
                line += 1;
                column = 1;
            } else {
                column += 1;
            }
        }
        positions[source.len()] = (line, column);
        let (mut out_line, mut out_column, mut previous_delta) = (1, 1, 0i64);
        for (byte, ch) in output.char_indices() {
            if out_line > line_count {
                break;
            }
            if ch == '\n' {
                out_line += 1;
                out_column = 1;
                previous_delta = 0;
                continue;
            }
            if let Some(&source_byte) = offsets.get(byte) {
                let (source_line, source_column) = positions[source_byte.min(source.len())];
                let source_column = if source_line == out_line {
                    source_column
                } else {
                    1
                };
                let delta = source_column as i64 - out_column as i64;
                if delta != previous_delta {
                    edits.push([out_line as i64, out_column as i64, delta]);
                    previous_delta = delta;
                }
            }
            out_column += 1;
        }
        let mut generated = Vec::new();
        let name = &class.header.schema.name;
        let blame = class
            .functions
            .iter()
            .find(|f| f.name == "_init")
            .map(|f| f.line)
            .or_else(|| class.header.schema.fields.first().map(|f| f.line))
            .unwrap_or(1);
        let output_lines = output.lines().count();
        if output_lines > line_count {
            let mut start = line_count + 1;
            let mut reference = format!("{name}.generated");
            let mut map_to = 1;
            for (index, text) in output.lines().enumerate().skip(line_count) {
                let n = index + 1;
                if let Some(rest) = text.strip_prefix(&format!("function {name}.")) {
                    if n > start {
                        generated.push(GeneratedRange {
                            start,
                            end: n - 1,
                            reference,
                            map_to,
                        });
                    }
                    reference = format!("{name}.{}", rest.split('(').next().unwrap_or("generated"));
                    map_to = if reference.ends_with(".new") {
                        blame
                    } else {
                        1
                    };
                    start = n;
                }
            }
            generated.push(GeneratedRange {
                start,
                end: output_lines,
                reference,
                map_to,
            });
        }
        Self {
            source: source_path,
            version: 1,
            line_count,
            edits,
            generated,
            remap: Vec::new(),
        }
    }
    /// Assign one generated line to its source declaration without overlapping ranges.
    pub fn map_generated_line(&mut self, line: usize, source_line: usize, reference: String) {
        let mut result = Vec::new();
        for range in self.generated.drain(..) {
            if line < range.start || line > range.end {
                result.push(range);
                continue;
            }
            if range.start < line {
                result.push(GeneratedRange {
                    start: range.start,
                    end: line - 1,
                    reference: range.reference.clone(),
                    map_to: range.map_to,
                });
            }
            result.push(GeneratedRange {
                start: line,
                end: line,
                reference: reference.clone(),
                map_to: source_line,
            });
            if line < range.end {
                result.push(GeneratedRange {
                    start: line + 1,
                    end: range.end,
                    reference: range.reference,
                    map_to: range.map_to,
                });
            }
        }
        self.generated = result;
    }
    /// Point one generated line at a source declaration, overriding everything
    /// else the map would say about it. Unlike [`Self::map_generated_line`] this
    /// works for a line inside the file rather than only past its end, which is
    /// what a line inserted *above* the body needs.
    pub fn remap_line(&mut self, line: usize, source_line: usize) {
        self.remap.push((line, source_line));
    }
    pub fn lookup(&self, line: usize, column: usize) -> Option<(usize, usize)> {
        if line == 0 || column == 0 {
            return None;
        }
        // A line explicitly assigned to a source line beats both the column
        // edits and the generated-range fallback: whoever assigned it knew which
        // declaration produced it, and neither of those can see an insertion
        // that sits inside the file.
        if let Some(&(_, source_line)) = self.remap.iter().find(|(generated, _)| *generated == line)
        {
            return Some((source_line, 1));
        }
        if line > self.line_count {
            return self
                .generated
                .iter()
                .find(|range| range.start <= line && line <= range.end)
                .map(|range| (range.map_to, 1));
        }
        let mut delta = 0;
        for [l, c, d] in &self.edits {
            if *l as usize > line || (*l as usize == line && *c as usize > column) {
                break;
            }
            if *l as usize == line {
                delta = *d;
            }
        }
        Some((line, (column as i64 + delta).max(1) as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{codegen, config::Side};
    use std::path::Path;
    #[test]
    fn edits_map_inserted_prefixes_and_multiple_changes_on_a_line() {
        let source = "--!strict\nvar hp := 1\nfunc F()\n  print(hp, hp)\nend\n";
        let (out, class, offsets) =
            codegen::compile_mapped(Path::new("A.mint"), source, Some(Side::Shared)).unwrap();
        let map = SourceMap::from_offsets("src/A.mint".into(), source, &out, &offsets, &class);
        let line = out.lines().nth(3).unwrap();
        let first = line.find("hp").unwrap() + 1;
        let second = line.rfind("hp").unwrap() + 1;
        assert_eq!(map.lookup(4, first), Some((4, 9)));
        assert_eq!(map.lookup(4, second), Some((4, 13)));
        assert_eq!(map.lookup(1, 1), Some((1, 1)));
        assert!(
            map.generated
                .iter()
                .any(|r| r.reference == "A.new" && r.map_to == 2)
        );
        assert!(out.lines().count() >= source.lines().count());
    }
    #[test]
    fn unicode_columns_are_character_based() {
        let source = "var hp := 1\nfunc F()\n  print('😀', hp)\nend\n";
        let (out, class, offsets) =
            codegen::compile_mapped(Path::new("A.mint"), source, Some(Side::Shared)).unwrap();
        let map = SourceMap::from_offsets("src/A.mint".into(), source, &out, &offsets, &class);
        let out_line = out.lines().nth(2).unwrap();
        let out_col = out_line[..out_line.find("hp").unwrap()].chars().count() + 1;
        let source_line = source.lines().nth(2).unwrap();
        let source_col = source_line[..source_line.find("hp").unwrap()]
            .chars()
            .count()
            + 1;
        assert_eq!(map.lookup(3, out_col), Some((3, source_col)));
    }
    #[test]
    fn a_remapped_line_wins_over_the_column_edits() {
        // The prologue carries the replication descriptor, and every byte of it
        // anchors to the top of the source. A remap is how the build replaces
        // that with the declaration that produced the text. `edits` alone cannot
        // express it: its delta is a *column* correction, so `lookup(1, 1)`
        // would answer 1 no matter what was inserted there.
        // A plain class: this is about where a generated line points, which is
        // independent of what produced it. `@replicated` would need the plugin
        // here, and the build-level test covers the wiring from the descriptor
        // to the field line.
        let source = "--!strict\n@server\nclassName Enemy\n\nvar hp: number = 100\n";
        let (out, class, offsets) =
            codegen::compile_mapped(Path::new("Enemy.mint"), source, Some(Side::Server)).unwrap();
        let mut map =
            SourceMap::from_offsets("src/Enemy.mint".into(), source, &out, &offsets, &class);
        // `--!strict` keeps line 1; the spliced prologue is line 2. The prologue
        // anchors to its insert point, which is the start of line 2 (`@server`),
        // not to the top of the file: the directive above it is a separate line
        // and must keep pointing at itself.
        assert_eq!(out.lines().next(), Some("--!strict"));
        assert_eq!(map.lookup(2, 1), Some((2, 1)));
        assert!(out.lines().nth(1).unwrap().starts_with("local Enemy = {}"));
        map.remap_line(2, 5);
        assert_eq!(map.lookup(2, 1), Some((5, 1)));
        // A column inside the remapped line resolves to the start of the source
        // line: the whole line belongs to that declaration.
        assert_eq!(map.lookup(2, 40), Some((5, 1)));
        // The directive itself is not swallowed by the remap.
        assert_eq!(map.lookup(1, 1), Some((1, 1)));
        // An empty remap must not change the serialized map, so a project that
        // does not replicate keeps byte-identical artifacts.
        let empty =
            SourceMap::from_offsets("src/Enemy.mint".into(), source, &out, &offsets, &class);
        assert!(!serde_json::to_string(&empty).unwrap().contains("remap"));
    }
}
