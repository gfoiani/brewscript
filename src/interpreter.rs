//! Runs a program after its names were resolved, walking its tree directly.

use std::io::Write;
use std::rc::Rc;

use crate::ast::{self, BinaryOperator, LogicalOperator, UnaryOperator};
use crate::builtins::{Builtin, named_builtins};
use crate::code::{
    Block, Branch, Call, Expression, ExpressionKind, Place, Reference, Statement, StatementKind,
    Template,
};
use crate::error::{BrewError, ErrorKind};
use crate::operations::{self, Growth};
use crate::resolver::{GlobalNames, resolve};
use crate::token::Position;
use crate::value::{Recipe, Value};
use crate::variable::{SharedVariable, Slot};

/// How many evaluations can be in progress at once.
const MAX_EVALUATION_DEPTH: usize = 10_000;

/// The error is boxed to keep the result of every evaluation small.
type Evaluated<T> = Result<T, Box<BrewError>>;

/// What to do after a statement.
enum Flow {
    Continue,
    Serve(Value),
}

/// The variables that the running recipe can reach, besides the global ones.
struct Frame<'a> {
    /// Where its slots start on the stack.
    base: usize,
    captures: &'a [Rc<SharedVariable>],
}

/// Keeps the global variables between one [`Interpreter::run`] and the next.
pub struct Interpreter<W: Write> {
    output: W,
    global_names: GlobalNames,
    globals: Vec<Option<Value>>,
    /// The slots of every recipe in progress, the running one last.
    stack: Vec<Slot>,
    /// The arguments of the built-in recipes about to run.
    arguments: Vec<Value>,
    depth: usize,
}

/// Turns an error into one with a position, out of the way of the code that succeeds.
fn at(position: &Position) -> impl Fn(ErrorKind) -> Box<BrewError> {
    #[cold]
    fn locate(kind: ErrorKind, position: Position) -> Box<BrewError> {
        Box::new(kind.at(position))
    }
    move |kind| locate(kind, *position)
}

impl<W: Write> Interpreter<W> {
    pub fn new(output: W) -> Self {
        let mut global_names = GlobalNames::default();
        let mut globals = Vec::new();
        for (name, value) in named_builtins() {
            global_names.index(&name);
            globals.push(Some(value));
        }
        Self { output, global_names, globals, stack: Vec::new(), arguments: Vec::new(), depth: 0 }
    }

    pub fn output(&mut self) -> &mut W {
        &mut self.output
    }

    /// Runs a program. The result is the value of its last statement if that is an
    /// expression, and [`Value::Empty`] otherwise.
    ///
    /// Deep recursion in the program needs more native stack than a default thread has.
    /// Call this inside [`crate::stack::with_deep_stack`], or a program that recurses
    /// forever aborts the process instead of returning an error.
    pub fn run(&mut self, program: &ast::Block) -> Result<Value, BrewError> {
        let program = resolve(program, &mut self.global_names);
        self.globals.resize(self.global_names.len(), None);
        // An error in the previous run can have left something behind.
        self.stack.clear();
        self.arguments.clear();
        self.depth = 0;
        self.stack.resize_with(program.frame_size, Slot::default);

        let frame = Frame { base: 0, captures: &[] };
        let mut last = Value::Empty;
        for statement in &program.statements {
            last = match &statement.kind {
                StatementKind::Expression(value) => self.evaluate(value, &frame).map_err(|e| *e)?,
                _ => {
                    self.execute(statement, &frame).map_err(|error| *error)?;
                    Value::Empty
                }
            };
        }
        Ok(last)
    }
}

// Variables.
impl<W: Write> Interpreter<W> {
    #[inline]
    fn read(&self, reference: &Reference, frame: &Frame) -> Result<Value, ErrorKind> {
        match self.read_place(reference.place, frame) {
            Some(value) => Ok(value),
            None => self.read_fallback(reference, frame),
        }
    }

    #[inline]
    fn read_place(&self, place: Place, frame: &Frame) -> Option<Value> {
        match place {
            Place::Local(slot) => self.stack[frame.base + slot].read(),
            Place::Captured(index) => frame.captures[index].read(),
            Place::Global(index) => self.globals[index].clone(),
        }
    }

    #[cold]
    fn read_fallback(&self, reference: &Reference, frame: &Frame) -> Result<Value, ErrorKind> {
        reference
            .fallbacks
            .iter()
            .find_map(|place| self.read_place(*place, frame))
            .ok_or_else(|| ErrorKind::UnknownName(Rc::clone(&reference.name)))
    }

    fn write(&mut self, place: Place, value: Value, frame: &Frame) {
        match place {
            Place::Local(slot) => self.stack[frame.base + slot].write(value),
            Place::Captured(index) => frame.captures[index].write(value),
            Place::Global(index) => self.globals[index] = Some(value),
        }
    }

