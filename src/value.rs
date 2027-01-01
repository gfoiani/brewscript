//! What expressions evaluate to. Values never change: operations build new ones.

use std::fmt;
use std::rc::Rc;

use crate::builtins::Builtin;
use crate::code::Template;
use crate::error::ErrorKind;
use crate::release::release;
use crate::variable::SharedVariable;

/// How many lists can sit inside one another. Printing and comparing a list are
/// recursive, so an unbounded depth could exhaust the native stack.
const MAX_LIST_DEPTH: usize = 1_000;

/// How much a single value can contain: bytes of text plus items of lists, at every
/// depth. A list that holds the same list twice counts it twice, because printing and
/// comparing visit it twice: sharing would otherwise hide an exponential amount of work.
const MAX_VALUE_SIZE: usize = 10_000_000;

#[derive(Clone)]
pub enum Value {
    Number(f64),
    Text(Rc<Text>),
    Boolean(bool),
    Empty,
    List(Rc<List>),
    Recipe(Rc<Recipe>),
    Builtin(&'static Builtin),
}

/// A recipe together with the variables it uses from the code around it.
pub struct Recipe {
    pub template: Rc<Template>,
    pub captures: Vec<Rc<SharedVariable>>,
}

/// A text that knows how many characters it has, so that indexing a text made only of
/// ASCII characters can skip the search.
#[derive(Clone)]
pub struct Text {
    content: String,
    characters: usize,
}

impl Text {
    fn new(content: String) -> Self {
        Self { characters: content.chars().count(), content }
    }

    /// Adds `other` at the end. On error the text does not change.
    pub fn extend(&mut self, other: &Self) -> Result<(), ErrorKind> {
        check_limits(0, self.content.len() + other.content.len())?;
        self.content.push_str(&other.content);
        self.characters += other.characters;
        Ok(())
    }

    pub fn as_str(&self) -> &str {
        &self.content
    }

    /// The size in characters.
    pub fn characters(&self) -> usize {
        self.characters
    }

    pub fn character(&self, index: usize) -> Option<char> {
        if self.characters == self.content.len() {
            return self.content.as_bytes().get(index).copied().map(char::from);
        }
        self.content.chars().nth(index)
    }
}

#[derive(Clone)]
pub struct List {
    items: Vec<Value>,
    depth: usize,
    size: usize,
}

impl Drop for List {
    fn drop(&mut self) {
        release(std::mem::take(&mut self.items).into_iter());
    }
}

impl List {
    pub fn items(&self) -> &[Value] {
        &self.items
    }

    /// Adds items at the end. On error the list does not change.
    pub fn extend(&mut self, items: &[Value]) -> Result<(), ErrorKind> {
        let (depth, size) = measure(items);
        let (depth, size) = (self.depth.max(depth), self.size + size);
        check_limits(depth, size)?;
        self.items.extend_from_slice(items);
        (self.depth, self.size) = (depth, size);
        Ok(())
    }
}

/// The depth and the size of a list with these items.
fn measure(items: &[Value]) -> (usize, usize) {
    let deepest = items.iter().map(Value::list_depth).max().unwrap_or(0);
    // No overflow: each addend is within the limit, and there are fewer than 2^40.
    (deepest + 1, items.iter().map(|item| 1 + item.size()).sum())
}

fn check_limits(depth: usize, size: usize) -> Result<(), ErrorKind> {
    if depth > MAX_LIST_DEPTH {
        Err(ErrorKind::ListTooDeep)
    } else if size > MAX_VALUE_SIZE {
        Err(ErrorKind::ValueTooLarge)
    } else {
        Ok(())
    }
}

impl Value {
    pub fn text(content: String) -> Result<Self, ErrorKind> {
        check_limits(0, content.len())?;
        Ok(Self::literal(content))
    }

    /// A text that is known to be small enough, such as one from the source code.
    pub fn literal(content: impl Into<String>) -> Self {
        Self::Text(Rc::new(Text::new(content.into())))
    }

    pub fn list(items: Vec<Value>) -> Result<Self, ErrorKind> {
        let (depth, size) = measure(&items);
        check_limits(depth, size)?;
        Ok(Self::List(Rc::new(List { items, depth, size })))
    }

    /// Whether the two are the same object in memory, and not just equal. Always false
    /// for the kinds that are not worth sharing.
    pub fn is_same_object(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::List(a), Self::List(b)) => Rc::ptr_eq(a, b),
            (Self::Text(a), Self::Text(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    fn size(&self) -> usize {
        match self {
            Self::List(list) => list.size,
            Self::Text(text) => text.content.len(),
            _ => 0,
        }
    }

    fn list_depth(&self) -> usize {
        if let Self::List(list) = self { list.depth } else { 0 }
    }

    /// The name of the kind, as programs see it.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Number(_) => "number",
            Self::Text(_) => "text",
            Self::Boolean(_) => "boolean",
            Self::Empty => "empty",
            Self::List(_) => "list",
            Self::Recipe(_) | Self::Builtin(_) => "recipe",
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a == b,
            (Self::Text(a), Self::Text(b)) => a.content == b.content,
            (Self::Boolean(a), Self::Boolean(b)) => a == b,
            (Self::Empty, Self::Empty) => true,
            (Self::List(a), Self::List(b)) => a.items == b.items,
            (Self::Recipe(a), Self::Recipe(b)) => Rc::ptr_eq(a, b),
            (Self::Builtin(a), Self::Builtin(b)) => a.name == b.name,
            _ => false,
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // Adding zero turns -0 into 0, which is what people expect to read.
            Self::Number(number) => write!(f, "{}", number + 0.0),
            Self::Text(text) => write!(f, "{}", text.content),
            Self::Boolean(true) => write!(f, "fresh"),
            Self::Boolean(false) => write!(f, "stale"),
            Self::Empty => write!(f, "empty"),
            Self::List(list) => write_list(f, &list.items),
            Self::Recipe(recipe) => write!(f, "<recipe {}>", recipe.template.name),
            Self::Builtin(builtin) => write!(f, "<recipe {}>", builtin.name),
        }
    }
}

fn write_list(f: &mut fmt::Formatter<'_>, items: &[Value]) -> fmt::Result {
    write!(f, "[")?;
    for (index, item) in items.iter().enumerate() {
        let separator = if index == 0 { "" } else { ", " };
        match item {
            Value::Text(text) => write!(f, "{separator}{:?}", text.content)?,
            _ => write!(f, "{separator}{item}")?,
        }
    }
    write!(f, "]")
}

/// Written by hand because a recipe and its scope can contain each other, and a derived
/// implementation would never stop.
impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}({self})", self.kind())
    }
}

// Values are copied all the time: growing them would slow every program down.
const _: () = assert!(size_of::<Value>() == 16);
