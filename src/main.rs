//! The `brewscript` command.

use std::io;
use std::process::ExitCode;

use brewscript::interpreter::Interpreter;
use brewscript::parser::parse;
use brewscript::stack::with_deep_stack;
use brewscript::{repl, report};

const USAGE: &str = "\
Usage: brewscript [FILE]

Runs a Brew Script program. Without FILE it starts the interactive mode, where
Ctrl-D exits.

Options:
  -h, --help     Show this help
  -V, --version  Show the version";

const VERSION: &str = concat!("brewscript ", env!("CARGO_PKG_VERSION"));

const WRONG_USAGE: u8 = 2;

fn main() -> ExitCode {
    let arguments: Vec<String> =
        std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();

    let result = match arguments[..] {
        [] => with_deep_stack(interactive),
        ["-h" | "--help"] => {
            println!("{USAGE}");
            Ok(())
        }
        ["-V" | "--version"] => {
            println!("{VERSION}");
            Ok(())
        }
        [file] if !file.starts_with('-') => with_deep_stack(|| run_file(file)),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(WRONG_USAGE);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn interactive() -> Result<(), String> {
    repl::run(io::stdin().lock(), io::stdout().lock(), io::stderr())
        .map_err(|error| format!("error: the session ended: {error}"))
}

fn run_file(file: &str) -> Result<(), String> {
    let source = std::fs::read_to_string(file)
        .map_err(|error| format!("error: cannot read '{file}': {error}"))?;
    parse(&source)
        .and_then(|program| Interpreter::new(io::stdout().lock()).run(&program))
        .map(|_| ())
        .map_err(|error| report::render(&error, &source, file))
}
