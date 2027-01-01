//! Follows one line of Brew Script through every stage: text, tokens, tree, result.
//!
//! ```sh
//! cargo run --example anatomy -- 'pour bottiglie = 2 + 3 * 6'
//! ```

use brewscript::ast::{Expression, ExpressionKind, StatementKind};
use brewscript::error::BrewError;
use brewscript::interpreter::Interpreter;
use brewscript::lexer::tokenize;
use brewscript::parser::parse;

const DEFAULT_LINE: &str = "pour bottiglie = 2 + 3 * 6";

fn main() -> Result<(), BrewError> {
    let line = std::env::args().nth(1).unwrap_or_else(|| DEFAULT_LINE.into());

    println!("TEXT\n  {line}\n\nTOKENS");
    for token in tokenize(&line)? {
        println!("  column {:>2}  {}", token.position.column, token.kind);
    }

    println!("\nTREE");
    let program = parse(&line)?;
    for statement in &program {
        match &statement.kind {
            StatementKind::Expression(expression) => print_tree(expression, 1),
            StatementKind::Pour { name, value } => {
                println!("  pour {name}");
                print_tree(value, 2);
            }
            other => println!("  {other:?}"),
        }
    }

    println!("\nRESULT");
    let mut interpreter = Interpreter::new(std::io::stdout());
    let mut value = interpreter.run(&program)?;
    if let Some(StatementKind::Pour { name, .. }) = program.last().map(|last| &last.kind) {
        value = interpreter.run(&parse(name)?)?;
        print!("  {name} = ");
    }
    println!("{value}");
    Ok(())
}

fn print_tree(expression: &Expression, level: usize) {
    let (label, children): (String, Vec<&Expression>) = match &expression.kind {
        ExpressionKind::Number(number) => (format!("number {number}"), vec![]),
        ExpressionKind::Text(text) => (format!("text {text:?}"), vec![]),
        ExpressionKind::Boolean(boolean) => (format!("boolean {boolean}"), vec![]),
        ExpressionKind::Empty => ("empty".into(), vec![]),
        ExpressionKind::Name(name) => (format!("name {name}"), vec![]),
        ExpressionKind::List(items) => ("list".into(), items.iter().collect()),
        ExpressionKind::Unary { operator, operand } => (format!("{operator:?}"), vec![operand]),
        ExpressionKind::Binary { operator, left, right } => {
            (format!("{operator:?}"), vec![left, right])
        }
        ExpressionKind::Logical { operator, left, right } => {
            (format!("{operator:?}"), vec![left, right])
        }
        ExpressionKind::Call { callee, arguments } => {
            ("call".into(), std::iter::once(&**callee).chain(arguments).collect())
        }
        ExpressionKind::Index { target, index } => ("index".into(), vec![target, index]),
    };
    println!("{}{label}", "  ".repeat(level));
    for child in children {
        print_tree(child, level + 1);
    }
}
