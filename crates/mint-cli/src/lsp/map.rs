//! Positions between a `.mint` file and the module generated for it.
//!
//! Generated code keeps the lines of the source: line `n` of the output is
//! what line `n` of the source became, and lines past the end of the source
//! are code generated for one declaration. On a line, the source map records
//! where the output columns shift against the source columns.
//!
//! A column the map gives is trusted only when the text agrees: the word at
//! the generated position must be the word at the source position. Where
//! Mint rewrote the text (a `var` line, a `func` signature, the prologue on
//! line 1) the words differ, and the answer is the declaration's line, or
//! nothing, never a column inside text that only looks related.
//!
//! Lines and columns are 1-based; columns count Unicode scalars, as in the
//! compiler's diagnostics.
use mint_core::sourcemap::SourceMap;

/// Where a generated position is in the source.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Place {
    /// Text the author wrote: source line and column.
    Exact(usize, usize),
    /// Code Mint generated for the declaration on this source line.
    Declaration(usize),
    /// The map says nothing about the position.
    Nowhere,
}

/// One file pair: the checked source, the output, and the map between them.
pub struct Pair<'a> {
    pub map: &'a SourceMap,
    source: Vec<&'a str>,
    generated: Vec<&'a str>,
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// The word around `column` on `line` and the column it starts at. A
/// position on punctuation is the single character there.
fn word_at(line: &str, column: usize) -> Option<(usize, String)> {
    let chars: Vec<char> = line.chars().collect();
    let at = column.checked_sub(1)?;
    let here = *chars.get(at)?;
    if !is_word(here) {
        return (!here.is_whitespace()).then(|| (column, here.to_string()));
    }
    let mut start = at;
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    let mut end = at + 1;
    while end < chars.len() && is_word(chars[end]) {
        end += 1;
    }
    Some((start + 1, chars[start..end].iter().collect()))
}

impl<'a> Pair<'a> {
    pub fn new(map: &'a SourceMap, source: &'a str, generated: &'a str) -> Self {
        Self {
            map,
            source: source.lines().collect(),
            generated: generated.lines().collect(),
        }
    }

