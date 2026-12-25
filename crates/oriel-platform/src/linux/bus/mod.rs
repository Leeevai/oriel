//! The rest of the desktop, piece by piece.

mod media;
mod session;

use std::sync::{Mutex, MutexGuard, PoisonError};

/// What two threads share. Nothing that could panic happens while it is locked.
fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}
