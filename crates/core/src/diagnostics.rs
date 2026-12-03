//! Parser for GHC's textual diagnostics.

use std::path::{Path, PathBuf};

use crate::project::same_path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// A problem reported by the toolchain. Lines and columns are 1-based and
/// `end_column` points one past the last offending character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub file: PathBuf,
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
    pub severity: Severity,
    pub message: String,
}

/// Parses output produced with `-ferror-spans -fno-diagnostics-show-caret`.
pub fn parse_ghc(output: &str) -> Vec<Diagnostic> {
    let mut found: Vec<Diagnostic> = Vec::new();
    let mut open = false;

    for line in output.lines() {
        if let Some(diagnostic) = parse_header(line) {
            found.push(diagnostic);
            open = true;
        } else if open && line.starts_with(char::is_whitespace) {
            if let Some(current) = found.last_mut() {
                if !current.message.is_empty() {
                    current.message.push('\n');
                }
                current.message.push_str(line.trim_end());
            }
        } else if !line.trim().is_empty() {
            open = false;
        }
    }

    for diagnostic in &mut found {
        diagnostic.message = dedent(&diagnostic.message);
    }
    found
}

/// Converts a 1-based GHC column, which expands tabs to stops of 8, into the
/// 0-based character index inside `line`.
pub fn char_column(line: &str, column: u32) -> u32 {
    let target = column.saturating_sub(1);
    let mut visual = 0;
    let mut index = 0;
    for c in line.chars() {
        if visual >= target {
            return index;
        }
        visual = if c == '\t' {
            (visual / 8 + 1) * 8
        } else {
            visual + 1
        };
        index += 1;
    }
    index + target.saturating_sub(visual)
}

/// Converts a 1-based GHC line and column into a 0-based `(row, char_column)`
/// pair within `source`.
pub fn position_in(source: &str, line: u32, column: u32) -> (u32, u32) {
    let row = line.saturating_sub(1);
    let text = source.split('\n').nth(row as usize).unwrap_or_default();
    (row, char_column(text, column))
}

/// Reports whether a GHC-reported path (which may be relative to `project`)
/// refers to `open`.
pub fn same_file(project: &Path, reported: &Path, open: &Path) -> bool {
    same_path(&project.join(reported), open)
}

fn parse_header(line: &str) -> Option<Diagnostic> {
    if line.starts_with(char::is_whitespace) {
        return None;
    }
    let (marker, severity) = [
        (": error", Severity::Error),
        (": warning", Severity::Warning),
    ]
    .into_iter()
    .filter_map(|(text, severity)| line.find(text).map(|at| ((at, text.len()), severity)))
    .min_by_key(|((at, _), _)| *at)?;
    let (at, length) = marker;
    let (file, line_number, column, end_line, end_column) = parse_location(&line[..at])?;
    let rest = line[at + length..].trim_start_matches(':').trim();

    Some(Diagnostic {
        file,
        line: line_number,
        column,
        end_line,
        end_column,
        severity,
        message: rest.to_string(),
    })
}

/// Accepts `file:L:C`, `file:L:C-C2` and `file:(L,C)-(L2,C2)`.
fn parse_location(location: &str) -> Option<(PathBuf, u32, u32, u32, u32)> {
    if location.ends_with(')') {
        let (file, span) = location.rsplit_once(":(")?;
        let (start, end) = span.trim_end_matches(')').split_once(")-(")?;
        let (line, column) = pair(start)?;
        let (end_line, end_column) = pair(end)?;
        return Some((file.into(), line, column, end_line, end_column + 1));
    }

    let (rest, columns) = location.rsplit_once(':')?;
    let (file, line) = rest.rsplit_once(':')?;
    let line = line.parse().ok()?;
    let (column, end_column) = match columns.split_once('-') {
        Some((start, end)) => (start.parse().ok()?, end.parse::<u32>().ok()? + 1),
        None => {
            let start: u32 = columns.parse().ok()?;
            (start, start + 1)
        }
    };
    Some((file.into(), line, column, line, end_column))
}

fn pair(text: &str) -> Option<(u32, u32)> {
    let (first, second) = text.split_once(',')?;
    Some((first.parse().ok()?, second.parse().ok()?))
}

/// Removes the indentation shared by every continuation line.
fn dedent(message: &str) -> String {
    let indent = message
        .lines()
        .filter(|line| line.starts_with(' ') && !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start_matches(' ').len())
        .min()
        .unwrap_or(0);
    message
        .lines()
        .map(|line| {
            let spaces = line.len() - line.trim_start_matches(' ').len();
            &line[spaces.min(indent)..]
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_column_span_with_a_windows_path() {
        let output =
            "C:\\a b\\Main.hs:2:7-12: error: [GHC-83865]\n    * Couldn't match\n      more\n";

        let found = parse_ghc(output);

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].file, PathBuf::from("C:\\a b\\Main.hs"));
        assert_eq!(
            (found[0].line, found[0].column, found[0].end_column),
            (2, 7, 13)
        );
        assert_eq!(found[0].severity, Severity::Error);
        assert_eq!(found[0].message, "[GHC-83865]\n* Couldn't match\n  more");
    }

    #[test]
    fn parses_multi_line_spans_and_warnings() {
        let output = "[1 of 1] Compiling Main\nMain.hs:(3,1)-(4,9): warning: [-Wx]\n    text\n\nMain.hs:9:2: error:\n    boom\n";

        let found = parse_ghc(output);

        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].line, found[0].end_line, found[0].end_column),
            (3, 4, 10)
        );
        assert_eq!(found[0].severity, Severity::Warning);
        assert_eq!(
            (found[1].line, found[1].column, found[1].end_column),
            (9, 2, 3)
        );
        assert_eq!(found[1].message, "boom");
    }

    #[test]
    fn maps_columns_after_tabs_to_characters() {
        assert_eq!(char_column("f x =\t x ++ 1", 10), 7);
        assert_eq!(char_column("\tx", 9), 1);
        assert_eq!(char_column("abc", 3), 2);
        assert_eq!(char_column("abc", 5), 4);
    }

    #[test]
    fn ignores_output_without_a_location() {
        assert!(parse_ghc("ghc: can't find file\nLinking run.exe ...\n").is_empty());
    }

    #[test]
    fn maps_source_line_and_column_to_zero_based_position() {
        let source = "first\n\tx\nthird";
        assert_eq!(position_in(source, 1, 3), (0, 2));
        assert_eq!(position_in(source, 2, 9), (1, 1));
        assert_eq!(position_in(source, 0, 0), (0, 0));
        assert_eq!(position_in(source, 99, 4), (98, 3));
    }

    #[test]
    fn matches_reported_relative_and_absolute_paths() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path();
        let open = project.join("src").join("Main.hs");
        std::fs::create_dir_all(open.parent().unwrap()).unwrap();
        std::fs::write(&open, b"main = pure ()\n").unwrap();

        assert!(same_file(project, Path::new("src/Main.hs"), &open));
        assert!(same_file(project, &open, &open));
        assert!(!same_file(project, Path::new("src/Other.hs"), &open));
    }
}
