//! Turns names into places, once, so that running a program never looks them up.
//!
//! The rules are those of scopes that fill up while the program runs: a name refers to
//! the closest enclosing scope where it was already poured. Within one recipe the order
//! of the statements says which scopes those are. A recipe defined inside a block runs
//! later, when the block may have poured more names: those get a fallback.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use crate::ast::{self, BinaryOperator};
use crate::code::{
    Block, Branch, Call, Expression, ExpressionKind, Place, Program, Reference, Statement,
    StatementKind, Template,
};
use crate::value::Value;

/// The names of the global variables. Their position here is their [`Place::Global`].
#[derive(Default)]
pub struct GlobalNames {
    indexes: HashMap<Rc<str>, usize>,
}

impl GlobalNames {
    pub fn index(&mut self, name: &Rc<str>) -> usize {
        let next = self.indexes.len();
        *self.indexes.entry(Rc::clone(name)).or_insert(next)
    }

    pub fn len(&self) -> usize {
        self.indexes.len()
    }
}

pub fn resolve(program: &ast::Block, globals: &mut GlobalNames) -> Program {
    let mut resolver = Resolver { globals, recipes: vec![RecipeScopes::default()] };
    let statements = resolver.statements(program);
    Program { statements, frame_size: resolver.current().frame_size }
}

struct Resolver<'a> {
    globals: &'a mut GlobalNames,
    /// The recipes around the current statement, outermost first. The first entry stands
    /// for the code outside any recipe.
    recipes: Vec<RecipeScopes>,
}

#[derive(Default)]
struct RecipeScopes {
    /// Innermost last. Empty means the global scope.
    scopes: Vec<HashMap<Rc<str>, Local>>,
    next_slot: usize,
    frame_size: usize,
    captures: Vec<Place>,
    /// Evaluations in progress at this point, counted as the interpreter does.
    depth: usize,
}

#[derive(Clone, Copy)]
struct Local {
    slot: usize,
    poured: bool,
}

impl RecipeScopes {
    /// Opens a scope with a slot for each of `names`, and returns the slots.
    fn open<'n>(&mut self, names: impl Iterator<Item = &'n Rc<str>>) -> Range<usize> {
        let first = self.next_slot;
        let mut scope = HashMap::new();
        for name in names {
            scope.entry(Rc::clone(name)).or_insert_with(|| {
                self.next_slot += 1;
                Local { slot: self.next_slot - 1, poured: false }
            });
        }
        self.scopes.push(scope);
        self.frame_size = self.frame_size.max(self.next_slot);
        first..self.next_slot
    }

    fn close(&mut self, slots: &Range<usize>) {
        self.scopes.pop();
        self.next_slot = slots.start;
    }

    /// Marks a name of the innermost scope as poured and returns its slot, or `None` in
    /// the global scope.
    fn pour(&mut self, name: &Rc<str>) -> Option<usize> {
        let local = self.scopes.last_mut()?.get_mut(name)?;
        local.poured = true;
        Some(local.slot)
    }
}

// Names.
impl Resolver<'_> {
    fn current(&mut self) -> &mut RecipeScopes {
        self.recipes.last_mut().expect("the code outside recipes is always there")
    }

    fn pour(&mut self, name: &Rc<str>) -> Place {
        match self.current().pour(name) {
            Some(slot) => Place::Local(slot),
            None => Place::Global(self.globals.index(name)),
        }
    }

    fn reference(&mut self, name: &Rc<str>) -> Reference {
        let places = self.places(name);
        Reference { name: Rc::clone(name), place: places[0], fallbacks: places[1..].to_vec() }
    }

    /// Every place the name can refer to, the closest first. There is at least one.
    fn places(&mut self, name: &Rc<str>) -> Vec<Place> {
        let current = self.recipes.len() - 1;
        let mut places = Vec::new();
        for owner in (0..=current).rev() {
            let locals: Vec<Local> = self.recipes[owner]
                .scopes
                .iter()
                .rev()
                .filter_map(|s| s.get(name))
                .copied()
                .collect();
            for local in locals {
                // In the current recipe the order is known: not poured yet means that
                // it cannot be this one.
                if local.poured || owner != current {
                    places.push(self.capture(owner, local.slot));
                }
                if local.poured {
                    return places;
                }
            }
        }
        places.push(Place::Global(self.globals.index(name)));
        places
    }

    /// Hands a slot of the recipe `owner` down to the current one, through all those in
    /// between.
    fn capture(&mut self, owner: usize, slot: usize) -> Place {
        self.recipes[owner + 1..].iter_mut().fold(Place::Local(slot), |source, recipe| {
            let known = recipe.captures.iter().position(|capture| *capture == source);
            Place::Captured(known.unwrap_or_else(|| {
                recipe.captures.push(source);
                recipe.captures.len() - 1
            }))
        })
    }

    fn deeper<T>(&mut self, work: impl FnOnce(&mut Self) -> T) -> T {
        self.current().depth += 1;
        let result = work(self);
        self.current().depth -= 1;
        result
    }
}

