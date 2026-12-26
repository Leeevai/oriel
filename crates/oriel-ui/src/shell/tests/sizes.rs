//! What can be seen while somebody changes a size.

use super::*;
use crate::{
    pages,
    spoken::{Kind, Part},
};
use oriel_core::settings::{self, Closing, Motion, Opening, Shape};

const BUTTON: Button = Button::Primary;

/// A desk with the settings of the panel on it.
fn desk(change: impl Fn(&mut State)) -> Desk {
    let mut state = Desk::new(Settings::default()).state;
    change(&mut state);
    let mut desk = Desk::new(Settings::default());
    (desk.shell, desk.state) = (Shell::new(&state), state);
    desk.shell.open(&desk.state, Some(View::Settings), desk.now);
    pages::settings::show(&mut desk.shell.panel.local, "panel");
    desk.shell.handle(&desk.state, None, desk.now);
    desk.skip(2.0);
    desk
}

fn notch(state: &mut State) {
    state.screen.notch = Some(Rect::new(400.0, 0.0, 200.0, 32.0));
}

fn island(state: &mut State) {
    state.settings.panel.shape = Shape::Island;
}

impl Desk {
    /// Sends something and does what comes of it with the settings, like the program.
    fn change(&mut self, event: Event) {
        self.send(event);
        for action in self.shell.take_actions() {
            if let Action::Set(key, value) = action {
                assert!(self.state.settings.set(key, &value), "{key}");
                self.shell.handle(&self.state, None, self.now);
            }
        }
    }

    /// Lets time pass where nobody looks at what happens on the way.
    fn skip(&mut self, seconds: f64) {
        for _ in 0..(seconds * 4.0) as usize {
            self.now += 0.25;
            self.paint();
        }
    }

    fn press(&mut self, at: Point) {
        self.change(Event::Moved(at));
        self.change(Event::Pressed {
            button: BUTTON,
            clicks: 1,
            held: Modifiers::default(),
        });
    }

    fn key(&mut self, key: Key) {
        let held = Modifiers::default();
        self.change(Event::Key { key, held });
    }

    /// Where a part of the page is that can be seen, from what a screen reader finds.
    fn hears(&mut self, is_it: impl Fn(&Part) -> bool) -> Option<Rect> {
        self.shell.handle(&self.state, None, self.now);
        let spoken = self.hear().expect("something has happened");
        let area = spoken.parts.iter().find(|part| is_it(part))?.area;
        (area.h >= 20.0).then_some(area)
    }

    /// The middle of the slider of a setting. Scrolls until that can be seen.
    fn find(&mut self, key: &str) -> Point {
        let name = settings::entry(key).unwrap().name();
        let is_it = |part: &Part| part.kind == Kind::Slider && part.name == name;
        let body = self.shell.body(self.now);
        self.point(body.right() - 140.0, body.center().y);
        for _ in 0..30 {
            if self.hears(is_it).is_some() {
                self.skip(1.0);
                let place = self.hears(is_it).expect("it stays there");
                let Point { x, y } = place.center();
                return Point::new(x.round(), y.round());
            }
            let (dx, dy, exact) = (0.0, -40.0, true);
            self.send(Event::Scrolled { dx, dy, exact });
            self.now += 0.05;
        }
        panic!("there is no {key}");
    }

    fn tries(&self) -> bool {
        self.shell.panel.is_trying()
    }

    /// What can be seen of the panel.
    fn stage(&self) -> Stage {
        self.shell.panel.stage()
    }

    /// Where a setting is that is on its own.
    fn alone(&self, key: &str) -> Rect {
        let place = self.shell.panel.floating(key, self.now);
        place.unwrap_or_else(|| panic!("{key} is on its page"))
    }

    /// Lets go and waits until the settings are back.
    fn let_go(&mut self) {
        self.change(Event::Released(BUTTON));
        self.skip(4.0);
        assert!(!self.tries());
    }
}

