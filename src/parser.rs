//! Turns tokens into a syntax tree, by recursive descent.

use std::collections::HashSet;
use std::rc::Rc;

use crate::ast::{
    BinaryOperator, Block, Branch, Expression, ExpressionKind, LogicalOperator, RecipeDefinition,
    Statement, StatementKind, UnaryOperator,
};
use crate::error::{BrewError, ErrorKind};
use crate::lexer::{tokenize, tokenize_from};
use crate::token::{Keyword, Position, Symbol, Token, TokenKind};

/// How deep the source can nest. It bounds the recursion of every later stage too.
pub const MAX_NESTING: usize = 200;

type Parsed<T> = Result<T, BrewError>;

pub fn parse(source: &str) -> Parsed<Block> {
    parse_tokens(tokenize(source)?)
}

/// Like [`parse`], for a piece of a longer text that starts at line `first_line`.
pub fn parse_from(source: &str, first_line: usize) -> Parsed<Block> {
    parse_tokens(tokenize_from(source, first_line)?)
}

fn parse_tokens(tokens: Vec<Token>) -> Parsed<Block> {
    Parser { tokens, next: 0, nesting: 0, in_recipe: false }.program()
}

struct Parser {
    /// Always ends with [`TokenKind::End`], which is never consumed.
    tokens: Vec<Token>,
    next: usize,
    nesting: usize,
    in_recipe: bool,
}

// Moving through the tokens.
impl Parser {
    fn peek(&self) -> &TokenKind {
        &self.tokens[self.next].kind
    }

    fn position(&self) -> Position {
        self.tokens[self.next].position
    }

    fn advance(&mut self) {
        if *self.peek() != TokenKind::End {
            self.next += 1;
        }
    }

    fn accept(&mut self, wanted: &TokenKind) -> bool {
        let found = self.peek() == wanted;
        if found {
            self.advance();
        }
        found
    }

    fn accept_symbol(&mut self, symbol: Symbol) -> bool {
        self.accept(&TokenKind::Symbol(symbol))
    }

    fn accept_keyword(&mut self, keyword: Keyword) -> bool {
        self.accept(&TokenKind::Keyword(keyword))
    }

    fn expect_symbol(&mut self, symbol: Symbol, expected: &'static str) -> Parsed<()> {
        if self.accept_symbol(symbol) { Ok(()) } else { Err(self.unexpected(expected)) }
    }

    fn expect_name(&mut self) -> Parsed<Rc<str>> {
        let TokenKind::Name(name) = self.peek() else {
            return Err(self.unexpected("a name"));
        };
        let name = Rc::clone(name);
        self.advance();
        Ok(name)
    }

    fn unexpected(&self, expected: &'static str) -> BrewError {
        ErrorKind::Unexpected { expected, found: self.peek().clone() }.at(self.position())
    }

    fn skip_newlines(&mut self) {
        while self.accept(&TokenKind::Newline) {}
    }

    /// Runs `parse` one level deeper, unless the source is already too deep.
    fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> Parsed<T>) -> Parsed<T> {
        if self.nesting == MAX_NESTING {
            return Err(ErrorKind::NestedTooDeeply.at(self.position()));
        }
        self.nesting += 1;
        let result = parse(self);
        self.nesting -= 1;
        result
    }
}

// Statements.
impl Parser {
    fn program(&mut self) -> Parsed<Block> {
        let statements = self.statements()?;
        // Statements stop at a '}' too: at this level there is no block to close.
        if *self.peek() == TokenKind::End {
            Ok(statements)
        } else {
            Err(self.unexpected("a value"))
        }
    }

    fn block(&mut self) -> Parsed<Block> {
        self.nested(|parser| {
            parser.expect_symbol(Symbol::OpenBrace, "'{'")?;
            let statements = parser.statements()?;
            parser.expect_symbol(Symbol::CloseBrace, "'}'")?;
            Ok(statements)
        })
    }

    fn statements(&mut self) -> Parsed<Block> {
        let mut statements = Vec::new();
        loop {
            self.skip_newlines();
            if self.at_end_of_block() {
                return Ok(statements);
            }
            statements.push(self.statement()?);
            if !self.at_end_of_statement() {
                return Err(self.unexpected("the end of the line"));
            }
        }
    }

    fn at_end_of_block(&self) -> bool {
        matches!(self.peek(), TokenKind::End | TokenKind::Symbol(Symbol::CloseBrace))
    }

    fn at_end_of_statement(&self) -> bool {
        *self.peek() == TokenKind::Newline || self.at_end_of_block()
    }

    fn statement(&mut self) -> Parsed<Statement> {
        let position = self.position();
        let kind = match self.peek() {
            TokenKind::Keyword(Keyword::Pour) => self.pour()?,
            TokenKind::Keyword(Keyword::Recipe) => self.recipe()?,
            TokenKind::Keyword(Keyword::Taste) => self.taste()?,
            TokenKind::Keyword(Keyword::Ferment) => self.ferment()?,
            TokenKind::Keyword(Keyword::Serve) => self.serve()?,
            TokenKind::Symbol(Symbol::OpenBrace) => StatementKind::Block(self.block()?),
            _ => self.assignment_or_expression()?,
        };
        Ok(Statement { kind, position })
    }

