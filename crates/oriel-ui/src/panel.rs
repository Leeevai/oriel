//! Everything that is drawn: the shape, its header and its pages.

mod trial;

use crate::{
    Action, Event, Id, Key, Place, Presence, Stage, State, Ui, View, backdrop, closed,
    cover::{self, Covers},
    glance::Glances,
    header::{self, Picked},
    motion::{FRAME, Spring},
    news::{self, News},
    pages,
    spoken::Kind,
    thumbs::Thumbs,
    transition::{Ends, Extent, Passage, Pose, Sight, Springs, Turn, Way},
};
use oriel_core::{
    clipboard::ClipContent,
    media::MediaState,
    settings::{Closing, FirstPage, Motion, Opening, Page, Turning},
};
use oriel_draw::{Point, Rect, Size};
use trial::Trial;

pub(crate) use trial::shows;

/// Seconds until the panel opens again if it only shows how it closes and opens.
const PAUSE: f32 = 0.5;

/// What the panel shows of the ways that somebody chooses for it.
#[derive(Clone, Copy, PartialEq)]
enum Rehearsal {
    /// It closes, and opens again once it has done that, but not before some time.
    Closes(f64),
    Opens,
}

/// Space around the open panel for its shadow.
const MARGIN: f32 = 30.0;

/// How high the edge is at which a page fades out while there is no room for all of it.
const SOFT: f32 = 30.0;

/// How far two fingers have to move to turn a page.
const SWIPE: f32 = 50.0;

/// What the closed shape is for a screen reader: a button.
pub(crate) const CLOSED: &str = "closed shape";

/// How many entries of the clipboard keep their pictures while it is closed. No more can
/// be seen before somebody scrolls.
const FIRST_CLIPS: usize = 20;

pub(crate) struct Panel {
    pub place: Place,
    pub presence: Presence,
    pub actions: Vec<Action>,
    /// Whether it was opened with the keyboard, and has it until it closes.
    pub listens: bool,
    /// Whether typing starts the launcher, also on a page that has a field itself.
    pub launches: bool,
    pub view: View,
    /// The page that people chose, while something else showed them another one.
    pub visits: Option<View>,
    /// How the page changes.
    turn: Turn,
    /// The page that makes room for it.
    leaving: View,
    /// How far a swipe went, and when it last moved.
    swiped: (f32, f64),
    pub local: pages::Local,
    pub covers: Covers,
    /// What plays, or did so last.
    pub played: MediaState,
    /// What there was on the closed shape last.
    pub closed: closed::Content,
    /// Whether the artwork moves between the closed shape and the page. Neither of
    /// them draws it then.
    pub carries: bool,
    /// Small copies of pictures that were copied.
    pub thumbs: Thumbs,
    /// What is told below the closed shape.
    pub news: Option<News>,
    /// What a screen reader says, also while the panel is open, and until when.
    pub told: Option<(News, f64)>,
    /// The small things that people put on it.
    pub glances: Glances,
    /// The middle of its upper edge.
    anchor: [Spring; 2],
    /// The size of the closed shape, or of the notice below it.
    small: Extent,
    /// The size of the open panel.
    large: Extent,
    /// How far down its page begins.
    top: Spring,
    /// Where it is between the two.
    passage: Passage,
    /// Everything the shape covered since it started to move.
    trail: Option<Rect>,
    /// How everything moves by now, and what is shown of that.
    ways: Option<(Motion, Opening, Closing, Turning)>,
    rehearsal: Option<Rehearsal>,
    /// What can be seen instead of the settings while somebody changes a size.
    trial: Option<Trial>,
}

/// The middle of the upper edge, without a movement.
fn resting(place: &Place) -> [Spring; 2] {
    let Point { x, y } = place.anchor();
    [x, y].map(Spring::resting)
}

