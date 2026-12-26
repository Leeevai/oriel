//! What a size looks like, while somebody changes it.
//!
//! The settings make room for what it is about: the closed shape, or the open panel
//! with its first page, in their real size and place. Only the setting itself stays
//! where it is, on a card of its own, so that the pointer does not lose it. Some time
//! after the last change, the settings come back as they were.

use super::Panel;
use crate::{Stage, State, Ui, View, closed, motion::FRAME, motion::Tween, pages};
use oriel_draw::{Color, Point, Rect, Shape};

/// How long everything can be seen after the last change, in seconds.
const LINGER: f64 = 1.1;
/// How long the closed shape and then the open panel can be seen when somebody only wants
/// to look at them.
const LOOK: f64 = 1.4;
/// The least distance between the panel and the card, where there is a choice.
const APART: f32 = 12.0;
/// How far the card reaches beyond the setting, and its shadow beyond the card.
const EDGE: f32 = 3.0;
const SHADOW: f32 = 28.0;
/// The window only grows in steps of this. It would change all the time otherwise.
const STEP: f32 = 60.0;

/// A look at something instead of the settings.
pub(super) struct Trial {
    /// What can be seen, until the settings come back.
    shows: Option<Stage>,
    /// What can be seen after that.
    next: Option<Stage>,
    row: Row,
    /// When they come back. Never while a button is held.
    until: f64,
    /// How wide the page of the settings was before.
    page: f32,
}

/// The setting that is changed, or the title with the button that somebody clicked.
struct Row {
    key: &'static str,
    /// Where it was when that began.
    from: Rect,
    /// Where it belongs on the page once that is back.
    home: Option<Rect>,
    /// How far down it went, out of the way.
    aside: Tween,
    /// 1 while it is on its own, and 0 once it is back on the page.
    away: Tween,
    /// How much there is of its card.
    card: Tween,
    /// Every place it has been to.
    room: Rect,
}

impl Row {
    fn place(&self, now: f64) -> Rect {
        self.between(self.aside.at(now), self.away.at(now))
    }

    /// Where it is going.
    fn goal(&self) -> Rect {
        self.between(self.aside.target(), self.away.target())
    }

    fn between(&self, aside: f32, away: f32) -> Rect {
        let alone = self.from.shifted(0.0, aside);
        self.home.unwrap_or(alone).mix(alone, away)
    }

    /// Goes out of the way of `panel`, as far as it has to.
    fn make_room(&mut self, panel: Rect, screen: f32, pace: f32, now: f64) {
        let hides = !panel.intersect(self.from.inset(-APART)).is_empty();
        let down = if hides {
            let least = panel.bottom() + APART - self.from.y;
            least.min(screen - APART - self.from.bottom()).max(0.0)
        } else {
            0.0
        };
        if self.aside.target() != down {
            self.aside.go(down, 0.24 * pace, now);
            self.room = self.room.union(self.from.shifted(0.0, down));
        }
    }
}

/// What a setting is about that has a size or a place, if that can be seen at all.
pub(crate) fn shows(key: &str, state: &State) -> Option<Stage> {
    const OPEN: [&str; 2] = ["panel.width", "panel.height"];
    const CLOSED: [&str; 10] = [
        "panel.shape",
        "panel.position",
        "panel.idle_width",
        "panel.idle_height",
        "panel.gap",
        "panel.extra_width",
        "panel.extra_height",
        "panel.closed_left",
        "panel.closed_right",
        "panel.hide_idle",
    ];
    const MUSIC: [&str; 3] = [
        "player.visualizer",
        "player.closed_artwork",
        "player.closed_title",
    ];
    let stage = if OPEN.contains(&key) {
        Stage::Open
    } else if CLOSED.contains(&key) || MUSIC.contains(&key) && closed::has_music(state) {
        Stage::Closed
    } else {
        return None;
    };
    let idle = pages::settings::why_idle(key, state).is_some();
    (!idle).then_some(stage)
}

impl Panel {
    /// How much of the panel there is to be seen. While a size is tried out, that is not
    /// what people opened or closed.
    pub fn stage(&self) -> Stage {
        let shows = self.trial.as_ref().and_then(|trial| trial.shows);
        shows.unwrap_or(self.presence.stage())
    }

    /// The page that can be seen while it is open.
    pub fn seen(&self, state: &State) -> View {
        match &self.trial {
            Some(trial) if trial.shows == Some(Stage::Open) => View::first(state),
            _ => self.view,
        }
    }

