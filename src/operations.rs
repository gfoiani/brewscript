//! What operators do to values. Pure functions: no scopes, no output.

use std::rc::Rc;

use crate::ast::{BinaryOperator, UnaryOperator};
use crate::error::ErrorKind;
use crate::value::Value;

pub fn unary(operator: UnaryOperator, operand: &Value) -> Result<Value, ErrorKind> {
    match (operator, operand) {
        (UnaryOperator::Negate, Value::Number(number)) => Ok(Value::Number(-number)),
        (UnaryOperator::Negate, _) => {
            Err(ErrorKind::WrongOperand { operator: "-", found: operand.kind() })
        }
        (UnaryOperator::Not, _) => Ok(Value::Boolean(!boolean("not", operand)?)),
    }
}

pub fn binary(operator: BinaryOperator, left: &Value, right: &Value) -> Result<Value, ErrorKind> {
    match operator {
        BinaryOperator::Equal => Ok(Value::Boolean(left == right)),
        BinaryOperator::NotEqual => Ok(Value::Boolean(left != right)),
        _ => match (left, right) {
            (Value::Number(a), Value::Number(b)) => {
                numbers(operator, *a, *b).ok_or_else(|| number_error(operator, *b))
            }
            (Value::Text(a), Value::Text(b)) => texts(operator, a.as_str(), b.as_str()),
            (Value::List(a), Value::List(b)) if operator == BinaryOperator::Add => {
                Value::list([a.items(), b.items()].concat())
            }
            _ => Err(wrong_operands(operator, left.kind(), right.kind())),
        },
    }
}

/// A new list with `item` after the items of `list`: the built-in recipe `add`.
pub fn add_item(list: &Value, item: &Value) -> Result<Value, ErrorKind> {
    let Value::List(list) = list else {
        let found = list.kind().into();
        return Err(ErrorKind::WrongArgument { recipe: "add", expected: "a list", found });
    };
    Value::list([list.items(), std::slice::from_ref(item)].concat())
}

/// The two ways a variable can grow: `x = x + addition` and `x = add(x, addition)`.
#[derive(Clone, Copy)]
pub enum Growth {
    Plus,
    AddItem,
}

/// Gives `variable` the result of `before` and `addition`. `before` is what the variable
/// held when its name was read; evaluating `addition` can have changed it since.
///
/// Values never change for the programs that use them, so joining normally copies. When
/// the variable is the only owner of a list or text, though, nobody can see it change.
/// Without this, filling a list one item at a time would copy it every time.
pub fn grow(
    variable: &mut Value,
    before: Value,
    addition: &Value,
    growth: Growth,
) -> Result<(), ErrorKind> {
    if variable.is_same_object(&before) {
        drop(before);
        // `make_mut` copies only if there is another owner.
        match (&mut *variable, addition, growth) {
            (Value::List(list), item, Growth::AddItem) => {
                return Rc::make_mut(list).extend(std::slice::from_ref(item));
            }
            (Value::List(list), Value::List(other), Growth::Plus) => {
                return Rc::make_mut(list).extend(other.items());
            }
            (Value::Text(text), Value::Text(other), Growth::Plus) => {
                return Rc::make_mut(text).extend(other);
            }
            _ => {}
        }
        *variable = join(variable, addition, growth)?;
    } else {
        *variable = join(&before, addition, growth)?;
    }
    Ok(())
}

fn join(before: &Value, addition: &Value, growth: Growth) -> Result<Value, ErrorKind> {
    match growth {
        Growth::Plus => binary(BinaryOperator::Add, before, addition),
        Growth::AddItem => add_item(before, addition),
    }
}

/// The boolean inside `value`. `user` is the keyword that needs it, for the error.
pub fn boolean(user: &'static str, value: &Value) -> Result<bool, ErrorKind> {
    match value {
        Value::Boolean(boolean) => Ok(*boolean),
        _ => Err(ErrorKind::NotABoolean { user, found: value.kind() }),
    }
}