impl Panel {
    pub fn new(state: &State) -> Self {
        let place = Place::new(&state.screen, &state.settings);
        Self {
            place,
            presence: Presence::default(),
            actions: Vec::new(),
            listens: false,
            launches: false,
            view: View::default(),
            visits: None,
            turn: Turn::default(),
            leaving: View::default(),
            swiped: (0.0, 0.0),
            local: pages::Local::default(),
            covers: Covers::default(),
            played: MediaState::default(),
            closed: closed::Content::default(),
            carries: false,
            thumbs: Thumbs::default(),
            news: None,
            told: None,
            glances: Glances::default(),
            anchor: resting(&place),
            small: Extent::resting(place.idle.size(), 0.0),
            large: Extent::resting(place.idle.size(), 0.0),
            top: Spring::resting(0.0),
            passage: Passage::default(),
            trail: None,
            ways: None,
            rehearsal: None,
            trial: None,
        }
    }

    /// Has it go to another place, or be there at once if there is no way.
    pub fn move_to(&mut self, place: Place) {
        if !place.follows(&self.place) {
            self.anchor = resting(&place);
        }
        self.place = place;
    }

    /// The size of the closed shape, with a notice if there is one, and how far its middle
    /// is beside that of an empty one.
    fn closed_size(&self, state: &State) -> (Size, f32) {
        match self.stage() {
            Stage::Peek => news::size(state, &self.place, &self.glances),
            Stage::Closed | Stage::Open => closed::size(state, &self.place, &self.glances),
        }
    }

    /// The width of the open panel once it does not move.
    fn open_width(&self, state: &State) -> f32 {
        let w = closed::open_width(state, &self.place, &self.glances);
        self.place.body(Size { w, h: 0.0 }).w
    }

    /// The width of a page then.
    pub fn page_width(&self, state: &State) -> f32 {
        let width = || self.open_width(state) - 2.0 * state.settings.appearance.padding;
        self.page_before().unwrap_or_else(width)
    }

    fn open_size(&self, state: &State) -> Size {
        self.size_with(self.seen(state), state)
    }

    /// The size of the open panel with some page.
    fn size_with(&self, view: View, state: &State) -> Size {
        let width = self.open_width(state);
        let page = pages::height(view, state, &self.local);
        let content = page + state.settings.appearance.padding;
        Size {
            w: width,
            h: self.header_height(state) + content,
        }
    }

    /// Height of what is above the page in the open panel.
    pub fn header_height(&self, state: &State) -> f32 {
        let w = self.open_width(state);
        let row = self.place.body(Size { w, h: 1.0 });
        let row = row.inset_xy(state.settings.appearance.padding, 0.0);
        header::height(row, self.place.notch, state)
    }

    /// The closed shape and the open panel, where both are now.
    fn ends(&self, now: f64) -> [Rect; 2] {
        let [x, y] = self.anchor.map(|spring| spring.at(now));
        let place = |end: &Extent| self.place.body_at(Point::new(x, y), end.at(now));
        [&self.small, &self.large].map(place)
    }

    /// The closed shape and the open panel, where both are going.
    fn last_ends(&self) -> [Rect; 2] {
        let [x, y] = self.anchor.map(|spring| spring.target());
        let place = |end: &Extent| self.place.body_at(Point::new(x, y), end.target());
        [&self.small, &self.large].map(place)
    }

    /// What can be seen now.
    fn pose(&self, now: f64) -> Pose {
        let [closed, open] = self.ends(now);
        let hangs = self.place.hangs;
        let ends = Ends {
            closed,
            open,
            hangs,
        };
        let mut pose = self.passage.pose(ends, now);
        pose.corner.y += self.lag(now) * pose.size;
        pose
    }

    /// How far everything on the panel is below its place. When the icons go below a notch
    /// or back beside it, all of it goes along with the lower edge.
    pub fn lag(&self, now: f64) -> f32 {
        self.top.at(now) - self.top.target()
    }

    /// What can be seen once nothing moves any more.
    fn end_pose(&self) -> Pose {
        let [closed, open] = self.last_ends();
        if self.stage() == Stage::Open {
            Pose::open(open)
        } else {
            Pose::closed(closed, open)
        }
    }

