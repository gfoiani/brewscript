//! Brew Script: a small beer-themed scripting language with no dependencies.
//!
//! Source text goes through [`lexer`], [`parser`] and [`interpreter`], in this order.
//! The language itself is specified in `docs/LANGUAGE.md`.

pub mod ast;
pub mod builtins;
mod code;
pub mod error;
pub mod interpreter;
pub mod lexer;
mod operations;
pub mod parser;
mod release;
pub mod repl;
pub mod report;
mod resolver;
pub mod stack;
pub mod token;
pub mod value;
mod variable;
