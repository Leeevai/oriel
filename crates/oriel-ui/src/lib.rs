//! The interface of Oriel.
//!
//! It is a function of what is known about the computer and of what the pointer
//! and the keyboard do. It draws into plain memory and returns what should be
//! done, so all of it can be tried and tested without a screen.

#![forbid(unsafe_code)]

mod action;
mod backdrop;
#[cfg(test)]
mod bench;
mod closed;
mod cover;
mod edit;
mod event;
mod glance;
mod ground;
mod header;
mod look;
pub mod motion;
mod news;
mod pages;
mod panel;
mod place;
mod presence;
mod shell;
pub mod spoken;
mod state;
mod thumbs;
mod transition;
mod ui;
mod view;
pub mod widgets;

pub use action::Action;
pub use edit::{Editor, Motion};
pub use event::{Button, Event, Key, Keyboard, Modifiers, Pointer};
pub use look::{Look, Wishes};
pub use news::News;
pub use place::{Place, Screen};
pub use presence::{Presence, Stage};
pub use shell::Shell;
pub use state::{Camera, Cover, Forgotten, Peek, State};
pub use ui::{Id, Memory, Pass, Response, Ui};
pub use view::View;