    /// The shape as it is now, without the curves at its top.
    pub fn body(&self, now: f64) -> Rect {
        let covers = self.pose(now).covers();
        if self.rehearsal.is_some() {
            // It is still open for everybody who points at it.
            covers.union(self.last_ends()[1])
        } else {
            covers
        }
    }

    /// The size at the end of its way.
    fn end(&self) -> &Extent {
        if self.passage.opens() {
            &self.large
        } else {
            &self.small
        }
    }

    /// Where the shape is going.
    fn goal(&self) -> Rect {
        let [closed, open] = self.last_ends();
        if self.passage.opens() { open } else { closed }
    }

    /// Around everything that can be used: the shape, where it is and where it is going,
    /// and what is beside it for a moment.
    pub fn reach(&self, now: f64) -> Rect {
        let beside = self.beside(now).unwrap_or_default();
        self.body(now).union(beside).union(self.goal())
    }

    /// Asks for something. When that opens a link, the panel closes too, since it would
    /// be in front of what opens.
    pub fn act(&mut self, action: Action) {
        let leaves = matches!(action, Action::OpenLink(_));
        self.actions.push(action);
        if leaves {
            self.actions.push(Action::Close);
        }
    }

    /// Takes in what plays. Returns whether the artwork is another one.
    pub fn follow(&mut self, state: &State, pace: f32, now: f64) -> bool {
        if state.media.has_content() && self.played != state.media {
            self.played.clone_from(&state.media);
        }
        self.covers.follow(state, now, pace)
    }

    /// What happens once it is closed. The next time, it is something else that people
    /// look for, and on a page of their own choice.
    pub fn rest(&mut self, state: &State) {
        self.local.forget();
        let view = self.visits.take().unwrap_or(self.view);
        let first = state.settings.panel.first_page == FirstPage::First;
        self.view = match view {
            // It waits for an answer, however often the panel closes.
            View::Welcome => view,
            _ if first || !View::all(state).contains(&view) => View::first(state),
            _ => view,
        };
    }

    /// Lets go of pictures that came into sight by scrolling. Those that are seen first
    /// stay, so that it opens again as quickly.
    pub fn give_back(&mut self, state: &State) {
        let rows = state
            .clips
            .find("", None, state.settings.clipboard.pinned_first);
        let first = rows.into_iter().take(FIRST_CLIPS);
        let clips = first.filter_map(|row| state.clips.at(row));
        self.thumbs
            .keep_only(clips.filter_map(|clip| match &clip.content {
                ClipContent::Image { thumbnail, .. } => Some(thumbnail.clone()),
                _ => None,
            }));
        let height = pages::height(View::Page(Page::Launcher), state, &self.local);
        let room = Rect::new(0.0, 0.0, state.settings.panel.width, height);
        let icons = pages::launcher::first(room, state);
        if state.icons.len() > icons.len() {
            self.actions.push(Action::KeepIcons(icons));
        }
    }

    /// Pulls the shape to where it should be. `pace` is 0 if nothing should move.
    pub fn aim(&mut self, state: &State, pace: f32, now: f64) {
        let appearance = &state.settings.appearance;
        let springs = Springs::new(appearance.motion, pace);
        let plays = self.is_rehearsing();
        let hides = self.rehearse(state, springs, now);
        if plays && !self.is_rehearsing() && self.presence.is_open() {
            // Where a window only has the pointer on what is painted, that has left by now.
            self.presence.stay();
        }
        if self.is_still(now) && self.rehearsal.is_none() && !self.is_trying() {
            self.trail = None;
        }
        let covered = self.body(now).union(self.goal());
        let open = self.stage() == Stage::Open && !hides;
        let opens = self.passage.opens();
        // One of the ends is out of sight then, and needs no time to change.
        let rests = self.passage.is_done(now);
        let mut moves = opens != open;
        if !open || !rests {
            let (size, seen) = (self.closed_size(state), !rests || !opens);
            moves |= self.small.aim(size, springs.filter(|_| seen), now);
        }
        if open || !rests {
            let (size, seen) = ((self.open_size(state), 0.0), !rests || opens);
            moves |= self.large.aim(size, springs.filter(|_| seen), now);
            let top = self.header_height(state);
            if self.top.target() != top {
                Springs::pull(springs.filter(|_| seen), &mut self.top, top, now);
            }
        }
        if opens != open {
            let way = if open {
                Way::opening(appearance.opening)
            } else {
                Way::closing(appearance.closing)
            };
            self.passage.go(open, way, springs, now);
        }
        let anchor = self.place.anchor();
        for (spring, target) in self.anchor.iter_mut().zip([anchor.x, anchor.y]) {
            if spring.target() != target {
                Springs::pull(springs, spring, target, now);
                moves |= springs.is_some();
            }
        }
        if moves {
            self.trail = Some(self.trail.map_or(covered, |trail| trail.union(covered)));
        }
    }