    /// Whether there is something else to be seen than the settings, for a moment.
    pub fn is_trying(&self) -> bool {
        self.trial
            .as_ref()
            .is_some_and(|trial| trial.shows.is_some())
    }

    /// How wide the page of the settings was, while that is out of sight.
    pub(super) fn page_before(&self) -> Option<f32> {
        let trial = self.trial.as_ref()?;
        trial.shows.map(|_| trial.page)
    }

    /// Shows what a setting does that somebody changes, if it is about something that can
    /// be seen. `place` is where it is on the page.
    pub fn try_out(&mut self, ui: &mut Ui, state: &State, key: &'static str, place: Rect) {
        let Some(shows) = shows(key, state) else {
            return;
        };
        let until = if ui.memory.held.is_some() {
            f64::INFINITY
        } else {
            ui.now() + LINGER
        };
        if let Some(trial) = self.trial.as_mut().filter(|trial| trial.shows.is_some()) {
            trial.until = until;
        } else {
            self.show(ui, state, (shows, until), key, place);
        }
    }

    /// Shows the closed shape and then the open panel, each for a moment, or ends that.
    /// `place` is where the title is on the page.
    pub fn look_around(&mut self, ui: &mut Ui, state: &State, title: &'static str, place: Rect) {
        let now = ui.now();
        if let Some(trial) = self.trial.as_mut().filter(|trial| trial.shows.is_some()) {
            (trial.next, trial.until) = (None, now);
            return;
        }
        self.show(ui, state, (Stage::Closed, now + LOOK), title, place);
        if let Some(trial) = &mut self.trial {
            trial.next = Some(Stage::Open);
        }
    }

    /// Goes on to the next thing to look at. Returns whether there is one.
    pub fn look_further(&mut self, now: f64) -> bool {
        let Some(trial) = &mut self.trial else {
            return false;
        };
        let next = trial.next.take();
        if next.is_some() {
            (trial.shows, trial.until) = (next, now + LOOK);
        }
        next.is_some()
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        state: &State,
        (shows, until): (Stage, f64),
        key: &'static str,
        place: Rect,
    ) {
        let (now, pace) = (ui.now(), ui.look.pace);
        let page = self.page_width(state);
        let before = self.seen(state);
        // It may still be on its way back from the last time.
        let last = self.trial.take().map(|trial| trial.row);
        let mut card = last.map_or(Tween::default(), |row| row.card);
        card.go(1.0, 0.16 * pace, now);
        self.rehearsal = None;
        self.trial = Some(Trial {
            shows: Some(shows),
            next: None,
            row: Row {
                key,
                from: place,
                home: None,
                aside: Tween::default(),
                away: Tween::resting(1.0),
                card,
                room: place,
            },
            until,
            page,
        });
        self.change_page(before, self.seen(state), state, pace, now);
        ui.redraw_everything();
    }

    /// Lets the page be seen again that was there before.
    pub(super) fn end_trial(&mut self, pace: f32, now: f64) {
        if let Some(trial) = self.trial.as_mut().filter(|trial| trial.shows.is_some()) {
            trial.shows = None;
            trial.row.away.go(0.0, 0.3 * pace, now);
        }
    }

    /// Lets the settings come back in a moment. Nobody holds the button any more.
    pub fn let_go(&mut self, now: f64) {
        let held = |trial: &&mut Trial| trial.until.is_infinite();
        if let Some(trial) = self.trial.as_mut().filter(held) {
            trial.until = now + LINGER;
        }
    }

    /// When the settings come back.
    pub fn tries_until(&self) -> Option<f64> {
        let trial = self.trial.as_ref().filter(|_| self.is_trying())?;
        trial.until.is_finite().then_some(trial.until)
    }

    /// Whether the setting goes back to its place on the page. If not, it only fades.
    fn goes_home(&self) -> bool {
        self.presence.is_open() && self.view == View::Settings
    }

    /// Leaves the setting to its page once it is there. Returns whether that happened.
    pub fn put_back(&mut self, now: f64) -> bool {
        let Some(Trial {
            shows: None, row, ..
        }) = &self.trial
        else {
            return false;
        };
        let rests = self.is_still(now) && self.turn.is_done(now);
        let settled = rests && row.card.is_done(now) && row.card.target() == 0.0;
        let settled = settled && row.home.is_some();
        let there = row.away.is_done(now) && (settled || !self.goes_home());
        if there {
            self.trial = None;
        }
        there
    }