    fn pour(&mut self) -> Parsed<StatementKind> {
        self.advance();
        let name = self.expect_name()?;
        self.expect_symbol(Symbol::Assign, "'='")?;
        Ok(StatementKind::Pour { name, value: self.assigned_value()? })
    }

    fn assigned_value(&mut self) -> Parsed<Expression> {
        self.skip_newlines();
        self.expression()
    }

    fn recipe(&mut self) -> Parsed<StatementKind> {
        self.advance();
        let name = self.expect_name()?;
        self.expect_symbol(Symbol::OpenParen, "'('")?;
        let parameters = self.parameters()?;

        let outer = std::mem::replace(&mut self.in_recipe, true);
        let body = self.block()?;
        self.in_recipe = outer;
        Ok(StatementKind::Recipe(Rc::new(RecipeDefinition { name, parameters, body })))
    }

    fn parameters(&mut self) -> Parsed<Vec<Rc<str>>> {
        let mut parameters = Vec::new();
        let mut seen = HashSet::new();
        while !self.accept_symbol(Symbol::CloseParen) {
            let position = self.position();
            let name = self.expect_name()?;
            if !seen.insert(Rc::clone(&name)) {
                return Err(ErrorKind::RepeatedParameter(name).at(position));
            }
            parameters.push(name);
            self.separator(Symbol::CloseParen, "',' or ')'")?;
        }
        Ok(parameters)
    }

    /// After an item there is a comma, or the closing symbol (left to the caller).
    fn separator(&mut self, close: Symbol, expected: &'static str) -> Parsed<()> {
        if self.accept_symbol(Symbol::Comma) || *self.peek() == TokenKind::Symbol(close) {
            Ok(())
        } else {
            Err(self.unexpected(expected))
        }
    }

    fn taste(&mut self) -> Parsed<StatementKind> {
        let mut branches = Vec::new();
        while self.accept_keyword(Keyword::Taste) {
            branches.push(Branch { condition: self.expression()?, body: self.block()? });
            if !self.accept_otherwise() {
                return Ok(StatementKind::Taste { branches, otherwise: None });
            }
        }
        Ok(StatementKind::Taste { branches, otherwise: Some(self.block()?) })
    }

    /// `otherwise` can start on a later line. If it does not, the newlines stay there,
    /// because they end the statement.
    fn accept_otherwise(&mut self) -> bool {
        let start = self.next;
        self.skip_newlines();
        let found = self.accept_keyword(Keyword::Otherwise);
        if !found {
            self.next = start;
        }
        found
    }

    fn ferment(&mut self) -> Parsed<StatementKind> {
        self.advance();
        Ok(StatementKind::Ferment { condition: self.expression()?, body: self.block()? })
    }

    fn serve(&mut self) -> Parsed<StatementKind> {
        if !self.in_recipe {
            return Err(ErrorKind::ServeOutsideRecipe.at(self.position()));
        }
        self.advance();
        let value = if self.at_end_of_statement() { None } else { Some(self.expression()?) };
        Ok(StatementKind::Serve(value))
    }

    fn assignment_or_expression(&mut self) -> Parsed<StatementKind> {
        let target = self.expression()?;
        if !self.accept_symbol(Symbol::Assign) {
            return Ok(StatementKind::Expression(target));
        }
        match target.kind {
            ExpressionKind::Name(name) => {
                Ok(StatementKind::Assign { name, value: self.assigned_value()? })
            }
            _ => Err(ErrorKind::InvalidAssignment.at(target.position)),
        }
    }
}

// Expressions.
impl Parser {
    fn expression(&mut self) -> Parsed<Expression> {
        self.nested(|parser| parser.infix(1))
    }

    /// Precedence climbing: reads the operators that bind at least as tight as `minimum`.
    fn infix(&mut self, minimum: u8) -> Parsed<Expression> {
        let mut left = self.unary()?;
        while let Some((level, operator)) = infix_operator(self.peek()) {
            if level < minimum {
                break;
            }
            let position = self.position();
            self.advance();
            self.skip_newlines();
            let right = self.infix(level + 1)?;
            let depth = left.depth.max(right.depth);
            let (left_side, right) = (Box::new(left), Box::new(right));
            let kind = match operator {
                Infix::Binary(operator) => {
                    ExpressionKind::Binary { operator, left: left_side, right }
                }
                Infix::Logical(operator) => {
                    ExpressionKind::Logical { operator, left: left_side, right }
                }
            };
            left = node(kind, position, depth)?;
        }
        Ok(left)
    }