    /// Starts over from the edge of the screen.
    pub fn arrive(&mut self) {
        let (size, aside) = self.small.target();
        let edge = Extent::resting(Size { h: 0.0, ..size }, aside);
        (self.small, self.trail) = (edge, None);
    }

    /// Whether the shape stopped moving.
    pub fn is_still(&self, now: f64) -> bool {
        let mut springs = self.anchor.iter().chain([&self.top]);
        let still = springs.all(|spring| spring.is_done(now));
        still && self.passage.is_done(now) && self.end().is_done(now)
    }

    /// Shows somebody who chooses how the panel moves what that looks like: it closes and
    /// opens, or changes the page. Returns whether it has to be closed for that now.
    fn rehearse(&mut self, state: &State, springs: Option<Springs>, now: f64) -> bool {
        let appearance = &state.settings.appearance;
        let ways = (
            appearance.motion,
            appearance.opening,
            appearance.closing,
            appearance.turning,
        );
        let before = self.ways.replace(ways).unwrap_or(ways);
        let Some(springs) = springs.filter(|_| self.presence.is_open()) else {
            self.rehearsal = None;
            return false;
        };
        if before != ways && self.view == View::Settings && !self.is_trying() {
            if (ways.0, ways.1, ways.2) != (before.0, before.1, before.2) {
                let until = now + f64::from(PAUSE * springs.pace);
                self.rehearsal = Some(Rehearsal::Closes(until));
            } else {
                self.leaving = self.view;
                let width = self.large.target().0.w;
                self.turn.go(ways.3, 1.0, width, false, springs.pace, now);
            }
        }
        let rests = self.passage.is_done(now);
        self.rehearsal = match self.rehearsal {
            Some(Rehearsal::Closes(until)) if rests && !self.passage.opens() && until <= now => {
                Some(Rehearsal::Opens)
            }
            Some(Rehearsal::Opens) if rests && self.passage.opens() => None,
            other => other,
        };
        matches!(self.rehearsal, Some(Rehearsal::Closes(_)))
    }

    /// Whether it shows how it moves, and is only closed for that.
    pub fn is_rehearsing(&self) -> bool {
        self.rehearsal.is_some()
    }

    /// Whether something of the open panel can still be seen, although it was closed.
    pub fn is_closing(&self, now: f64) -> bool {
        !self.presence.is_open() && !self.passage.is_done(now)
    }

    /// Whether nothing of the open panel can be seen any more.
    pub fn is_closed(&self, now: f64) -> bool {
        !self.passage.opens() && self.is_still(now)
    }

    /// The part of the screen that is needed. It stays the same while the shape
    /// moves, because moving a window takes longer than drawing.
    pub fn window(&self, now: f64) -> Rect {
        self.with_trial(self.zone(now))
    }

    /// As much of it as the shape needs.
    fn zone(&self, now: f64) -> Rect {
        let still = self.is_still(now) && self.rehearsal.is_none();
        let goal = self.goal();
        let all = self
            .trail
            .filter(|_| !still || self.is_trying())
            .map_or(goal, |trail| trail.union(goal));
        let closed = still && self.is_closed(now);
        let margin = if closed { 1.0 } else { MARGIN };
        let sides = margin + self.place.flare;
        let top = if self.place.hangs { 0.0 } else { margin };
        let (x, y) = ((all.x - sides).floor(), (all.y - top).floor());
        let (right, bottom) = ((all.right() + sides).ceil(), (all.bottom() + margin).ceil());
        Rect::new(x, y, right - x, bottom - y)
    }

