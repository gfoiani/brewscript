//! The shape of a program after parsing. Nothing here changes once built.

use std::rc::Rc;

use crate::token::Position;

pub type Block = Vec<Statement>;

#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    pub kind: StatementKind,
    pub position: Position,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StatementKind {
    Pour { name: Rc<str>, value: Expression },
    Assign { name: Rc<str>, value: Expression },
    Recipe(Rc<RecipeDefinition>),
    Taste { branches: Vec<Branch>, otherwise: Option<Block> },
    Ferment { condition: Expression, body: Block },
    Serve(Option<Expression>),
    Block(Block),
    Expression(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecipeDefinition {
    pub name: Rc<str>,
    pub parameters: Vec<Rc<str>>,
    pub body: Block,
}

/// One `taste condition { body }` of a chain.
#[derive(Debug, Clone, PartialEq)]
pub struct Branch {
    pub condition: Expression,
    pub body: Block,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    pub kind: ExpressionKind,
    pub position: Position,
    /// Levels in this tree, itself included. The parser keeps it bounded, so walking
    /// or dropping a tree cannot exhaust the native stack.
    pub depth: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionKind {
    Number(f64),
    Text(Rc<str>),
    Boolean(bool),
    Empty,
    Name(Rc<str>),
    List(Vec<Expression>),
    Unary { operator: UnaryOperator, operand: Box<Expression> },
    Binary { operator: BinaryOperator, left: Box<Expression>, right: Box<Expression> },
    Logical { operator: LogicalOperator, left: Box<Expression>, right: Box<Expression> },
    Call { callee: Box<Expression>, arguments: Vec<Expression> },
    Index { target: Box<Expression>, index: Box<Expression> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOperator {
    Negate,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicalOperator {
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl BinaryOperator {
    pub fn spelling(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Remainder => "%",
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::Less => "<",
            Self::LessEqual => "<=",
            Self::Greater => ">",
            Self::GreaterEqual => ">=",
        }
    }
}