pub fn index(target: &Value, index: &Value) -> Result<Value, ErrorKind> {
    match target {
        Value::List(list) => {
            let items = list.items();
            let position = valid_index(index, items.len())?;
            Ok(items[position].clone())
        }
        Value::Text(text) => {
            let position = valid_index(index, text.characters())?;
            Ok(Value::literal(text.character(position).map(String::from).unwrap_or_default()))
        }
        _ => Err(ErrorKind::NotIndexable(target.kind())),
    }
}

fn valid_index(index: &Value, size: usize) -> Result<usize, ErrorKind> {
    let Value::Number(index) = *index else {
        return Err(ErrorKind::IndexNotANumber(index.kind()));
    };
    if index.fract() == 0.0 && index >= 0.0 && index < size as f64 {
        Ok(index as usize)
    } else {
        Err(ErrorKind::IndexOutOfRange { index, size })
    }
}

/// The result of an operator on two numbers, or `None` if it is an error.
///
/// This is where programs spend most of their time, so the error is left to
/// [`binary`]: carrying it in the result would make every sum slower.
#[inline(always)]
pub fn numbers(operator: BinaryOperator, a: f64, b: f64) -> Option<Value> {
    if let Some(result) = compare_numbers(operator, a, b) {
        return Some(Value::Boolean(result));
    }
    let result = match operator {
        BinaryOperator::Add => a + b,
        BinaryOperator::Subtract => a - b,
        BinaryOperator::Multiply => a * b,
        // Dividing by zero gives a result that is not finite, for both operators.
        BinaryOperator::Divide => a / b,
        _ => remainder(a, b),
    };
    result.is_finite().then_some(Value::Number(result))
}

/// The result of a comparison, or `None` if the operator is not one.
#[inline(always)]
pub fn compare_numbers(operator: BinaryOperator, a: f64, b: f64) -> Option<bool> {
    match operator {
        BinaryOperator::Equal => Some(a == b),
        BinaryOperator::NotEqual => Some(a != b),
        BinaryOperator::Less => Some(a < b),
        BinaryOperator::LessEqual => Some(a <= b),
        BinaryOperator::Greater => Some(a > b),
        BinaryOperator::GreaterEqual => Some(a >= b),
        _ => None,
    }
}

/// Why [`numbers`] had no result.
fn number_error(operator: BinaryOperator, divisor: f64) -> ErrorKind {
    let divides = matches!(operator, BinaryOperator::Divide | BinaryOperator::Remainder);
    if divides && divisor == 0.0 { ErrorKind::DivisionByZero } else { ErrorKind::NumberTooLarge }
}

/// The same result as `a % b`, which is slow because it works for any pair of floating
/// point numbers, while programs mostly use whole ones.
#[inline]
fn remainder(a: f64, b: f64) -> f64 {
    let (whole_a, whole_b) = (a as i64, b as i64);
    // The bound keeps out the numbers that only look whole because they are huge.
    let exact = |number: f64, whole: i64| whole as f64 == number && number.abs() < 1e15;
    if whole_b != 0 && exact(a, whole_a) && exact(b, whole_b) {
        (whole_a % whole_b) as f64
    } else {
        a % b
    }
}

fn texts(operator: BinaryOperator, a: &str, b: &str) -> Result<Value, ErrorKind> {
    let result = match operator {
        BinaryOperator::Add => return Value::text(format!("{a}{b}")),
        BinaryOperator::Less => a < b,
        BinaryOperator::LessEqual => a <= b,
        BinaryOperator::Greater => a > b,
        BinaryOperator::GreaterEqual => a >= b,
        _ => return Err(wrong_operands(operator, "text", "text")),
    };
    Ok(Value::Boolean(result))
}

fn wrong_operands(operator: BinaryOperator, left: &'static str, right: &'static str) -> ErrorKind {
    ErrorKind::WrongOperands { operator: operator.spelling(), left, right }
}