    /// Runs everything in one pass.
    pub fn draw(&mut self, ui: &mut Ui, state: &State) {
        let now = ui.now();
        let (zone, window) = (self.zone(now), self.window(now));
        let tries = self.is_trying();
        if tries && !ui.is_painting() {
            // Only what is changed gets what happens. The rest is there to be looked at.
            self.say_news(ui, self.goal(), state);
            self.draw_trial(ui, state);
            ui.overlays(window);
            return;
        }
        self.look_for_home(ui, state);
        // What is read out is already where it is going.
        let pose = if ui.describes() {
            self.end_pose()
        } else {
            self.pose(now)
        };
        if !self.is_still(now) || self.covers.share() < 1.0 {
            ui.redraw_at(now + FRAME, zone);
        }
        let covered = ui.covered;
        match self.rehearsal {
            Some(Rehearsal::Closes(until)) => ui.redraw_at(until.max(now + FRAME), window),
            Some(Rehearsal::Opens) => ui.redraw_at(now + FRAME, window),
            None => {}
        }
        if self.rehearsal.is_some() && !ui.is_painting() && !ui.describes() {
            // Whoever goes on with something else has seen enough. A click only says so, but
            // for a screen reader, everything is where it was.
            let clicked = ui
                .event
                .take_if(|event| matches!(event, Event::Pressed { .. }));
            let wished = matches!(ui.event, Some(Event::Wished(..)));
            if clicked.is_some() || wished || covered {
                self.rehearsal = Some(Rehearsal::Opens);
            }
            ui.covered |= !wished;
        }
        ui.covered |= tries;
        let carried = self.carried(state, &pose);
        self.carries = carried.is_some();
        if let Some(shape) = pose.behind {
            // While the panel fades in, it shines through, but not any more at the end.
            let through = 1.0 - state.settings.appearance.opacity / 100.0;
            let through = if pose.solid < 1.0 { through } else { 0.0 };
            ui.faded(1.0 - pose.solid * through, |ui| {
                self.draw_shape(ui, state, shape, shape, 0.0);
                ui.clipped(shape, |ui| self.draw_closed(ui, state, shape, pose.closed));
            });
        }
        let mut panel = |ui: &mut Ui| {
            self.draw_shape(ui, state, pose.body, pose.light, pose.open);
            // While nothing is painted, everything is where it will be.
            let used = !ui.is_painting() && self.presence.is_open();
            let seen = if used { pose.sheet } else { pose.body };
            ui.clipped(seen, |ui| {
                if pose.behind.is_none() {
                    self.draw_closed(ui, state, pose.body, pose.closed);
                }
                self.say_news(ui, pose.body, state);
                self.draw_pose(ui, state, &pose);
                if let Some(place) = carried.filter(|_| ui.is_painting()) {
                    cover::carry(ui, place, state, &self.covers);
                }
            });
        };
        if pose.solid < 1.0 {
            // All of it fades at once, so that nothing shines through anything else.
            let corner = Point::new(zone.x, zone.y);
            ui.apart(zone, corner, 1.0, pose.solid, panel);
        } else {
            panel(ui);
        }
        ui.covered = covered;
        if ui.is_painting() {
            self.draw_trial(ui, state);
        }
        ui.overlays(window);
    }

    /// The shape itself, which is `open` to some extent, with light over some area.
    fn draw_shape(&self, ui: &mut Ui, state: &State, body: Rect, light: Rect, open: f32) {
        let shape = self.place.shape(body, open);
        let saved = ui.canvas.save();
        ui.canvas.set_exact(!self.is_still(ui.now()));
        backdrop::draw(ui, shape, light, open, state, &self.covers);
        ui.canvas.restore(saved);
    }

