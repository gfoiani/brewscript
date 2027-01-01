//! The interactive mode: read a statement, run it, show its value.

use std::io::{self, BufRead, Write};

use crate::error::{BrewError, ErrorKind};
use crate::interpreter::Interpreter;
use crate::parser::parse_from;
use crate::report;
use crate::token::TokenKind;
use crate::value::Value;

const PROMPT: &str = "> ";
const CONTINUATION_PROMPT: &str = "| ";

/// Reads statements until the input ends. Errors in the statements go to `errors` and
/// do not stop the session; only a failure of the input or of the outputs does.
pub fn run(mut input: impl BufRead, output: impl Write, mut errors: impl Write) -> io::Result<()> {
    let mut interpreter = Interpreter::new(output);
    // Everything typed so far. Lines are numbered from the start of the session, so an
    // error inside a recipe defined earlier can still show the right line.
    let mut session = String::new();
    loop {
        let first_line = session.lines().count() + 1;
        let Some(source) = read_source(&mut input, interpreter.output(), first_line)? else {
            return writeln!(interpreter.output());
        };
        session.push_str(&source);
        match parse_from(&source, first_line).and_then(|program| interpreter.run(&program)) {
            Ok(Value::Empty) => {}
            Ok(value) => writeln!(interpreter.output(), "{value}")?,
            Err(error) => writeln!(errors, "{}", report::render(&error, &session, "<input>"))?,
        }
    }
}

/// Reads lines until they make up complete statements. Two blank lines in a row give up
/// on an unfinished one, so that its error can be shown. `None` is the end of the input.
fn read_source(
    input: &mut impl BufRead,
    output: &mut impl Write,
    first_line: usize,
) -> io::Result<Option<String>> {
    let mut source = String::new();
    let mut after_blank = false;
    loop {
        write!(output, "{}", if source.is_empty() { PROMPT } else { CONTINUATION_PROMPT })?;
        output.flush()?;

        let mut line = String::new();
        let at_end = input.read_line(&mut line)? == 0;
        if at_end && source.is_empty() {
            return Ok(None);
        }
        let blank = line.trim().is_empty();
        source.push_str(&line);
        if at_end || (blank && after_blank) || !is_unfinished(&source, first_line) {
            return Ok(Some(source));
        }
        after_blank = blank;
    }
}

fn is_unfinished(source: &str, first_line: usize) -> bool {
    matches!(
        parse_from(source, first_line),
        Err(BrewError { kind: ErrorKind::Unexpected { found: TokenKind::End, .. }, .. })
    )
}
