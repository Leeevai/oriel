//! The rest of the desktop, piece by piece.

mod media;
mod portal;
mod session;
mod tray;

use std::sync::{Mutex, MutexGuard, PoisonError};

/// How the desktop is set up, as far as it says so.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Taste {
    pub twelve_hours: Option<bool>,
    pub reduce_motion: bool,
    /// Whether things are dark on light.
    pub light: bool,
}

/// What two threads share. Nothing that could panic happens while it is locked.
fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}