    pub fn source_line(&self, line: usize) -> &'a str {
        line.checked_sub(1)
            .and_then(|at| self.source.get(at).copied())
            .unwrap_or("")
    }

    pub fn generated_line(&self, line: usize) -> &'a str {
        line.checked_sub(1)
            .and_then(|at| self.generated.get(at).copied())
            .unwrap_or("")
    }

    /// The line of the class declaration: `className`, else the first line.
    pub fn class_line(&self) -> usize {
        self.source
            .iter()
            .position(|line| line.trim_start().starts_with("className"))
            .map_or(1, |at| at + 1)
    }

    /// Whether the word at a generated position is the word at a source
    /// position, at the same offset inside it.
    fn same_word(&self, generated: (usize, usize), source: (usize, usize)) -> bool {
        let there = word_at(self.generated_line(generated.0), generated.1);
        let here = word_at(self.source_line(source.0), source.1);
        match (there, here) {
            (Some((there_start, there_word)), Some((here_start, here_word))) => {
                there_word == here_word && generated.1 - there_start == source.1 - here_start
            }
            _ => false,
        }
    }

    /// Where the generated position `(line, column)` is in the source.
    pub fn to_source(&self, line: usize, column: usize) -> Place {
        let Some((source_line, source_column)) = self.map.lookup(line, column) else {
            return Place::Nowhere;
        };
        let rewritten = line > self.map.line_count
            || self
                .map
                .remap
                .iter()
                .any(|(generated, _)| *generated == line);
        if !rewritten && self.same_word((line, column), (source_line, source_column)) {
            Place::Exact(source_line, source_column)
        } else if source_line >= 1 && source_line <= self.source.len().max(1) {
            // The map sends code that no member stands for (the module
            // prologue, `is`, `cast`) to line 1, which may be a comment or
            // an annotation: the declaration that stands for it is the class.
            Place::Declaration(source_line.max(self.class_line()))
        } else {
            Place::Nowhere
        }
    }

    /// The generated position of the source position `(line, column)`, when
    /// the text there went into the output unchanged.
    pub fn to_generated(&self, line: usize, column: usize) -> Option<(usize, usize)> {
        if line == 0 || column == 0 || line > self.map.line_count {
            return None;
        }
        if self
            .map
            .remap
            .iter()
            .any(|(generated, _)| *generated == line)
        {
            return None;
        }
        // The stretches of this output line and their shift (source column
        // minus output column). Before the first recorded edit the shift is 0.
        let mut stretches: Vec<(i64, i64)> = vec![(1, 0)];
        for [edit_line, output_column, shift] in &self.map.edits {
            if *edit_line == line as i64 {
                stretches.push(((*output_column).max(1), *shift));
            }
        }
        for (index, (start, shift)) in stretches.iter().enumerate() {
            let end = stretches.get(index + 1).map_or(i64::MAX, |next| next.0);
            let output = column as i64 - shift;
            if output < *start || output >= end {
                continue;
            }
            let output = output as usize;
            if self.same_word((line, output), (line, column)) {
                return Some((line, output));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mint_core::{codegen, config::Side};
    use std::path::Path;

    const SOURCE: &str = "className Hero\nvar hp: number = 1\nvar name: string = \"é\"\nfunc Heal(amount: number): number\n    hp += amount\n    local text = name .. tostring(hp)\n    return hp\nend\n";

    fn compiled() -> (SourceMap, String) {
        let (output, class, offsets) =
            codegen::compile_mapped(Path::new("Hero.mint"), SOURCE, Some(Side::Shared)).unwrap();
        let map =
            SourceMap::from_offsets("src/Hero.mint".into(), SOURCE, &output, &offsets, &class);
        (map, output)
    }

    fn column_of(line: &str, needle: &str) -> usize {
        line[..line.find(needle).unwrap()].chars().count() + 1
    }

    #[test]
    fn words_in_a_body_map_both_ways() {
        let (map, output) = compiled();
        let pair = Pair::new(&map, SOURCE, &output);
        // Every identifier of the body lines 5 to 7, each occurrence.
        let mut checked = 0;
        for line in 5..=7 {
            let text = pair.source_line(line);
            let chars: Vec<char> = text.chars().collect();
            for (at, ch) in chars.iter().enumerate() {
                if !is_word(*ch) {
                    continue;
                }
                let column = at + 1;
                let Some(generated) = pair.to_generated(line, column) else {
                    panic!(
                        "{line}:{column} ({ch}) does not map; output line: {}",
                        pair.generated_line(line)
                    );
                };
                assert_eq!(generated.0, line, "generated code keeps the line");
                assert_eq!(
                    pair.generated_line(line).chars().nth(generated.1 - 1),
                    Some(*ch),
                    "{line}:{column}"
                );
                assert_eq!(
                    pair.to_source(generated.0, generated.1),
                    Place::Exact(line, column)
                );
                checked += 1;
            }
        }
        assert!(checked > 30, "{checked}");
        // A member the body reads became `self.hp`: `hp` maps to the `hp`
        // after `self.`, and the synthetic `self` maps to no source column.
        let generated = pair.generated_line(5);
        assert!(generated.contains("self.hp"), "{generated}");
        let self_column = column_of(generated, "self.hp");
        assert_eq!(pair.to_source(5, self_column), Place::Declaration(5));
        assert_eq!(
            pair.to_source(5, self_column + 5),
            Place::Exact(5, column_of(pair.source_line(5), "hp"))
        );
    }

    #[test]
    fn rewritten_lines_map_to_their_declaration_or_nowhere() {
        let (map, output) = compiled();
        let pair = Pair::new(&map, SOURCE, &output);
        // The `var` lines and the signature are rewritten: the keyword of the
        // source has no place in the output.
        assert_eq!(pair.to_generated(2, 1), None, "`var`");
        assert_eq!(pair.to_generated(4, 1), None, "`func`");
        assert_eq!(pair.to_generated(1, 1), None, "`className`");
        // Outside the text: nothing, not a clamped guess.
        assert_eq!(pair.to_generated(5, 200), None);
        assert_eq!(pair.to_generated(0, 1), None);
        assert_eq!(pair.to_generated(5, 0), None);
        assert_eq!(pair.to_generated(99, 1), None);
        assert_eq!(
            pair.to_generated(5, 1),
            None,
            "the indentation is not a word"
        );
        // Generated text on a source line belongs to that line's declaration.
        let first = pair.generated_line(1);
        assert!(
            first.len() > SOURCE.lines().next().unwrap().len(),
            "line 1 carries the prologue"
        );
        assert_eq!(
            pair.to_source(1, first.chars().count() - 3),
            Place::Declaration(1)
        );
        // Lines past the source are generated for one declaration each, or
        // for none.
        let total = output.lines().count();
        assert!(total > map.line_count, "{total}");
        let mut declarations = 0;
        for line in map.line_count + 1..=total {
            match pair.to_source(line, 1) {
                Place::Declaration(source) => {
                    assert!(source >= 1 && source <= map.line_count, "{source}");
                    declarations += 1;
                }
                Place::Nowhere => {}
                Place::Exact(..) => panic!("line {line} is not text the author wrote"),
            }
        }
        assert!(declarations > 0);
        assert_eq!(pair.to_source(total + 50, 1), Place::Nowhere);
        assert_eq!(pair.to_source(0, 0), Place::Nowhere);
        assert_eq!(pair.class_line(), 1);
    }

    #[test]
    fn columns_count_scalars_not_bytes() {
        let source = "className Hero\nfunc Go(): string\n    local s = \"é😀\" .. tostring(1)\n    return s\nend\n";
        let (output, class, offsets) =
            codegen::compile_mapped(Path::new("Hero.mint"), source, Some(Side::Shared)).unwrap();
        let map =
            SourceMap::from_offsets("src/Hero.mint".into(), source, &output, &offsets, &class);
        let pair = Pair::new(&map, source, &output);
        let column = column_of(pair.source_line(3), "tostring");
        let generated = pair.to_generated(3, column).expect("maps");
        assert_eq!(
            pair.to_source(generated.0, generated.1),
            Place::Exact(3, column)
        );
        assert_eq!(
            word_at(pair.generated_line(3), generated.1).unwrap().1,
            "tostring"
        );
    }
}