    /// What the closed shape shows, as much as there is of that.
    fn draw_closed(&mut self, ui: &mut Ui, state: &State, body: Rect, seen: f32) {
        // While it opens or closes, both can be seen, but only one can be used.
        let open = self.presence.is_open();
        if seen > 0.0 && (ui.is_painting() || !open) {
            ui.describe(Id::new(CLOSED), Kind::Button, body);
            ui.about(Id::new(CLOSED), |part| part.name = "Oriel".into());
            let look = std::mem::replace(&mut ui.look, ui.closed);
            ui.faded(seen, |ui| {
                closed::draw(ui, body, state, self);
                if !ui.describes() {
                    news::draw(ui, body, state, self);
                }
            });
            ui.look = look;
        }
    }

    /// Has a screen reader say the news, whether or not they can be seen.
    fn say_news(&mut self, ui: &mut Ui, body: Rect, state: &State) {
        let told = self.told.take_if(|_| ui.describes());
        let Some((news, until)) = told else {
            return;
        };
        let seen = self.news.replace(news);
        ui.together_as(Kind::News, body, |ui| news::draw(ui, body, state, self));
        let news = std::mem::replace(&mut self.news, seen);
        self.told = news.map(|news| (news, until));
    }

    /// What the open panel shows, as much as there is of that, and where it is now.
    fn draw_pose(&mut self, ui: &mut Ui, state: &State, pose: &Pose) {
        let open = self.presence.is_open();
        let typed = matches!(
            ui.event,
            Some(
                Event::Typed(_)
                    | Event::Composing(_)
                    | Event::Pasted(_)
                    | Event::Key { .. }
                    | Event::Wished(..)
            )
        );
        // The keyboard lets go of what is not there.
        let holds = !ui.is_painting() && ui.event.is_none() && ui.memory.focus.is_some();
        if pose.page > 0.0 && (ui.is_painting() || open) {
            let bottom = pose.corner.y + self.large.target().0.h * pose.size;
            end_page(ui, bottom, pose.body.bottom());
            let (sheet, corner) = (pose.sheet, pose.corner);
            if looks_the_same(ui, sheet, pose.size) {
                ui.moved(corner.x - sheet.x, corner.y - sheet.y, |ui| {
                    ui.faded(pose.page, |ui| self.draw_open(ui, state, sheet));
                });
            } else {
                let sheet = Rect {
                    h: sheet.h.max(self.large.target().0.h),
                    ..sheet
                };
                ui.apart(sheet, corner, pose.size, pose.page, |ui| {
                    self.draw_open(ui, state, sheet);
                });
            }
        } else if open && (typed || holds) {
            // People type as soon as they have pressed a shortcut.
            let body = self.place.body(self.open_size(state));
            self.draw_open(ui, state, body);
        }
    }

    /// Where the artwork is on its way between the closed shape and the home page.
    fn carried(&self, state: &State, pose: &Pose) -> Option<Rect> {
        let share = pose.carried?;
        if self.seen(state) != View::Page(Page::Home) || !state.settings.player.enabled {
            return None;
        }
        let from = closed::artwork(pose.body, state, &self.place)?;
        let (_, page) = self.areas(self.seen(state), state, pose.sheet);
        let to = pages::home::artwork(page);
        let to = Rect {
            x: pose.corner.x + (to.x - pose.sheet.x) * pose.size,
            y: pose.corner.y + (to.y - pose.sheet.y) * pose.size,
            w: to.w * pose.size,
            h: to.h * pose.size,
        };
        Some(from.mix(to, share))
    }

    /// The row at the top of the open panel, and the page below it. Both are as
    /// wide as the shape is now, so that everything moves along with its edges.
    /// They are as high as they will be with that page.
    fn areas(&self, view: View, state: &State, body: Rect) -> (Rect, Rect) {
        let padding = state.settings.appearance.padding;
        let open = Rect {
            h: self.size_with(view, state).h,
            ..body
        };
        let mut area = open.inset_xy(padding, 0.0);
        let row = area.cut_top(self.header_height(state));
        area.cut_bottom(padding);
        (row, area)
    }

