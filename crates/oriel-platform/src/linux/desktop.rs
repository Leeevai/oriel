//! What X11 and Wayland both do for the program.

use crate::{Display, Event, Frame, Message, Request};
use oriel_core::keys::Chord;
use oriel_draw::Point;
use oriel_ui::{Button, Keyboard, Pointer};
use std::{os::fd::BorrowedFd, time::Instant};

/// How long, in milliseconds, and how far apart, in logical units, two presses
/// can be to count as one double click.
const TWICE: (u32, f32) = (400, 5.0);

/// Something that the window system told.
pub(crate) enum News {
    Event(Event),
    Message(Message),
    /// The display is about to show another frame. What is painted now will be
    /// seen in this many seconds.
    Frame(f64),
    /// The screens are different.
    Displays,
}

/// A window system, with the one window on it.
pub(crate) trait Desktop {
    /// Something can be read from here when there is news.
    fn wire(&self) -> BorrowedFd<'_>;
    /// Sends what waits to be sent, and reads all that has arrived. An error
    /// means that the window system is gone.
    fn read(&mut self, news: &mut Vec<News>) -> Result<(), String>;
    /// When to read again even if nothing arrives.
    fn due(&self) -> Option<Instant>;
    fn displays(&self) -> &[Display];
    /// The top left of a display among all of them in pixels, if programs may know that.
    fn corner(&self, display: usize) -> Option<(i32, i32)>;
    fn present(&mut self, frame: &Frame);
    fn hide(&mut self, display: usize);
    /// Tells when somebody goes to another window, or stops doing so.
    fn follow_front(&mut self, on: bool);
    fn front_display(&mut self) -> Option<usize>;
    fn pointer_display(&mut self) -> Option<usize>;
    /// Tells of every frame of the display, or stops doing so.
    fn animate(&mut self, on: bool);
    fn show_pointer(&mut self, pointer: Pointer);
    fn take_keys(&mut self, needed: Keyboard);
    fn watch_clicks(&mut self, on: bool);
    fn drag(&mut self, paths: &[String]);
    /// Registers shortcuts, if the window system itself can do that, and says
    /// which are taken.
    fn shortcuts(&mut self, wanted: &[(Request, Chord)]) -> Option<Vec<Chord>>;
    /// Something that lets another program put its window in front.
    fn token(&mut self) -> Option<String>;
}

/// Adds news. Only the last of several positions of the pointer matters.
pub(crate) fn tell(news: &mut Vec<News>, event: Event) {
    if matches!(event, Event::Moved(_))
        && let Some(News::Event(last @ Event::Moved(_))) = news.last_mut()
    {
        *last = event;
    } else {
        news.push(News::Event(event));
    }
}

/// Counts presses that come soon after each other at the same place.
#[derive(Default)]
pub(crate) struct Clicks {
    last: Option<(Button, u32, Point)>,
    count: u8,
}

impl Clicks {
    /// A button was pressed at a time in milliseconds. The answer is 2 for a
    /// double click and 3 for a triple click.
    pub fn press(&mut self, button: Button, time: u32, at: Point) -> u8 {
        let again = self.last.is_some_and(|(other, before, place)| {
            let near = (at.x - place.x).abs().max((at.y - place.y).abs()) <= TWICE.1;
            other == button && time.wrapping_sub(before) <= TWICE.0 && near
        });
        self.count = if again { self.count % 3 + 1 } else { 1 };
        self.last = Some((button, time, at));
        self.count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presses_in_a_row_are_counted() {
        let mut clicks = Clicks::default();
        let at = Point::new(10.0, 10.0);
        let mut press = |button, time, at| clicks.press(button, time, at);
        assert_eq!(press(Button::Primary, 1000, at), 1);
        assert_eq!(press(Button::Primary, 1200, Point::new(12.0, 9.0)), 2);
        assert_eq!(press(Button::Primary, 1400, at), 3);
        assert_eq!(press(Button::Primary, 1600, at), 1);
        assert_eq!(press(Button::Primary, 2100, at), 1, "too late");
        assert_eq!(press(Button::Secondary, 2200, at), 1);
        assert_eq!(press(Button::Secondary, 2300, Point::new(30.0, 10.0)), 1);
        // The time starts again from zero after 49 days.
        assert_eq!(press(Button::Primary, u32::MAX - 100, at), 1);
        assert_eq!(press(Button::Primary, 100, at), 2);
    }

    #[test]
    fn only_the_last_position_is_told() {
        let mut news = Vec::new();
        let moved = |x: f32| Event::Moved(Point::new(x, 0.0));
        for event in [moved(1.0), moved(2.0), Event::Left, moved(3.0)] {
            tell(&mut news, event);
        }
        let events = news.iter().map(|item| match item {
            News::Event(event) => event.clone(),
            _ => panic!("nothing else was told"),
        });
        let events: Vec<_> = events.collect();
        assert_eq!(events, [moved(2.0), Event::Left, moved(3.0)]);
    }
}