#[test]
fn the_closed_shape_can_be_seen_while_its_width_changes() {
    let key = "panel.idle_width";
    let mut desk = desk(|_| {});
    let at = desk.find(key);
    desk.press(at);
    assert!(desk.tries(), "it begins at once");
    assert_eq!(desk.stage(), Stage::Closed);
    let row = desk.alone(key);
    assert!(row.contains(at));
    let mut last = desk.state.settings.panel.idle_width;
    for step in 1..=10_u8 {
        desk.wait(0.05);
        desk.change(Event::Moved(Point::new(at.x - f32::from(step) * 3.0, at.y)));
        assert_eq!(desk.alone(key), row, "it stays under the pointer");
        let width = desk.state.settings.panel.idle_width;
        assert!(width <= last, "{width} after {last}");
        last = width;
    }
    desk.wait(30.0);
    assert!(desk.tries(), "it waits for as long as somebody holds it");
    let body = desk.shell.panel.body(desk.now);
    assert_eq!((body.w, body.h), (last, 30.0), "in its real size");
    assert!(desk.shell.is_open() && desk.shell.view() == View::Settings);
    desk.change(Event::Released(BUTTON));
    desk.wait(0.8);
    assert!(desk.tries(), "there is time to look at it");
    desk.skip(3.0);
    assert!(!desk.tries());
    assert_eq!(desk.stage(), Stage::Open);
    assert_eq!(desk.shell.panel.floating(key, desk.now), None);
    assert_eq!(desk.shell.next_wake(), None, "nothing goes on");
    assert_eq!(desk.find(key).y, at.y, "it is where it was");
}

#[test]
fn the_first_page_can_be_seen_while_the_width_changes() {
    let mut desk = desk(|_| {});
    let at = desk.find("panel.width");
    desk.press(at);
    desk.change(Event::Moved(Point::new(at.x - 30.0, at.y)));
    desk.wait(1.0);
    let shows = |desk: &Desk| desk.shell.shows(&desk.state);
    assert_eq!(shows(&desk), Some(View::Page(Page::Home)));
    let width = desk.state.settings.panel.width;
    assert_eq!(desk.shell.panel.body(desk.now).w, width);
    desk.let_go();
    assert_eq!(shows(&desk), Some(View::Settings));
    assert_eq!(desk.shell.next_wake(), None);
}

#[test]
fn the_settings_come_back_as_they_were() {
    let ways = [
        ("panel.height", Opening::Grow, Closing::Shrink),
        ("panel.idle_height", Opening::Drop, Closing::Lift),
        ("panel.idle_width", Opening::Zoom, Closing::Zoom),
        ("panel.position", Opening::Fade, Closing::Fade),
    ];
    for (key, opening, closing) in ways {
        let mut desk = desk(|state| {
            // Far down in the list, on low pages.
            state.settings.panel.height = 80.0;
            let appearance = &mut state.settings.appearance;
            (appearance.opening, appearance.closing) = (opening, closing);
        });
        let at = desk.find(key);
        desk.press(at);
        desk.let_go();
        // The value is the one at the pointer now, and stays that.
        desk.shell.memory.dirty_all();
        desk.paint();
        let before = desk.target.pixels().to_vec();
        desk.press(at);
        desk.wait(0.4);
        assert!(desk.tries() && desk.target.pixels() != before, "{key}");
        desk.let_go();
        assert!(desk.target.pixels() == before, "{key}");
    }
}

#[test]
fn escape_brings_the_settings_back_first() {
    let mut desk = desk(|_| {});
    let at = desk.find("panel.idle_width");
    desk.press(at);
    desk.wait(0.3);
    desk.key(Key::Escape);
    assert!(!desk.tries() && desk.shell.is_open());
    desk.change(Event::Moved(Point::new(at.x - 40.0, at.y)));
    assert!(!desk.tries(), "nobody holds it any more");
    desk.skip(3.0);
    assert!(desk.shell.is_open());
    desk.key(Key::Escape);
    assert!(!desk.shell.is_open());
}

