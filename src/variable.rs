//! Storage for variables.

use std::cell::RefCell;
use std::rc::Rc;

use crate::release::release;
use crate::value::Value;

/// A variable on the stack of the interpreter.
#[derive(Default)]
pub enum Slot {
    /// Nothing was poured here yet.
    #[default]
    Unpoured,
    Value(Value),
    /// A recipe captured the variable, so it has to outlive its block.
    Shared(Rc<SharedVariable>),
}

impl Slot {
    #[inline]
    pub fn read(&self) -> Option<Value> {
        match self {
            Self::Value(value) => Some(value.clone()),
            Self::Shared(variable) => variable.read(),
            Self::Unpoured => None,
        }
    }

    pub fn is_poured(&self) -> bool {
        match self {
            Self::Value(_) => true,
            Self::Shared(variable) => variable.is_poured(),
            Self::Unpoured => false,
        }
    }

    pub fn write(&mut self, value: Value) {
        match self {
            Self::Shared(variable) => variable.write(value),
            _ => *self = Self::Value(value),
        }
    }

    /// Calls `change` with the value, if there is one.
    pub fn update<T>(&mut self, change: impl FnOnce(&mut Value) -> T) -> Option<T> {
        match self {
            Self::Value(value) => Some(change(value)),
            Self::Shared(variable) => variable.update(change),
            Self::Unpoured => None,
        }
    }

    /// Moves the variable out of the stack, unless it already is, and returns it.
    pub fn share(&mut self) -> Rc<SharedVariable> {
        let value = match std::mem::take(self) {
            Self::Shared(variable) => {
                *self = Self::Shared(Rc::clone(&variable));
                return variable;
            }
            Self::Value(value) => Some(value),
            Self::Unpoured => None,
        };
        let variable = Rc::new(SharedVariable { value: RefCell::new(value) });
        *self = Self::Shared(Rc::clone(&variable));
        variable
    }
}

/// A variable that several recipes can read and assign. `None` means not poured yet.
pub struct SharedVariable {
    value: RefCell<Option<Value>>,
}

impl SharedVariable {
    pub fn read(&self) -> Option<Value> {
        self.value.borrow().clone()
    }

    pub fn is_poured(&self) -> bool {
        self.value.borrow().is_some()
    }

    pub fn write(&self, value: Value) {
        self.value.replace(Some(value));
    }

    /// Calls `change` with the value, if there is one.
    pub fn update<T>(&self, change: impl FnOnce(&mut Value) -> T) -> Option<T> {
        self.value.borrow_mut().as_mut().map(change)
    }
}

impl Drop for SharedVariable {
    fn drop(&mut self) {
        release(self.value.take().into_iter());
    }
}

const _: () = assert!(size_of::<Slot>() == size_of::<Value>());
