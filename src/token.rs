//! The smallest meaningful pieces of a program.

use std::fmt;
use std::rc::Rc;

/// Where something is in the source. Both fields start at 1; columns count characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub position: Position,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Number(f64),
    Text(Rc<str>),
    Name(Rc<str>),
    Keyword(Keyword),
    Symbol(Symbol),
    /// The end of a statement. Never emitted inside `( )` and `[ ]`.
    Newline,
    End,
}

/// Declares a fieldless enum whose variants each have one spelling in the source.
macro_rules! spelled_enum {
    ($name:ident { $($variant:ident => $spelling:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub fn spelling(self) -> &'static str {
                match self { $(Self::$variant => $spelling),+ }
            }

            pub fn from_spelling(text: &str) -> Option<Self> {
                match text { $($spelling => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

spelled_enum!(Keyword {
    Pour => "pour",
    Recipe => "recipe",
    Serve => "serve",
    Taste => "taste",
    Otherwise => "otherwise",
    Ferment => "ferment",
    Fresh => "fresh",
    Stale => "stale",
    Empty => "empty",
    And => "and",
    Or => "or",
    Not => "not",
});

spelled_enum!(Symbol {
    OpenParen => "(",
    CloseParen => ")",
    OpenBracket => "[",
    CloseBracket => "]",
    OpenBrace => "{",
    CloseBrace => "}",
    Comma => ",",
    Plus => "+",
    Minus => "-",
    Star => "*",
    Slash => "/",
    Percent => "%",
    Assign => "=",
    Equal => "==",
    NotEqual => "!=",
    Less => "<",
    LessEqual => "<=",
    Greater => ">",
    GreaterEqual => ">=",
});

impl fmt::Display for TokenKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(number) => write!(f, "number {number}"),
            Self::Text(_) => write!(f, "a text"),
            Self::Name(name) => write!(f, "'{name}'"),
            Self::Keyword(keyword) => write!(f, "'{}'", keyword.spelling()),
            Self::Symbol(symbol) => write!(f, "'{}'", symbol.spelling()),
            Self::Newline => write!(f, "the end of the line"),
            Self::End => write!(f, "the end of the program"),
        }
    }
}