#[test]
fn the_arrow_keys_show_it_too() {
    let key = "panel.idle_width";
    let mut desk = desk(|_| {});
    for _ in 0..80 {
        if desk.shell.panel.local.keyed == Some(key) {
            break;
        }
        desk.key(Key::Tab);
        desk.now += 0.05;
        desk.paint();
    }
    assert_eq!(desk.shell.panel.local.keyed, Some(key));
    desk.wait(0.5);
    let before = desk.state.settings.panel.idle_width;
    for step in 1..=5_u8 {
        desk.key(Key::Right);
        assert!(desk.tries());
        let width = desk.state.settings.panel.idle_width;
        assert_eq!(width, before + 5.0 * f32::from(step), "it keeps the keys");
        desk.wait(0.7);
    }
    desk.skip(3.0);
    assert!(!desk.tries() && desk.shell.is_open());
    desk.key(Key::Left);
    assert!(desk.tries(), "it has the keys after that too");
    desk.wait(0.4);
    // Everything else is for the settings.
    desk.key(Key::Tab);
    assert!(!desk.tries());
}

#[test]
fn between_the_shape_and_the_setting_there_is_nothing() {
    let mut desk = desk(|_| {});
    let at = desk.find("panel.idle_width");
    assert!(desk.shell.beside(desk.now).is_empty());
    desk.press(at);
    desk.wait(1.0);
    let parts = [desk.shell.body(desk.now), desk.shell.beside(desk.now)];
    let is_on = |at| parts.map(|part| part.contains(at));
    let middle = parts[0].center();
    assert_eq!(is_on(middle), [true, false]);
    assert_eq!(is_on(at), [false, true]);
    assert_eq!(is_on(Point::new(middle.x, 90.0)), [false, false]);
    desk.change(Event::Released(BUTTON));
    desk.skip(3.0);
    assert!(desk.shell.beside(desk.now).is_empty());
}

#[test]
fn what_is_set_back_is_shown_too() {
    let mut desk = desk(|state| state.settings.panel.idle_width = 300.0);
    let at = desk.find("panel.idle_width");
    let is_arrow = |part: &Part| part.more == "Set it back" || part.name == "Set it back";
    let arrow = desk.hears(is_arrow).expect("it has another value");
    assert!((arrow.center().y - at.y).abs() < 2.0, "{arrow:?}");
    desk.press(arrow.center());
    desk.change(Event::Released(BUTTON));
    let default = Settings::default().panel.idle_width;
    assert_eq!(desk.state.settings.panel.idle_width, default);
    assert!(desk.tries());
    desk.skip(3.0);
    assert!(!desk.tries() && desk.shell.is_open());
}

#[test]
fn the_panel_does_not_close_wherever_the_pointer_is() {
    let mut desk = desk(|_| {});
    let at = desk.find("panel.idle_width");
    desk.press(at);
    desk.change(Event::Moved(Point::new(20.0, 580.0)));
    desk.skip(5.0);
    assert!(desk.tries());
    desk.change(Event::Released(BUTTON));
    desk.change(Event::Left);
    desk.skip(10.0);
    assert!(!desk.tries() && desk.shell.is_open());
    // A click somewhere else only ends that.
    let at = desk.find("panel.idle_width");
    desk.press(at);
    desk.change(Event::Released(BUTTON));
    desk.wait(0.3);
    desk.change(Event::PressedOutside);
    assert!(!desk.tries() && desk.shell.is_open());
    desk.change(Event::PressedOutside);
    assert!(!desk.shell.is_open());
}

#[test]
fn it_goes_out_of_the_way_unless_somebody_is_at_it() {
    let key = "panel.width";
    let mut desk = desk(|state| state.settings.panel.height = 180.0);
    let at = desk.find(key);
    desk.press(at);
    let row = desk.alone(key);
    desk.change(Event::Released(BUTTON));
    desk.wait(0.9);
    assert_eq!(desk.alone(key), row);
    desk.change(Event::Left);
    desk.wait(0.15);
    assert!(desk.tries());
    let moved = desk.alone(key);
    assert!(moved.y > row.y, "{moved:?}");
    desk.skip(4.0);
    assert!(!desk.tries());
    assert_eq!(desk.find(key).y, at.y, "it is back on its page");
}