    /// The header and the page.
    fn draw_open(&mut self, ui: &mut Ui, state: &State, body: Rect) {
        if matches!(ui.event, Some(Event::Pressed { .. })) {
            // Whoever clicks on a page has seen which one it is.
            self.launches = false;
        }
        let open = self.place.body(self.open_size(state));
        let (seen, notch) = (self.seen(state), self.place.notch);
        let row = |panel| self.areas(seen, state, panel).0;
        let rows = (row(body), row(open));
        match header::draw(ui, rows, notch, state, seen, &mut self.local) {
            Some(Picked::View(view)) => {
                // Whoever clicks on the launcher wants to type.
                self.local.starts_search = view == View::Page(Page::Launcher);
                self.turn_to(ui, state, view);
            }
            Some(Picked::Act(action)) => self.actions.push(action),
            None => {}
        }
        self.press_keys(ui, state);
        if self.launches && ui.memory.editing.is_none() {
            self.just_type(ui, state);
        }
        let seen = self.seen(state);
        let (_, area) = self.areas(seen, state, body);
        let now = ui.now();
        if !self.turn.is_done(now) {
            ui.redraw_at(now + FRAME, open);
            if let Some(sight) = self.turn.leaves(now).filter(|_| ui.is_painting()) {
                let saved = ui.canvas.save();
                if self.passage.is_done(now) {
                    let size = self.size_with(self.leaving, state);
                    end_page(ui, body.y + size.h, self.body(now).bottom());
                }
                let (_, area) = self.areas(self.leaving, state, body);
                self.page(ui, area, self.leaving, state, sight);
                ui.canvas.restore(saved);
            }
        }
        self.page(ui, area, seen, state, self.turn.comes(now));
        // Pages come first: they may scroll sideways, or take what is typed.
        self.swipe(ui, state);
        self.just_type(ui, state);
    }

    /// Starts the launcher with what someone types while no field has the cursor.
    fn just_type(&mut self, ui: &mut Ui, state: &State) {
        let launcher = View::Page(Page::Launcher);
        let can = state.settings.launcher.types && View::all(state).contains(&launcher);
        if !can || self.view == launcher {
            return;
        }
        let text = match &ui.event {
            Some(Event::Typed(text)) if text.trim().is_empty() => {
                // Perhaps the shortcut was held for long. No page should write that down.
                let previews = self.view == View::Page(Page::Clipboard)
                    && (self.local.clip_choice.is_from_keys() || self.local.preview.is_open());
                if self.launches && ui.memory.focus.is_none() && !previews {
                    ui.event = None;
                }
                return;
            }
            Some(Event::Typed(text)) => text.clone(),
            // The field of the launcher shows that.
            Some(Event::Composing(text)) if !text.is_empty() => String::new(),
            _ => return,
        };
        if !text.is_empty() {
            ui.event = None;
        }
        self.local.launcher_text = text;
        self.local.launcher_at = None;
        self.local.starts_search = true;
        let chosen = self.visits.unwrap_or(self.view);
        self.turn_to(ui, state, launcher);
        self.visits = Some(chosen);
        // The next letter may already wait for the field to be there.
        ui.memory.again = true;
    }

    /// Draws a page that may be about to come or to leave.
    fn page(&mut self, ui: &mut Ui, area: Rect, view: View, state: &State, sight: Sight) {
        let Sight {
            shift,
            size,
            opacity,
        } = sight;
        let same = looks_the_same(ui, area, size);
        let id = Id::new(("page", view));
        let mut page = |ui: &mut Ui| {
            ui.group(id, Kind::Group, view.name(), area, |ui| {
                pages::draw(ui, area, view, state, self);
            });
        };
        if same {
            ui.moved(shift, 0.0, |ui| ui.faded(opacity, page));
        } else {
            // What is on a page may glow a little beyond it.
            let all = area.inset(-state.settings.appearance.padding);
            let place = all.centered(all.w * size, all.h * size);
            ui.apart(all, Point::new(place.x, place.y), size, opacity, &mut page);
        }
    }

