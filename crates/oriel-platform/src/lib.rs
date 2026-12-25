//! What a program and the window system say to each other, in words that fit
//! every system.
//!
//! The program is a [`Handler`]. It is told what happens, and answers through a
//! [`Host`], which places the window, shows frames, keeps time and reaches the
//! rest of the system. All of that happens on the main thread. Other threads
//! send a [`Message`] through a [`Proxy`].

#![warn(missing_docs)]

#[cfg(target_os = "macos")]
mod macos;
mod paths;

pub use oriel_ui::{Event, Pointer, Screen};
pub use paths::Folders;

use oriel_draw::{Pixmap, PxRect, Rect};

/// A screen, as the system describes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    /// What the system calls it.
    pub name: String,
    /// Its size, scale and notch.
    pub screen: Screen,
    /// Whether the menu bar is on it.
    pub main: bool,
}

/// The program, as the window system sees it. Everything runs on the main thread.
pub trait Handler: 'static {
    /// The window exists now.
    fn start(&mut self, host: &mut dyn Host);
    /// Something happened to the window.
    fn event(&mut self, host: &mut dyn Host, event: Event);
    /// The time asked for with [`Host::wake_at`] has come, or a frame is due.
    fn wake(&mut self, host: &mut dyn Host);
    /// Screens were added, removed or changed.
    fn displays_changed(&mut self, host: &mut dyn Host);
    /// The program ends.
    fn stop(&mut self, host: &mut dyn Host);
}

/// The window system, as the program sees it.
pub trait Host {
    /// Seconds since the program started.
    fn now(&self) -> f64;
    /// The screens, with the main one first.
    fn displays(&self) -> &[Display];
    /// Puts the window at `area` on a display, in logical units from its top left.
    fn place(&mut self, display: usize, area: Rect);
    /// Shows pixels, as many as the window has. `changed` says which differ.
    fn present(&mut self, pixels: &Pixmap, changed: &[PxRect]);
    /// Asks for [`Handler::wake`] at a time, or never. The last call counts.
    fn wake_at(&mut self, time: Option<f64>);
    /// Ends the program.
    fn quit(&mut self);
}

/// Runs a program until it quits.
pub fn run(handler: impl Handler) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::run(Box::new(handler))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = handler;
        Err("there is no window for this system yet".into())
    }
}