#[test]
fn a_screen_reader_hears_only_the_setting_and_the_news_meanwhile() {
    let key = "panel.width";
    let name = settings::entry(key).unwrap().name();
    let mut desk = desk(|state| state.settings.panel.height = 180.0);
    let at = desk.find(key);
    desk.press(at);
    desk.change(Event::Released(BUTTON));
    desk.change(Event::Left);
    let spoken = desk.hear().expect("it goes out of the way");
    let is_it = |part: &Part| part.kind == Kind::Slider && part.name == name;
    assert!(spoken.parts.iter().any(is_it));
    assert!(spoken.parts.iter().all(|part| part.name != "Settings"));
    desk.wait(0.15);
    assert_eq!(desk.hear(), Some(spoken), "it was read where it is going");
    let told = News::Copied("a line".into());
    desk.shell.tell(&desk.state, told, 3.0, desk.now);
    let spoken = desk.hear().expect("there are news");
    assert!(spoken.parts.iter().any(|part| part.kind == Kind::News));
    assert!(desk.tries());
}

#[test]
fn only_what_can_be_seen_is_shown() {
    let tries = |change: fn(&mut State), key: &str| {
        let mut desk = desk(change);
        let at = desk.find(key);
        desk.press(at);
        desk.wait(0.5);
        desk.tries().then(|| desk.stage())
    };
    assert_eq!(tries(|_| {}, "panel.position"), Some(Stage::Closed));
    assert_eq!(tries(|_| {}, "panel.gap"), None);
    assert_eq!(tries(island, "panel.gap"), Some(Stage::Closed));
    assert_eq!(tries(island, "panel.idle_height"), Some(Stage::Closed));
    assert_eq!(tries(notch, "panel.idle_width"), None);
    assert_eq!(tries(notch, "panel.width"), Some(Stage::Open));
    assert_eq!(tries(|_| {}, "panel.open_delay"), None);
}

#[test]
fn a_button_shows_the_closed_shape_and_the_open_panel() {
    let mut desk = desk(|_| {});
    let row = desk.find("panel.position");
    let is_eye = |part: &Part| part.name == "Look at the closed shape";
    let eye = desk.hears(is_eye).expect("it is beside the title").center();
    let click = |desk: &mut Desk| {
        desk.press(eye);
        desk.change(Event::Released(BUTTON));
    };
    click(&mut desk);
    assert!(desk.tries());
    desk.wait(1.0);
    assert_eq!(desk.stage(), Stage::Closed);
    desk.wait(1.0);
    assert_eq!(desk.shell.shows(&desk.state), Some(View::Page(Page::Home)));
    desk.skip(3.0);
    assert!(!desk.tries());
    assert_eq!(desk.shell.shows(&desk.state), Some(View::Settings));
    assert_eq!(desk.shell.next_wake(), None);
    assert_eq!(desk.find("panel.position"), row);
    // Another click ends it.
    click(&mut desk);
    desk.wait(0.3);
    assert!(desk.tries());
    click(&mut desk);
    desk.wait(0.1);
    assert!(!desk.tries() && desk.shell.is_open());
}

#[test]
fn without_motion_it_only_takes_the_time_to_look() {
    let mut desk = desk(|state| state.settings.appearance.motion = Motion::Off);
    let at = desk.find("panel.idle_width");
    desk.press(at);
    let body = desk.shell.panel.body(desk.now);
    assert_eq!(body.w, desk.state.settings.panel.idle_width);
    desk.change(Event::Released(BUTTON));
    let frames = desk.wait(4.0);
    assert!(frames < 12, "{frames}");
    assert!(!desk.tries());
    assert_eq!(desk.find("panel.idle_width").y, at.y);
}

#[test]
fn nothing_is_left_behind_on_the_way() {
    let mut pair = Pair([0; 2].map(|_| desk(|_| {})));
    let at = pair.0[0].find("panel.idle_width");
    pair.0[1].find("panel.idle_width");
    for desk in &mut pair.0 {
        desk.press(at);
        assert!(desk.tries());
    }
    for step in 0..16 {
        if step == 6 {
            for desk in &mut pair.0 {
                desk.change(Event::Released(BUTTON));
                // Nothing moves until the settings come back.
                desk.wait(0.9);
            }
        }
        let stale = pair.pass(at.y);
        assert!(stale < 40, "{stale} pixels, step {step}");
    }
}
