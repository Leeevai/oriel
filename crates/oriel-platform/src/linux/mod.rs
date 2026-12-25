//! Linux: what the program needs of it, piece by piece.

// Nothing uses this before all of it is there.
#![allow(dead_code)]

mod bus;
mod clipboard;
mod desktop;
mod dragged;
mod entries;
mod files;
mod formats;
mod icons;
mod keyboard;
mod locale;
mod login;
mod mail;
mod memory;
mod pictures;
mod wayland;
mod x11;

/// What the desktop knows this program as, which is also the name of its file
/// among the applications.
pub(crate) const ID: &str = "io.github.leeevai.Oriel";