    /// Where a setting is that is not on its page.
    pub fn floating(&self, key: &str, now: f64) -> Option<Rect> {
        let trial = self.trial.as_ref().filter(|trial| trial.row.key == key)?;
        Some(trial.row.place(now))
    }

    /// Where it is while it can be used on its own.
    pub fn beside(&self, now: f64) -> Option<Rect> {
        let trial = self.trial.as_ref().filter(|trial| trial.shows.is_some())?;
        Some(trial.row.place(now))
    }

    /// Whether a place belongs to the setting that is changed.
    pub fn is_on_trial(&self, at: Point, now: f64) -> bool {
        self.beside(now).is_some_and(|place| place.contains(at))
    }

    /// Everything of the screen that is needed for that besides the panel. It hardly ever
    /// changes, as the window should not either.
    pub(super) fn with_trial(&self, window: Rect) -> Rect {
        let Some(trial) = &self.trial else {
            return window;
        };
        let all = window.union(trial.row.room.inset(-SHADOW));
        let (x, y) = ((all.x / STEP).floor() * STEP, all.y.min(window.y));
        let right = (all.right() / STEP).ceil() * STEP;
        let bottom = (all.bottom() / STEP).ceil() * STEP;
        Rect::new(x, y, right - x, bottom - y)
    }

    /// Finds out where the setting belongs, once its page comes back. The list is
    /// scrolled so that it is where it was.
    pub(super) fn look_for_home(&mut self, ui: &mut Ui, state: &State) {
        let Some(trial) = self.trial.as_ref().filter(|trial| trial.shows.is_none()) else {
            return;
        };
        if !self.goes_home() {
            return;
        }
        let (key, first) = (trial.row.key, trial.row.home.is_none());
        let y = first.then_some(trial.row.from.y);
        let (_, page) = self.areas(self.view, state, self.goal());
        let home = pages::settings::place_of(ui, page, key, y, state, self);
        if home.is_none() {
            // Somebody went on to another section.
            self.trial = None;
            ui.redraw_everything();
        } else if let Some(trial) = &mut self.trial {
            trial.row.home = home;
        }
    }

    /// The setting on its card, above everything else.
    pub(super) fn draw_trial(&mut self, ui: &mut Ui, state: &State) {
        let (now, pace) = (ui.now(), ui.look.pace);
        let (panel, pose) = (self.goal(), self.pose(now));
        let (still, goes_home) = (self.is_still(now), self.goes_home());
        let Some(Trial { shows, row, .. }) = &mut self.trial else {
            return;
        };
        if shows.is_some() {
            let pointer = ui.memory.pointer;
            let pointed = pointer.is_some_and(|at| row.place(now).contains(at));
            if ui.memory.held.is_none() && !pointed {
                row.make_room(panel, state.screen.size.h, pace, now);
            }
        }
        let place = if ui.describes() {
            row.goal()
        } else {
            row.place(now)
        };
        // It needs its card for as long as its page is not behind it, where it will be.
        let settled = pose.solid == 1.0 && pose.size == 1.0 && pose.corner.y == pose.sheet.y;
        let bare = still || settled && pose.body.encloses(place.intersect(panel));
        let card = if shows.is_none() && goes_home && bare {
            0.0
        } else {
            1.0
        };
        if row.card.target() != card {
            row.card.go(card, 0.16 * pace, now);
        }
        let moves = !(row.card.is_done(now) && row.aside.is_done(now));
        if moves || shows.is_none() {
            ui.redraw_at(now + FRAME, row.room.union(panel).inset(-SHADOW));
        }
        let glides = !(row.away.is_done(now) && row.aside.is_done(now));
        let (key, card) = (row.key, row.card.at(now));
        let seen = if shows.is_some() || goes_home {
            1.0
        } else {
            row.away.at(now)
        };
        ui.faded(seen, |ui| {
            ui.faded(card, |ui| {
                let look = ui.look;
                let shape = Shape::Rounded(place.inset(-EDGE), 14.0.into());
                ui.canvas.shadow(shape, 16.0, Color::BLACK.faded(0.45));
                ui.canvas.fill(shape, look.background.mix(look.text, 0.13));
                ui.canvas.outline(shape, 0.5, look.line);
            });
            let saved = ui.canvas.save();
            ui.canvas.set_exact(glides);
            pages::settings::draw_alone(ui, place, key, state, self);
            ui.canvas.restore(saved);
        });
    }
}
