//! Trying widgets without a window.

use crate::{Button, Event, Look, Memory, Modifiers, Pass, Ui, Wishes, spoken::Spoken};
use oriel_core::settings::Appearance;
use oriel_draw::{Cache, Canvas, Pixmap, Point, PxRect, Rect};

/// Runs passes the way the window does.
pub struct Bench {
    pub memory: Memory,
    pub look: Look,
    pub now: f64,
    /// What was painted, with one pixel for each logical unit.
    pub target: Pixmap,
    cache: Cache,
}

impl Bench {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            memory: Memory::default(),
            look: Look::new(&Appearance::default(), None, Wishes::default()),
            now: 100.0,
            target: Pixmap::new(width, height),
            cache: Cache::new(),
        }
    }

    /// Waits for the installed fonts. Returns the names of their families.
    pub fn find_fonts(&mut self) -> Vec<String> {
        self.cache.fonts.load_installed();
        while self.cache.fonts.is_loading() {
            std::thread::yield_now();
            self.cache.end_frame();
        }
        self.cache.fonts.families()
    }

    pub fn paint<R>(&mut self, page: impl FnOnce(&mut Ui) -> R) -> R {
        self.memory.dirty.clear();
        self.memory.wakes.clear();
        self.pass(Pass::Paint, page)
    }

    /// What a screen reader finds.
    pub fn describe(&mut self, page: impl FnOnce(&mut Ui)) -> Spoken {
        self.pass(Pass::Describe, page);
        self.memory.spoken.take().expect("it was asked for")
    }

    pub fn send<R>(&mut self, event: Event, page: impl FnOnce(&mut Ui) -> R) -> R {
        self.pass(Pass::Update(Some(event)), page)
    }

    /// Does what the window does after an event: there is another pass as long as one
    /// changes something that others have looked at already.
    pub fn settle(&mut self, mut page: impl FnMut(&mut Ui)) {
        while std::mem::take(&mut self.memory.again) {
            self.pass(Pass::Update(None), &mut page);
        }
    }

    /// Moves the pointer somewhere and clicks. Returns what the last pass returned.
    pub fn click<R>(&mut self, x: f32, y: f32, mut page: impl FnMut(&mut Ui) -> R) -> R {
        let (button, held) = (Button::Primary, Modifiers::default());
        self.send(Event::Moved(Point::new(x, y)), &mut page);
        self.send(
            Event::Pressed {
                button,
                clicks: 1,
                held,
            },
            &mut page,
        );
        self.send(Event::Released(button), &mut page)
    }

    fn pass<R>(&mut self, pass: Pass, page: impl FnOnce(&mut Ui) -> R) -> R {
        let bounds = self.target.bounds();
        let shown = if matches!(pass, Pass::Paint) {
            bounds
        } else {
            PxRect::default()
        };
        let area = Rect::new(0.0, 0.0, bounds.width() as f32, bounds.height() as f32);
        let canvas = Canvas::new(&mut self.target, &mut self.cache, 1.0, shown);
        let mut ui = Ui::new(canvas, &self.look, &mut self.memory, area, pass, self.now);
        let result = page(&mut ui);
        ui.finish();
        result
    }
}
