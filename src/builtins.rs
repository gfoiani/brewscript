//! The recipes that are always available.

use std::io::Write;
use std::rc::Rc;

use crate::error::ErrorKind;
use crate::lexer::parse_number;
use crate::operations;
use crate::value::Value;

pub struct Builtin {
    pub name: &'static str,
    /// `None` accepts any number of arguments. Otherwise the interpreter checks it
    /// before `run`, which can then index its arguments safely.
    pub parameters: Option<usize>,
    pub run: fn(&[Value], &mut dyn Write) -> Result<Value, ErrorKind>,
}

static BUILTINS: [Builtin; 7] = [
    Builtin { name: "cheers", parameters: None, run: cheers },
    Builtin { name: "text", parameters: Some(1), run: text },
    Builtin { name: "number", parameters: Some(1), run: number },
    Builtin { name: "round", parameters: Some(2), run: round },
    Builtin { name: "size", parameters: Some(1), run: size },
    Builtin { name: "add", parameters: Some(2), run: add },
    Builtin { name: "kind", parameters: Some(1), run: kind },
];

const MAX_ROUND_DIGITS: f64 = 15.0;
const ROUND_DIGITS: &str = "0 to 15 digits";

pub fn named_builtins() -> impl Iterator<Item = (Rc<str>, Value)> {
    BUILTINS.iter().map(|builtin| (builtin.name.into(), Value::Builtin(builtin)))
}

fn cheers(arguments: &[Value], output: &mut dyn Write) -> Result<Value, ErrorKind> {
    let line = arguments.iter().map(Value::to_string).collect::<Vec<_>>().join(" ");
    writeln!(output, "{line}").map_err(|error| ErrorKind::Output(error.to_string()))?;
    Ok(Value::Empty)
}

fn text(arguments: &[Value], _: &mut dyn Write) -> Result<Value, ErrorKind> {
    Value::text(arguments[0].to_string())
}

fn number(arguments: &[Value], _: &mut dyn Write) -> Result<Value, ErrorKind> {
    let Value::Text(text) = &arguments[0] else {
        return Err(wrong_argument("number", "a text", &arguments[0]));
    };
    let text = text.as_str().trim();
    let number = match text.strip_prefix('-') {
        Some(digits) => parse_number(digits).map(|number| -number),
        None => parse_number(text),
    };
    Ok(number.map_or(Value::Empty, Value::Number))
}

fn round(arguments: &[Value], _: &mut dyn Write) -> Result<Value, ErrorKind> {
    let Value::Number(number) = arguments[0] else {
        return Err(wrong_argument("round", "a number", &arguments[0]));
    };
    let digits = match arguments[1] {
        Value::Number(digits)
            if digits.fract() == 0.0 && (0.0..=MAX_ROUND_DIGITS).contains(&digits) =>
        {
            digits as i32
        }
        Value::Number(digits) => {
            let found = digits.to_string();
            return Err(ErrorKind::WrongArgument {
                recipe: "round",
                expected: ROUND_DIGITS,
                found,
            });
        }
        _ => return Err(wrong_argument("round", ROUND_DIGITS, &arguments[1])),
    };
    // Without decimals there is nothing to round, and scaling could overflow.
    if number.fract() == 0.0 {
        return Ok(Value::Number(number));
    }
    let scale = 10_f64.powi(digits);
    Ok(Value::Number((number * scale).round() / scale))
}

fn size(arguments: &[Value], _: &mut dyn Write) -> Result<Value, ErrorKind> {
    let size = match &arguments[0] {
        Value::List(list) => list.items().len(),
        Value::Text(text) => text.characters(),
        other => return Err(wrong_argument("size", "a list or a text", other)),
    };
    Ok(Value::Number(size as f64))
}

fn add(arguments: &[Value], _: &mut dyn Write) -> Result<Value, ErrorKind> {
    operations::add_item(&arguments[0], &arguments[1])
}

fn kind(arguments: &[Value], _: &mut dyn Write) -> Result<Value, ErrorKind> {
    Ok(Value::literal(arguments[0].kind()))
}

fn wrong_argument(recipe: &'static str, expected: &'static str, found: &Value) -> ErrorKind {
    ErrorKind::WrongArgument { recipe, expected, found: found.kind().into() }
}
