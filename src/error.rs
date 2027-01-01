//! Everything that can go wrong in a program, one variant per cause.

use std::fmt;
use std::rc::Rc;

use crate::token::{Position, TokenKind};

#[derive(Debug, Clone, PartialEq)]
pub struct BrewError {
    pub kind: ErrorKind,
    pub position: Position,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ErrorKind {
    UnexpectedCharacter(char),
    UnterminatedText,
    UnknownEscape(char),
    InvalidNumber(String),

    Unexpected { expected: &'static str, found: TokenKind },
    InvalidAssignment,
    ServeOutsideRecipe,
    RepeatedParameter(Rc<str>),
    NestedTooDeeply,

    UnknownName(Rc<str>),
    WrongOperands { operator: &'static str, left: &'static str, right: &'static str },
    WrongOperand { operator: &'static str, found: &'static str },
    NotABoolean { user: &'static str, found: &'static str },
    DivisionByZero,
    NumberTooLarge,
    NotARecipe(&'static str),
    WrongArgumentCount { recipe: Rc<str>, expected: usize, found: usize },
    WrongArgument { recipe: &'static str, expected: &'static str, found: String },
    NotIndexable(&'static str),
    IndexNotANumber(&'static str),
    IndexOutOfRange { index: f64, size: usize },
    EvaluationTooDeep,
    ListTooDeep,
    ValueTooLarge,
    Output(String),
}

impl ErrorKind {
    pub fn at(self, position: Position) -> BrewError {
        BrewError { kind: self, position }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedCharacter(character) => {
                write!(f, "unexpected character '{}'", character.escape_debug())
            }
            Self::UnterminatedText => write!(f, "this text is never closed: add a '\"'"),
            Self::UnknownEscape(character) => {
                write!(f, "unknown escape '\\{}'", character.escape_debug())
            }
            Self::InvalidNumber(text) => write!(f, "'{text}' is not a valid number"),
            Self::Unexpected { expected, found } => {
                write!(f, "expected {expected}, found {found}")
            }
            Self::InvalidAssignment => write!(f, "only a name can be on the left of '='"),
            Self::ServeOutsideRecipe => write!(f, "'serve' only works inside a recipe"),
            Self::RepeatedParameter(name) => write!(f, "parameter '{name}' appears twice"),
            Self::NestedTooDeeply => write!(f, "this code has too many levels of nesting"),
            Self::UnknownName(name) => write!(f, "'{name}' was never poured"),
            Self::WrongOperands { operator, left, right } => {
                write!(f, "'{operator}' does not work between {left} and {right}")?;
                let joins_text = *operator == "+" && (*left == "text" || *right == "text");
                if joins_text { write!(f, ": convert with text()") } else { Ok(()) }
            }
            Self::WrongOperand { operator, found } => {
                write!(f, "'{operator}' does not work on {found}")
            }
            Self::NotABoolean { user, found } => {
                write!(f, "'{user}' needs fresh or stale, found {found}")
            }
            Self::DivisionByZero => write!(f, "division by zero"),
            Self::NumberTooLarge => write!(f, "the result is too large for a number"),
            Self::NotARecipe(found) => write!(f, "only a recipe can be called, this is {found}"),
            Self::WrongArgumentCount { recipe, expected, found } => {
                let plural = if *expected == 1 { "" } else { "s" };
                write!(f, "'{recipe}' takes {expected} argument{plural}, found {found}")
            }
            Self::WrongArgument { recipe, expected, found } => {
                write!(f, "'{recipe}' needs {expected}, found {found}")
            }
            Self::NotIndexable(found) => {
                write!(f, "only a list or a text has an index, this is {found}")
            }
            Self::IndexNotANumber(found) => write!(f, "an index is a number, found {found}"),
            Self::IndexOutOfRange { index, size } => {
                write!(f, "index {index} is not valid: the size is {size}")
            }
            Self::EvaluationTooDeep => {
                write!(f, "too many nested calls: does this recipe ever stop?")
            }
            Self::ListTooDeep => write!(f, "too many lists inside one another"),
            Self::ValueTooLarge => write!(f, "this list or text is too large"),
            Self::Output(reason) => write!(f, "cannot write the output: {reason}"),
        }
    }
}

impl fmt::Display for BrewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.position.line, self.position.column, self.kind)
    }
}

impl std::error::Error for BrewError {}