    fn unary(&mut self) -> Parsed<Expression> {
        let operator = match self.peek() {
            TokenKind::Symbol(Symbol::Minus) => UnaryOperator::Negate,
            TokenKind::Keyword(Keyword::Not) => UnaryOperator::Not,
            _ => return self.postfix(),
        };
        let position = self.position();
        self.advance();
        let operand = Box::new(self.nested(Self::unary)?);
        let depth = operand.depth;
        node(ExpressionKind::Unary { operator, operand }, position, depth)
    }

    fn postfix(&mut self) -> Parsed<Expression> {
        let mut value = self.primary()?;
        loop {
            let position = self.position();
            if self.accept_symbol(Symbol::OpenParen) {
                let arguments = self.items(Symbol::CloseParen, "',' or ')'")?;
                let depth = deepest(&arguments).max(value.depth);
                let callee = Box::new(value);
                value = node(ExpressionKind::Call { callee, arguments }, position, depth)?;
            } else if self.accept_symbol(Symbol::OpenBracket) {
                let index = Box::new(self.expression()?);
                self.expect_symbol(Symbol::CloseBracket, "']'")?;
                let depth = index.depth.max(value.depth);
                let target = Box::new(value);
                value = node(ExpressionKind::Index { target, index }, position, depth)?;
            } else {
                return Ok(value);
            }
        }
    }

    /// Comma-separated expressions up to `close`, which is consumed.
    fn items(&mut self, close: Symbol, expected: &'static str) -> Parsed<Vec<Expression>> {
        let mut items = Vec::new();
        while !self.accept_symbol(close) {
            items.push(self.expression()?);
            self.separator(close, expected)?;
        }
        Ok(items)
    }

    fn primary(&mut self) -> Parsed<Expression> {
        let position = self.position();
        let kind = match self.peek().clone() {
            TokenKind::Number(number) => ExpressionKind::Number(number),
            TokenKind::Text(text) => ExpressionKind::Text(text),
            TokenKind::Name(name) => ExpressionKind::Name(name),
            TokenKind::Keyword(Keyword::Fresh) => ExpressionKind::Boolean(true),
            TokenKind::Keyword(Keyword::Stale) => ExpressionKind::Boolean(false),
            TokenKind::Keyword(Keyword::Empty) => ExpressionKind::Empty,
            TokenKind::Symbol(Symbol::OpenParen) => return self.grouping(),
            TokenKind::Symbol(Symbol::OpenBracket) => return self.list(position),
            _ => return Err(self.unexpected("a value")),
        };
        self.advance();
        node(kind, position, 0)
    }

    fn grouping(&mut self) -> Parsed<Expression> {
        self.advance();
        let value = self.expression()?;
        self.expect_symbol(Symbol::CloseParen, "')'")?;
        Ok(value)
    }

    fn list(&mut self, position: Position) -> Parsed<Expression> {
        self.advance();
        let items = self.items(Symbol::CloseBracket, "',' or ']'")?;
        let depth = deepest(&items);
        node(ExpressionKind::List(items), position, depth)
    }
}

/// Builds an expression on top of children that are `children_depth` levels deep.
fn node(kind: ExpressionKind, position: Position, children_depth: usize) -> Parsed<Expression> {
    if children_depth == MAX_NESTING {
        return Err(ErrorKind::NestedTooDeeply.at(position));
    }
    Ok(Expression { kind, position, depth: children_depth + 1 })
}

fn deepest(items: &[Expression]) -> usize {
    items.iter().map(|item| item.depth).max().unwrap_or(0)
}

enum Infix {
    Binary(BinaryOperator),
    Logical(LogicalOperator),
}

/// The operator a token stands for and how tight it binds: higher is tighter.
fn infix_operator(token: &TokenKind) -> Option<(u8, Infix)> {
    let operator = match token {
        TokenKind::Keyword(Keyword::Or) => return Some((1, Infix::Logical(LogicalOperator::Or))),
        TokenKind::Keyword(Keyword::And) => return Some((2, Infix::Logical(LogicalOperator::And))),
        TokenKind::Symbol(symbol) => symbol,
        _ => return None,
    };
    let (level, operator) = match operator {
        Symbol::Equal => (3, BinaryOperator::Equal),
        Symbol::NotEqual => (3, BinaryOperator::NotEqual),
        Symbol::Less => (4, BinaryOperator::Less),
        Symbol::LessEqual => (4, BinaryOperator::LessEqual),
        Symbol::Greater => (4, BinaryOperator::Greater),
        Symbol::GreaterEqual => (4, BinaryOperator::GreaterEqual),
        Symbol::Plus => (5, BinaryOperator::Add),
        Symbol::Minus => (5, BinaryOperator::Subtract),
        Symbol::Star => (6, BinaryOperator::Multiply),
        Symbol::Slash => (6, BinaryOperator::Divide),
        Symbol::Percent => (6, BinaryOperator::Remainder),
        _ => return None,
    };
    Some((level, Infix::Binary(operator)))
}