    fn is_poured(&self, place: Place, frame: &Frame) -> bool {
        match place {
            Place::Local(slot) => self.stack[frame.base + slot].is_poured(),
            Place::Captured(index) => frame.captures[index].is_poured(),
            Place::Global(index) => self.globals[index].is_some(),
        }
    }

    /// The closest place of `target` where something was poured.
    fn poured_place(&self, target: &Reference, frame: &Frame) -> Result<Place, ErrorKind> {
        std::iter::once(&target.place)
            .chain(&target.fallbacks)
            .copied()
            .find(|place| self.is_poured(*place, frame))
            .ok_or_else(|| ErrorKind::UnknownName(Rc::clone(&target.name)))
    }

    /// The variable in `place`, if it is on the stack and was poured.
    #[inline]
    fn local(&mut self, place: Place, frame: &Frame) -> Option<&mut Value> {
        let Place::Local(slot) = place else { return None };
        if let Slot::Value(value) = &mut self.stack[frame.base + slot] { Some(value) } else { None }
    }

    /// The number that `expression` stands for, when finding it takes no work.
    #[inline]
    fn number(&self, expression: &Expression, frame: &Frame) -> Option<f64> {
        match &expression.kind {
            ExpressionKind::Constant(Value::Number(number)) => Some(*number),
            ExpressionKind::Name(Reference { place: Place::Local(slot), .. }) => {
                match &self.stack[frame.base + slot] {
                    Slot::Value(Value::Number(number)) => Some(*number),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn create_recipe(&mut self, template: &Rc<Template>, frame: &Frame) -> Value {
        let captures = template
            .captures
            .iter()
            .map(|place| match *place {
                Place::Local(slot) => self.stack[frame.base + slot].share(),
                Place::Captured(index) => Rc::clone(&frame.captures[index]),
                Place::Global(_) => unreachable!("global variables are never captured"),
            })
            .collect();
        Value::Recipe(Rc::new(Recipe { template: Rc::clone(template), captures }))
    }
}

// Statements.
impl<W: Write> Interpreter<W> {
    fn statements(&mut self, statements: &[Statement], frame: &Frame) -> Evaluated<Flow> {
        for statement in statements {
            if let Flow::Serve(value) = self.execute(statement, frame)? {
                return Ok(Flow::Serve(value));
            }
        }
        Ok(Flow::Continue)
    }

    fn block(&mut self, block: &Block, frame: &Frame) -> Evaluated<Flow> {
        let flow = self.statements(&block.statements, frame)?;
        // The next time the block runs, for example in a loop, its variables are new.
        for slot in block.slots.clone() {
            self.stack[frame.base + slot] = Slot::Unpoured;
        }
        Ok(flow)
    }

    #[inline(always)]
    fn execute(&mut self, statement: &Statement, frame: &Frame) -> Evaluated<Flow> {
        match &statement.kind {
            StatementKind::Pour { place, value } => {
                let value = self.evaluate(value, frame)?;
                self.write(*place, value, frame);
            }
            StatementKind::Assign { target, value } => {
                self.assign(target, value, &statement.position, frame)?;
            }
            StatementKind::Grow { target, value } => {
                self.grow(target, value, &statement.position, frame)?;
            }
            StatementKind::Recipe { place, template } => {
                let recipe = self.create_recipe(template, frame);
                self.write(*place, recipe, frame);
            }
            StatementKind::Expression(expression) => {
                self.evaluate(expression, frame)?;
            }
            StatementKind::Serve(value) => {
                let value = match value {
                    Some(value) => self.evaluate(value, frame)?,
                    None => Value::Empty,
                };
                return Ok(Flow::Serve(value));
            }
            StatementKind::Block(body) => return self.block(body, frame),
            StatementKind::Ferment { condition, body } => {
                return self.ferment(condition, body, frame);
            }
            StatementKind::Taste { branches, otherwise } => {
                return self.taste(branches, otherwise.as_ref(), frame);
            }
        }
        Ok(Flow::Continue)
    }

    fn ferment(&mut self, condition: &Expression, body: &Block, frame: &Frame) -> Evaluated<Flow> {
        while self.truth("ferment", condition, &condition.position, frame)? {
            if let Flow::Serve(value) = self.block(body, frame)? {
                return Ok(Flow::Serve(value));
            }
        }
        Ok(Flow::Continue)
    }

    fn taste(
        &mut self,
        branches: &[Branch],
        otherwise: Option<&Block>,
        frame: &Frame,
    ) -> Evaluated<Flow> {
        for Branch { condition, body } in branches {
            if self.truth("taste", condition, &condition.position, frame)? {
                return self.block(body, frame);
            }
        }
        otherwise.map_or(Ok(Flow::Continue), |body| self.block(body, frame))
    }

    fn assign(
        &mut self,
        target: &Reference,
        value: &Expression,
        position: &Position,
        frame: &Frame,
    ) -> Evaluated<()> {
        let value = self.evaluate(value, frame)?;
        if let Some(variable) = self.local(target.place, frame) {
            *variable = value;
            return Ok(());
        }
        let place = self.poured_place(target, frame).map_err(at(position))?;
        self.write(place, value, frame);
        Ok(())
    }

    /// Like `assign`, for a `value` of the two shapes described in [`StatementKind::Grow`].
    fn grow(
        &mut self,
        target: &Reference,
        value: &Expression,
        position: &Position,
        frame: &Frame,
    ) -> Evaluated<()> {
        let (name, addition, growth) = match &value.kind {
            ExpressionKind::Binary { operands, .. } => (&operands[0], &operands[1], Growth::Plus),
            // The program can have poured something else called `add`.
            ExpressionKind::Call(call) if self.is_add(&call.callee, frame) => {
                (&call.arguments[0], &call.arguments[1], Growth::AddItem)
            }
            _ => return self.assign(target, value, position, frame),
        };
        // Counters and sums: nothing to grow.
        if self.number(name, frame).is_some() {
            return self.assign(target, value, position, frame);
        }
        let before = self.evaluate(name, frame)?;
        let addition = self.evaluate(addition, frame)?;
        let place = self.poured_place(target, frame).map_err(at(position))?;
        let grow = |variable: &mut Value| operations::grow(variable, before, &addition, growth);
        let result = match place {
            Place::Local(slot) => self.stack[frame.base + slot].update(grow),
            Place::Captured(index) => frame.captures[index].update(grow),
            Place::Global(index) => self.globals[index].as_mut().map(grow),
        };
        result.unwrap_or(Ok(())).map_err(at(&value.position))
    }

    fn is_add(&self, callee: &Expression, frame: &Frame) -> bool {
        let ExpressionKind::Name(reference) = &callee.kind else { return false };
        matches!(self.read(reference, frame), Ok(Value::Builtin(builtin)) if builtin.name == "add")
    }
}

// Expressions.
impl<W: Write> Interpreter<W> {
    /// Inlined everywhere: each use then jumps straight to the work, which lives in
    /// functions of its own.
    #[inline(always)]
    fn evaluate(&mut self, expression: &Expression, frame: &Frame) -> Evaluated<Value> {
        let position = &expression.position;
        match &expression.kind {
            ExpressionKind::Constant(value) => Ok(value.clone()),
            ExpressionKind::Name(reference) => self.read(reference, frame).map_err(at(position)),
            ExpressionKind::Binary { operator, operands } => {
                self.binary(*operator, operands, position, frame)
            }
            ExpressionKind::Call(call) => self.call(call, position, frame),
            ExpressionKind::Logical { operator, operands } => {
                self.logical(*operator, operands, position, frame).map(Value::Boolean)
            }
            ExpressionKind::Unary { operator, operand } => {
                self.unary(*operator, operand, position, frame)
            }
            ExpressionKind::Index(operands) => self.index(operands, position, frame),
            ExpressionKind::List(items) => self.list(items, position, frame),
        }
    }

    /// Like `evaluate`, but tries the numbers that are ready first.
    #[inline(always)]
    fn operand(&mut self, expression: &Expression, frame: &Frame) -> Evaluated<Value> {
        match self.number(expression, frame) {
            Some(number) => Ok(Value::Number(number)),
            None => self.evaluate(expression, frame),
        }
    }

    fn unary(
        &mut self,
        operator: UnaryOperator,
        operand: &Expression,
        position: &Position,
        frame: &Frame,
    ) -> Evaluated<Value> {
        let operand = self.evaluate(operand, frame)?;
        operations::unary(operator, &operand).map_err(at(position))
    }

    fn binary(
        &mut self,
        operator: BinaryOperator,
        [left, right]: &[Expression; 2],
        position: &Position,
        frame: &Frame,
    ) -> Evaluated<Value> {
        let left = self.operand(left, frame)?;
        let right = self.operand(right, frame)?;
        if let (Value::Number(left), Value::Number(right)) = (&left, &right)
            && let Some(result) = operations::numbers(operator, *left, *right)
        {
            return Ok(result);
        }
        operations::binary(operator, &left, &right).map_err(at(position))
    }

    /// Evaluates something that has to be a boolean. `user` is the keyword that needs it
    /// and `position` where to report that it is not one.
    fn truth(
        &mut self,
        user: &'static str,
        expression: &Expression,
        position: &Position,
        frame: &Frame,
    ) -> Evaluated<bool> {
        let value = match &expression.kind {
            ExpressionKind::Binary { operator, operands } => {
                // Most conditions compare two numbers: no value to build and take apart.
                if let Some(left) = self.number(&operands[0], frame)
                    && let Some(right) = self.number(&operands[1], frame)
                    && let Some(result) = operations::compare_numbers(*operator, left, right)
                {
                    return Ok(result);
                }
                self.binary(*operator, operands, &expression.position, frame)?
            }
            ExpressionKind::Logical { operator, operands } => {
                return self.logical(*operator, operands, &expression.position, frame);
            }
            _ => self.evaluate(expression, frame)?,
        };
        operations::boolean(user, &value).map_err(at(position))
    }

    /// Evaluates the right side only when the left one does not decide the result.
    fn logical(
        &mut self,
        operator: LogicalOperator,
        [left, right]: &[Expression; 2],
        position: &Position,
        frame: &Frame,
    ) -> Evaluated<bool> {
        let (user, deciding) = match operator {
            LogicalOperator::And => ("and", false),
            LogicalOperator::Or => ("or", true),
        };
        if self.truth(user, left, position, frame)? == deciding {
            return Ok(deciding);
        }
        self.truth(user, right, position, frame)
    }

    fn index(
        &mut self,
        [target, index]: &[Expression; 2],
        position: &Position,
        frame: &Frame,
    ) -> Evaluated<Value> {
        let target = self.evaluate(target, frame)?;
        let index = self.evaluate(index, frame)?;
        operations::index(&target, &index).map_err(at(position))
    }

    fn list(
        &mut self,
        items: &[Expression],
        position: &Position,
        frame: &Frame,
    ) -> Evaluated<Value> {
        let items: Evaluated<_> = items.iter().map(|item| self.evaluate(item, frame)).collect();
        Value::list(items?).map_err(at(position))
    }

    fn call(&mut self, call: &Call, position: &Position, frame: &Frame) -> Evaluated<Value> {
        // By far the most common case: a global recipe.
        if let ExpressionKind::Name(Reference { place: Place::Global(index), .. }) =
            &call.callee.kind
            && let Some(Value::Recipe(recipe)) = &self.globals[*index]
        {
            let recipe = Rc::clone(recipe);
            return self.call_recipe(&recipe, call, position, frame);
        }
        match self.evaluate(&call.callee, frame)? {
            Value::Recipe(recipe) => self.call_recipe(&recipe, call, position, frame),
            Value::Builtin(builtin) => self.call_builtin(builtin, call, position, frame),
            other => {
                for argument in &call.arguments {
                    self.evaluate(argument, frame)?;
                }
                Err(at(position)(ErrorKind::NotARecipe(other.kind())))
            }
        }
    }

    fn call_recipe(
        &mut self,
        recipe: &Recipe,
        call: &Call,
        position: &Position,
        caller: &Frame,
    ) -> Evaluated<Value> {
        let template = &recipe.template;
        let base = self.stack.len();
        // Arguments go straight where the recipe expects its parameters.
        for argument in &call.arguments {
            let value = self.evaluate(argument, caller)?;
            self.stack.push(Slot::Value(value));
        }
        check_argument_count(&template.name, template.parameters, call.arguments.len())
            .map_err(at(position))?;
        if self.depth + call.depth > MAX_EVALUATION_DEPTH {
            return Err(at(position)(ErrorKind::EvaluationTooDeep));
        }

        for _ in template.parameters..template.frame_size {
            self.stack.push(Slot::Unpoured);
        }
        self.depth += call.depth;
        let frame = Frame { base, captures: &recipe.captures };
        let flow = self.statements(&template.body, &frame)?;
        self.depth -= call.depth;
        self.stack.truncate(base);
        match flow {
            Flow::Serve(value) => Ok(value),
            Flow::Continue => Ok(Value::Empty),
        }
    }

    fn call_builtin(
        &mut self,
        builtin: &Builtin,
        call: &Call,
        position: &Position,
        frame: &Frame,
    ) -> Evaluated<Value> {
        let first = self.arguments.len();
        for argument in &call.arguments {
            let value = self.evaluate(argument, frame)?;
            self.arguments.push(value);
        }
        let found = call.arguments.len();
        let expected = builtin.parameters.unwrap_or(found);
        check_argument_count(builtin.name, expected, found).map_err(at(position))?;
        let result = (builtin.run)(&self.arguments[first..], &mut self.output);
        self.arguments.truncate(first);
        result.map_err(at(position))
    }
}

#[inline]
fn check_argument_count(recipe: &str, expected: usize, found: usize) -> Result<(), ErrorKind> {
    if expected == found {
        Ok(())
    } else {
        Err(ErrorKind::WrongArgumentCount { recipe: recipe.into(), expected, found })
    }
}
