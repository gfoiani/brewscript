//! Frees values without recursion.
//!
//! A list can hold a recipe, whose scope holds a list, and so on for millions of links.
//! Rust frees such a chain with one nested call per link, which would exhaust the native
//! stack. Here each container hands its contents to a queue instead, and only the
//! outermost release empties it.

use std::cell::RefCell;

use crate::value::Value;

thread_local! {
    /// `Some` while a release is in progress on this thread.
    static PENDING: RefCell<Option<Vec<Value>>> = const { RefCell::new(None) };
}

/// Frees what a container held. To be called when the container itself is dropped.
pub fn release(contents: impl Iterator<Item = Value>) {
    let containers: Vec<Value> =
        contents.filter(|value| matches!(value, Value::List(_) | Value::Recipe(_))).collect();
    if containers.is_empty() || !start_or_enqueue(containers) {
        return;
    }
    while let Some(value) = PENDING.with_borrow_mut(|pending| pending.as_mut()?.pop()) {
        drop(value);
    }
    PENDING.set(None);
}

/// Queues `containers`. The result is `true` when the caller has to empty the queue,
/// because nobody else is doing it.
fn start_or_enqueue(containers: Vec<Value>) -> bool {
    PENDING.with_borrow_mut(|pending| match pending {
        Some(queue) => {
            queue.extend(containers);
            false
        }
        None => {
            *pending = Some(containers);
            true
        }
    })
}
