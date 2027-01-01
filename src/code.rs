//! A program ready to run: the syntax tree after every name became a numbered place.

use std::ops::Range;
use std::rc::Rc;

use crate::ast::{BinaryOperator, LogicalOperator, UnaryOperator};
use crate::token::Position;
use crate::value::Value;

/// Where a variable lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A slot of the running recipe.
    Local(usize),
    /// A variable of an enclosing recipe or block, kept alive by the running recipe.
    Captured(usize),
    Global(usize),
}

/// A name that is read or assigned.
pub struct Reference {
    pub name: Rc<str>,
    pub place: Place,
    /// Where to look next if nothing was poured in `place` yet. It happens when a recipe
    /// uses a name that the block around it declares further down.
    pub fallbacks: Vec<Place>,
}

pub struct Program {
    pub statements: Vec<Statement>,
    /// Slots needed by the blocks outside any recipe.
    pub frame_size: usize,
}

pub struct Block {
    pub statements: Vec<Statement>,
    /// The slots declared here. They are emptied when the block ends.
    pub slots: Range<usize>,
}

pub struct Statement {
    pub kind: StatementKind,
    pub position: Position,
}

pub enum StatementKind {
    Pour {
        place: Place,
        value: Expression,
    },
    Assign {
        target: Reference,
        value: Expression,
    },
    /// `x = x + addition` or `x = add(x, addition)`, where `value` is the right side.
    /// It means the same as `Assign`, but the interpreter can avoid copying `x`.
    Grow {
        target: Reference,
        value: Expression,
    },
    Recipe {
        place: Place,
        template: Rc<Template>,
    },
    Taste {
        branches: Vec<Branch>,
        otherwise: Option<Block>,
    },
    Ferment {
        condition: Expression,
        body: Block,
    },
    Serve(Option<Expression>),
    Block(Block),
    Expression(Expression),
}

pub struct Branch {
    pub condition: Expression,
    pub body: Block,
}

/// What all the recipes created by one definition share.
pub struct Template {
    pub name: Rc<str>,
    /// Parameters take the first slots of the frame.
    pub parameters: usize,
    pub frame_size: usize,
    pub body: Vec<Statement>,
    /// What to capture when the recipe is created, as places of the code around it.
    pub captures: Vec<Place>,
}

pub struct Expression {
    pub kind: ExpressionKind,
    pub position: Position,
}

pub enum ExpressionKind {
    Constant(Value),
    Name(Reference),
    List(Vec<Expression>),
    Unary { operator: UnaryOperator, operand: Box<Expression> },
    Binary { operator: BinaryOperator, operands: Box<[Expression; 2]> },
    Logical { operator: LogicalOperator, operands: Box<[Expression; 2]> },
    Call(Box<Call>),
    Index(Box<[Expression; 2]>),
}

pub struct Call {
    pub callee: Expression,
    pub arguments: Vec<Expression>,
    /// Evaluations in progress between the start of the recipe and this call.
    pub depth: usize,
}