// Statements.
impl Resolver<'_> {
    fn statements(&mut self, statements: &[ast::Statement]) -> Vec<Statement> {
        statements.iter().map(|statement| self.statement(statement)).collect()
    }

    fn block(&mut self, block: &ast::Block) -> Block {
        let slots = self.current().open(declared_names(block));
        let statements = self.deeper(|resolver| resolver.statements(block));
        self.current().close(&slots);
        Block { statements, slots }
    }

    fn statement(&mut self, statement: &ast::Statement) -> Statement {
        let kind = match &statement.kind {
            ast::StatementKind::Pour { name, value } => {
                // The value comes first: in `pour a = a + 1` the second `a` is the old one.
                let value = self.expression(value);
                StatementKind::Pour { place: self.pour(name), value }
            }
            ast::StatementKind::Assign { name, value } => {
                let grows = grows(name, value);
                let value = self.expression(value);
                let target = self.reference(name);
                if grows {
                    StatementKind::Grow { target, value }
                } else {
                    StatementKind::Assign { target, value }
                }
            }
            ast::StatementKind::Recipe(definition) => {
                // The name comes first: the body can call the recipe itself.
                let place = self.pour(&definition.name);
                StatementKind::Recipe { place, template: Rc::new(self.template(definition)) }
            }
            ast::StatementKind::Taste { branches, otherwise } => StatementKind::Taste {
                branches: branches
                    .iter()
                    .map(|branch| Branch {
                        condition: self.expression(&branch.condition),
                        body: self.block(&branch.body),
                    })
                    .collect(),
                otherwise: otherwise.as_ref().map(|body| self.block(body)),
            },
            ast::StatementKind::Ferment { condition, body } => StatementKind::Ferment {
                condition: self.expression(condition),
                body: self.block(body),
            },
            ast::StatementKind::Serve(value) => {
                StatementKind::Serve(value.as_ref().map(|value| self.expression(value)))
            }
            ast::StatementKind::Block(body) => StatementKind::Block(self.block(body)),
            ast::StatementKind::Expression(value) => {
                StatementKind::Expression(self.expression(value))
            }
        };
        Statement { kind, position: statement.position }
    }

    fn template(&mut self, definition: &ast::RecipeDefinition) -> Template {
        // Parameters and body share one scope.
        let mut scopes = RecipeScopes { depth: 1, ..RecipeScopes::default() };
        scopes.open(definition.parameters.iter().chain(declared_names(&definition.body)));
        for parameter in &definition.parameters {
            scopes.pour(parameter);
        }

        self.recipes.push(scopes);
        let body = self.statements(&definition.body);
        let scopes = self.recipes.pop().expect("it was pushed above");
        Template {
            name: Rc::clone(&definition.name),
            parameters: definition.parameters.len(),
            frame_size: scopes.frame_size,
            body,
            captures: scopes.captures,
        }
    }
}

/// The names that the statements of a block pour in its own scope.
fn declared_names(block: &ast::Block) -> impl Iterator<Item = &Rc<str>> {
    block.iter().filter_map(|statement| match &statement.kind {
        ast::StatementKind::Pour { name, .. } => Some(name),
        ast::StatementKind::Recipe(definition) => Some(&definition.name),
        _ => None,
    })
}

/// Recognizes `name + something` and `add(name, something)`.
fn grows(name: &Rc<str>, value: &ast::Expression) -> bool {
    let is = |expression: &ast::Expression, wanted: &str| matches!(&expression.kind, ast::ExpressionKind::Name(found) if **found == *wanted);
    match &value.kind {
        ast::ExpressionKind::Binary { operator: BinaryOperator::Add, left, .. } => is(left, name),
        ast::ExpressionKind::Call { callee, arguments } => {
            is(callee, "add") && arguments.len() == 2 && is(&arguments[0], name)
        }
        _ => false,
    }
}

// Expressions.
impl Resolver<'_> {
    fn expression(&mut self, expression: &ast::Expression) -> Expression {
        let kind = self.deeper(|resolver| resolver.expression_kind(&expression.kind));
        Expression { kind, position: expression.position }
    }

    fn expressions(&mut self, expressions: &[ast::Expression]) -> Vec<Expression> {
        expressions.iter().map(|expression| self.expression(expression)).collect()
    }

    fn pair(&mut self, first: &ast::Expression, second: &ast::Expression) -> Box<[Expression; 2]> {
        Box::new([self.expression(first), self.expression(second)])
    }

    fn expression_kind(&mut self, kind: &ast::ExpressionKind) -> ExpressionKind {
        match kind {
            ast::ExpressionKind::Number(number) => ExpressionKind::Constant(Value::Number(*number)),
            ast::ExpressionKind::Text(text) => ExpressionKind::Constant(Value::literal(&**text)),
            ast::ExpressionKind::Boolean(boolean) => {
                ExpressionKind::Constant(Value::Boolean(*boolean))
            }
            ast::ExpressionKind::Empty => ExpressionKind::Constant(Value::Empty),
            ast::ExpressionKind::Name(name) => ExpressionKind::Name(self.reference(name)),
            ast::ExpressionKind::List(items) => ExpressionKind::List(self.expressions(items)),
            ast::ExpressionKind::Unary { operator, operand } => ExpressionKind::Unary {
                operator: *operator,
                operand: Box::new(self.expression(operand)),
            },
            ast::ExpressionKind::Binary { operator, left, right } => {
                ExpressionKind::Binary { operator: *operator, operands: self.pair(left, right) }
            }
            ast::ExpressionKind::Logical { operator, left, right } => {
                ExpressionKind::Logical { operator: *operator, operands: self.pair(left, right) }
            }
            ast::ExpressionKind::Index { target, index } => {
                ExpressionKind::Index(self.pair(target, index))
            }
            ast::ExpressionKind::Call { callee, arguments } => {
                let depth = self.current().depth;
                ExpressionKind::Call(Box::new(Call {
                    callee: self.expression(callee),
                    arguments: self.expressions(arguments),
                    depth,
                }))
            }
        }
    }
}
