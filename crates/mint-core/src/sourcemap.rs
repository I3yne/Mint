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
    pub fn lookup(&self, line: usize, column: usize) -> Option<(usize, usize)> {
        if line == 0 || column == 0 {
            return None;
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
}
