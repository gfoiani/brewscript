//! Errors as people read them: with the offending line and a caret under it.

use crate::error::BrewError;

pub fn render(error: &BrewError, source: &str, file: &str) -> String {
    let (line, column) = (error.position.line, error.position.column);
    // The end of the program can be on a line that does not exist.
    let text = source.lines().nth(line - 1).unwrap_or_default();
    let number = line.to_string();
    let margin = " ".repeat(number.len());
    // Tabs are kept, so the caret lines up whatever their width is.
    let padding: String =
        text.chars().take(column - 1).map(|c| if c == '\t' { '\t' } else { ' ' }).collect();
    format!(
        "error: {kind}\n{margin}--> {file}:{line}:{column}\n{margin} |\n{number} | {text}\n{margin} | {padding}^",
        kind = error.kind,
    )
}