    /// Goes to another page that somebody chose.
    pub fn turn_to(&mut self, ui: &mut Ui, state: &State, view: View) {
        (self.launches, self.visits) = (false, None);
        if view != self.view {
            // A field that is out of sight would hold the panel open.
            (ui.memory.editing, ui.memory.recording) = (None, None);
        }
        self.turn_at(ui.now(), ui.look.pace, state, view);
        ui.redraw_everything();
    }

    /// Goes to another page from outside of a pass.
    pub fn turn_at(&mut self, now: f64, pace: f32, state: &State, view: View) {
        let before = self.seen(state);
        self.end_trial(pace, now);
        self.view = view;
        self.change_page(before, view, state, pace, now);
    }

    /// Has a page come in, and the one before make room for it.
    fn change_page(&mut self, before: View, next: View, state: &State, pace: f32, now: f64) {
        if next == before {
            return;
        }
        let side = if next.place(state) < before.place(state) {
            -1.0
        } else {
            1.0
        };
        let (back, width) = (next == self.leaving, self.large.target().0.w);
        self.leaving = before;
        let way = state.settings.appearance.turning;
        self.turn.go(way, side, width, back, pace, now);
    }

    /// Goes to the next page with two fingers.
    fn swipe(&mut self, ui: &mut Ui, state: &State) {
        let Some(Event::Scrolled {
            dx,
            dy,
            exact: true,
        }) = ui.event
        else {
            return;
        };
        if !state.settings.panel.swipe {
            return;
        }
        // One swipe turns one page, however long it goes on.
        let (so_far, last) = self.swiped;
        let so_far = if ui.now() - last > 0.2 { 0.0 } else { so_far };
        let now_at = if dx.abs() > dy.abs() {
            so_far + dx
        } else {
            so_far
        };
        self.swiped = (now_at, ui.now());
        if so_far.abs() < SWIPE && now_at.abs() >= SWIPE {
            let step = if now_at < 0.0 { 1 } else { -1 };
            if let Some(view) = self.view.neighbour(state, step, false) {
                self.turn_to(ui, state, view);
            }
        }
    }

    /// Goes to another page with the keyboard.
    fn press_keys(&mut self, ui: &mut Ui, state: &State) {
        // An open menu shows some of these keys, so they work there as well.
        let event = ui.event.as_ref().or(ui.kept.as_ref());
        let Some(&Event::Key { key, held }) = event else {
            return;
        };
        if ui.memory.recording.is_some() {
            return;
        }
        let view = match key {
            Key::Tab if held.control => {
                self.view
                    .neighbour(state, if held.shift { -1 } else { 1 }, true)
            }
            Key::Character(digit @ '1'..='9') if held.shortcut() => {
                let at = digit as usize - '1' as usize;
                View::all(state).get(at).copied()
            }
            _ => return,
        };
        ui.event = None;
        if ui.kept.take().is_some() {
            (ui.memory.menu, ui.memory.again) = (None, true);
            ui.redraw_everything();
        }
        if let Some(view) = view {
            self.local.starts_search = true;
            self.turn_to(ui, state, view);
            // The ring goes along if it is on one of the icons.
            let is_on = |view: &View| ui.memory.focus == Some(header::id(*view));
            if View::all(state).iter().any(is_on) {
                ui.memory.focus = Some(header::id(view));
            }
        }
    }
}

/// Whether nobody could tell something from the same `size` times as large. Then it is not
/// worth it that letters get less sharp.
fn looks_the_same(ui: &Ui, area: Rect, size: f32) -> bool {
    (1.0 - size).abs() * area.w * ui.canvas.scale() < 1.0
}

/// Lets something fade out at an edge, as long as it goes further than that.
fn end_page(ui: &mut Ui, bottom: f32, edge: f32) {
    if bottom > edge {
        ui.canvas.end_at(edge, (bottom - edge).min(SOFT));
    }
}
