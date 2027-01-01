//! Room for deep recursion.

use std::panic::resume_unwind;
use std::thread;

/// Enough for the interpreter's own depth limit, even in a debug build. The system
/// reserves it but uses only the part that is touched.
const STACK_BYTES: usize = 256 * 1024 * 1024;

/// Runs `work` on a thread with a large stack and returns its result.
///
/// # Panics
///
/// If the thread cannot be created, or if `work` panics.
pub fn with_deep_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    thread::scope(|scope| {
        thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, work)
            .expect("the system can start a thread")
            .join()
            .unwrap_or_else(|panic| resume_unwind(panic))
    })
}
