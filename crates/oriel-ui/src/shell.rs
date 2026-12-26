//! The interface as a whole, for whatever window it is in.

use crate::{
    Action, Camera, Event, Id, Key, Keyboard, Look, Memory, News, Pass, Place, Pointer, Stage,
    State, Ui, View, closed,
    glance::Glances,
    pages::shelf::Target,
    panel::{CLOSED, Panel},
    spoken::{Spoken, Wish},
};
use oriel_core::{
    calendar::Access,
    settings::{Glance, Page},
};
use oriel_draw::{Cache, Canvas, Color, Picture, Pixmap, PxRect, Rect};

/// The interface as a whole. It is told what happens, and says which window it
/// needs, when it wants to be painted, and what should be done.
///
/// Times are in seconds, counted from any moment.
pub struct Shell {
    memory: Memory,
    cache: Cache,
    look: Look,
    /// The same for the closed shape.
    closed: Look,
    /// The accent colour while the last artwork began to change.
    accent: Color,
    panel: Panel,
    /// The window that was painted last, and the pixels it had.
    painted: Rect,
    /// What passes that do not draw draw into.
    nowhere: Pixmap,
    /// Whether the panel opened for files held over it, and closes when they leave.
    opened_for_files: bool,
    /// Whether it was open since it last gave back what that takes.
    was_open: bool,
    /// Whether the window is kept off the screen.
    hidden: bool,
    /// Whether the system asks for something that the open page needs.
    asks: bool,
    /// When to see whether the installed fonts have been found.
    fonts_due: Option<f64>,
    /// Whether anything happened since a screen reader was told what there is.
    untold: bool,
}

impl Shell {
    pub fn new(state: &State) -> Self {
        let look = look(state);
        Self {
            memory: Memory::default(),
            cache: Cache::new(),
            accent: look.accent,
            closed: closed_look(&look, state),
            look,
            panel: Panel::new(state),
            painted: Rect::default(),
            nowhere: Pixmap::new(0, 0),
            opened_for_files: false,
            was_open: false,
            hidden: false,
            asks: false,
            fonts_due: None,
            untold: true,
        }
    }

    /// Handles an event. Without one, takes in what changed in the state.
    pub fn handle(&mut self, state: &State, event: Option<Event>, now: f64) {
        self.sync(state, now);
        if event.is_none() {
            self.memory.dirty_all();
        }
        let event = self.look_on(state, event, now);
        if matches!(event, Some(Event::PressedOutside)) {
            // An answer to the system is no reason to close.
            if self.is_open() && !self.asks {
                self.close(state, now);
            }
            return;
        }
        match event {
            Some(Event::Held(held)) if held.shortcut() == self.memory.follows => return,
            // Links have to know before they are clicked.
            Some(Event::Pressed { held, .. }) if held.shortcut() != self.memory.follows => {
                self.handle(state, Some(Event::Held(held)), now);
            }
            _ => {}
        }
        let is_there = event.as_ref().is_some_and(Event::is_from_pointer);
        let event = self.files(state, event, now);
        let event = self.lead(state, event);
        let (pointer, pressed) = match &event {
            Some(Event::Moved(at)) => (Some(*at), false),
            Some(Event::Left) => (None, false),
            Some(Event::Pressed { .. }) => (self.memory.pointer, true),
            _ => (self.memory.pointer, false),
        };
        let (reach, last) = (self.panel.reach(now), self.memory.pointer);
        if last.is_some_and(|last| !reach.contains(last)) {
            self.panel.presence.slip();
        }
        let at = pointer.filter(|at| reach.contains(*at));
        let busy = self.is_busy();
        let (presence, settings) = (&mut self.panel.presence, &state.settings.panel);
        if is_there {
            presence.point(at, busy, settings, now);
        } else {
            presence.go_on(at, busy, settings, now);
        }
        // A click that opens or closes the panel does nothing else.
        let before = self.panel.presence.stage();
        let event = if pressed && self.panel.presence.press() {
            self.opened_from(before, state);
            self.memory.close_all();
            self.memory.dirty_all();
            self.panel.actions.push(Action::Tap);
            None
        } else {
            event
        };
        let escape = matches!(
            event,
            Some(Event::Key {
                key: Key::Escape,
                ..
            })
        );
        self.panel.aim(state, self.look.pace, now);
        let used = self.update(state, event, now);
        self.settle(state, now);
        if self.memory.held.is_none() {
            self.panel.let_go(now);
        }
        // Escape closes what is on top first, and the panel last.
        if escape && !used && self.is_open() {
            self.close(state, now);
        }
        // A page may have changed how high it is.
        self.panel.aim(state, self.look.pace, now);
    }

    /// While a size is tried out, takes what is not for the setting that is changed. That
    /// brings the settings back. Returns what is left to do.
    fn look_on(&mut self, state: &State, event: Option<Event>, now: f64) -> Option<Event> {
        if !self.panel.is_trying() {
            return event;
        }
        let pointer = self.memory.pointer;
        let (over, used) = match &event {
            Some(Event::PressedOutside) => (true, true),
            Some(Event::Pressed { .. }) => {
                let beside = !pointer.is_some_and(|at| self.panel.is_on_trial(at, now));
                (beside, beside)
            }
            Some(Event::Key { key, .. }) => match key {
                Key::Left | Key::Right | Key::Enter => (false, false),
                _ => (true, *key == Key::Escape),
            },
            Some(Event::Typed(text) | Event::Composing(text)) => (!text.trim().is_empty(), false),
            Some(Event::Pasted(_)) => (true, false),
            _ => (false, false),
        };
        if over {
            self.stop_trying(state, now);
        }
        event.filter(|_| !used)
    }

    /// Has the settings come back after a size was tried out.
    fn stop_trying(&mut self, state: &State, now: f64) {
        self.memory.held = None;
        let view = self.panel.view;
        self.panel.turn_at(now, self.look.pace, state, view);
        self.panel.aim(state, self.look.pace, now);
        // The panel may not be where the pointer is any more. That is no reason to close.
        let pointer = self.memory.pointer;
        let at = pointer.filter(|at| self.panel.reach(now).contains(*at));
        let presence = &mut self.panel.presence;
        presence.point(at, true, &state.settings.panel, now);
        presence.stay();
        self.memory.dirty_all();
    }

    /// Takes in a change that the open page notices by itself. Then, only what is
    /// different is painted again, which is worth it for what changes all the time.
    pub fn refresh(&mut self, state: &State, now: f64) {
        self.sync(state, now);
        self.update(state, None, now);
        self.settle(state, now);
    }

    /// Goes on for as long as what changed changes something else.
    fn settle(&mut self, state: &State, now: f64) {
        while std::mem::take(&mut self.memory.again) {
            self.update(state, None, now);
        }
    }

    /// How large the pictures of the camera have to be, in pixels.
    pub fn glass(&self) -> (usize, usize) {
        self.panel.local.glass.size
    }

    /// Whether the preview of an entry of the clipboard can be seen.
    pub fn previews(&self) -> bool {
        self.panel.local.preview.is_there()
    }

    /// Files that are dropped go on the shelf. Nothing else is done with the event.
    fn files(&mut self, state: &State, event: Option<Event>, now: f64) -> Option<Event> {
        match event {
            Some(Event::FilesDropped(paths)) => {
                let target = std::mem::take(&mut self.panel.local.target);
                // That is where the pointer is, though it has not moved since.
                self.memory.pointer = self.panel.local.dropping.take();
                self.opened_for_files = false;
                if state.settings.shelf.enabled {
                    self.panel.actions.push(match target {
                        Target::Shelf => Action::Shelve(paths),
                        Target::Send => Action::Share(paths),
                    });
                    self.go_to(state, View::Page(Page::Shelf), now);
                    self.panel.visits = None;
                }
                self.memory.dirty_all();
                None
            }
            Some(Event::FilesOver(at)) => {
                let settings = &state.settings.shelf;
                if !settings.enabled {
                    return None;
                }
                let came = self.panel.local.dropping.replace(at).is_none();
                // Buttons do not notice what is held over them.
                self.memory.pointer = None;
                if came && settings.open_on_drag {
                    self.opened_for_files = !self.is_open();
                    self.visit(state, View::Page(Page::Shelf), now);
                    if self.opened_for_files {
                        self.panel.presence.open(true);
                    }
                }
                if came {
                    self.memory.dirty_all();
                }
                None
            }
            Some(Event::FilesLeft) => {
                self.memory.pointer = None;
                self.panel.local.dropping = None;
                self.panel.local.target = Target::Shelf;
                if std::mem::take(&mut self.opened_for_files) {
                    self.panel.presence.close();
                }
                self.memory.dirty_all();
                None
            }
            other => other,
        }
    }

    /// A screen reader opens the panel by pressing the closed shape. The keyboard comes
    /// along, there and wherever it goes on the panel.
    fn lead(&mut self, state: &State, event: Option<Event>) -> Option<Event> {
        let Some(Event::Wished(id, wish)) = &event else {
            return event;
        };
        if self.is_open() {
            self.panel.listens |= *wish == Wish::Focus;
            return event;
        }
        if *id == Id::new(CLOSED) && *wish == Wish::Press {
            let before = self.panel.presence.stage();
            self.panel.presence.open(true);
            self.opened_from(before, state);
            self.memory.close_all();
            self.memory.dirty_all();
            self.panel.listens = true;
            self.panel.local.starts_search = true;
        }
        None
    }

    /// Goes to a view, whatever was going on in the last one.
    fn go_to(&mut self, state: &State, view: View, now: f64) {
        if view == self.panel.view && !self.panel.is_trying() {
            return;
        }
        self.memory.close_all();
        if self.is_open() {
            self.panel.turn_at(now, self.look.pace, state, view);
        } else {
            self.panel.view = view;
        }
    }

    /// Goes to a view that nobody chose on the panel itself. Once that has closed, it
    /// has the page from before again.
    fn visit(&mut self, state: &State, view: View, now: f64) {
        let chosen = self.panel.visits.unwrap_or(self.panel.view);
        self.go_to(state, view, now);
        self.panel.visits = (view != View::Welcome).then_some(chosen);
    }

    /// Opens the panel, with a view that is only for this time or the usual one. The
    /// pointer has to come and go before it closes by itself.
    pub fn open(&mut self, state: &State, view: Option<View>, now: f64) {
        self.sync(state, now);
        if let Some(view) = view {
            self.visit(state, view, now);
        }
        self.panel.presence.open(true);
        self.handle(state, None, now);
    }

    /// Goes to the page that translates, with a text on it.
    pub fn translate(&mut self, state: &State, text: String, now: f64) {
        let draft = &mut self.panel.local.translate;
        draft.set(text);
        // The page itself would only ask once it can be seen.
        self.panel.actions.extend(draft.asks(state));
        self.panel.local.starts_search = true;
        self.open(state, Some(View::Page(Page::Translate)), now);
    }

    /// Lets the open panel have the keyboard until it closes. The cursor goes to the
    /// field of its page.
    pub fn listen(&mut self, state: &State, now: f64) {
        self.listen_for(false, state, now);
    }

    /// The same, but typing starts the launcher on every page. After the shortcut of the
    /// panel, people type without a look at it.
    pub fn listen_to_launch(&mut self, state: &State, now: f64) {
        let launcher = View::Page(Page::Launcher);
        let can = state.settings.launcher.types && View::all(state).contains(&launcher);
        self.listen_for(can && self.panel.view != launcher, state, now);
    }

    fn listen_for(&mut self, launches: bool, state: &State, now: f64) {
        if self.is_open() {
            self.panel.listens = true;
            self.panel.launches = launches;
            self.panel.local.starts_search = !launches;
            self.handle(state, None, now);
        }
    }

    /// Closes the panel.
    pub fn close(&mut self, state: &State, now: f64) {
        self.memory.close_all();
        let view = self.panel.view;
        self.panel.turn_at(now, self.look.pace, state, view);
        self.panel.listens = false;
        self.panel.presence.close();
        self.handle(state, None, now);
    }

    /// Shows a notice for some seconds, unless the panel is open.
    pub fn tell(&mut self, state: &State, news: News, seconds: f64, now: f64) {
        self.sync(state, now);
        self.panel.told = Some((news.clone(), now + seconds));
        self.untold = true;
        if self.panel.presence.peek(seconds, now) {
            self.panel.news = Some(news);
            self.handle(state, None, now);
        }
    }

    /// Whether there is a notice that has to be seen, also where the panel stays away.
    pub fn insists(&self, now: f64) -> bool {
        self.panel.news == Some(News::LowBattery) && !self.rests(now)
    }

    pub fn is_open(&self) -> bool {
        self.panel.presence.is_open()
    }

    /// Says how far the time is ahead of the one that really has passed.
    pub fn look_ahead(&mut self, seconds: f64) {
        self.panel.presence.ahead = seconds;
    }

    /// Whether the panel was closed, but is still on its way.
    pub fn is_closing(&self, now: f64) -> bool {
        self.panel.is_closing(now)
    }

    /// Whether there is nothing but the closed shape, which does not move.
    pub fn rests(&self, now: f64) -> bool {
        self.panel.presence.stage() == Stage::Closed && self.panel.is_still(now)
    }

    /// Has the closed shape come out of the edge, as on a screen that it was not on.
    pub fn arrive(&mut self, state: &State, now: f64) {
        self.panel.arrive();
        self.handle(state, None, now);
    }

    /// What the panel shows, or would show when it opens.
    pub fn view(&self) -> View {
        self.panel.view
    }

    /// The small things on the closed shape that there is room for.
    pub fn glances(&self, state: &State) -> impl Iterator<Item = Glance> {
        closed::glances(state, &self.panel.place, &self.panel.glances)
    }

    /// The page that can be seen, if one can. While a size is tried out, that is not the
    /// one that people opened.
    pub fn shows(&self, state: &State) -> Option<View> {
        (self.panel.stage() == Stage::Open).then(|| self.panel.seen(state))
    }

    /// Keeps the window off the screen, or lets it back.
    pub fn hide(&mut self, hidden: bool) {
        if hidden != self.hidden {
            self.hidden = hidden;
            self.untold = true;
            self.memory.dirty_all();
        }
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// Whether something goes on that should not be interrupted.
    fn is_busy(&self) -> bool {
        if self.panel.view == View::Welcome {
            // It is there only once, so it waits for an answer.
            return true;
        }
        if self.panel.is_rehearsing() || self.panel.is_trying() {
            return true;
        }
        let memory = &self.memory;
        let editing = memory.editing.as_ref();
        let typing = editing.is_some_and(|editing| !editing.quiet) || memory.recording.is_some();
        let files = self.panel.local.dropping.is_some();
        memory.held.is_some() || memory.menu.is_some() || typing || files || self.asks
    }

    /// What the panel, or something on it, needs the keyboard for.
    pub fn keyboard(&self) -> Keyboard {
        if self.memory.recording.is_some() {
            Keyboard::Recording
        } else if self.memory.editing.is_some() || self.memory.menu.is_some() || self.panel.listens
        {
            Keyboard::Typing
        } else {
            Keyboard::Nothing
        }
    }

    /// The shape the pointer should have.
    pub fn pointer(&self) -> Pointer {
        self.memory.shape
    }

    /// Takes in what small pictures look like, or that they cannot be read.
    pub fn take_thumbs(&mut self, pictures: Vec<(String, Option<Picture>)>) {
        for (path, picture) in pictures {
            self.panel.thumbs.take_in(&path, picture);
        }
    }

    /// What should be done, since this was called last.
    pub fn take_actions(&mut self) -> Vec<Action> {
        let mut actions = std::mem::take(&mut self.panel.actions);
        actions.extend(self.memory.copied.take().map(Action::Copy));
        let wanted = self.panel.thumbs.take_wanted();
        actions.extend((!wanted.is_empty()).then_some(Action::Thumbs(wanted)));
        if std::mem::take(&mut self.memory.wants_paste) {
            actions.push(Action::Paste);
        }
        actions
    }

    /// When to paint next. This may be a time that has passed, or never.
    pub fn next_wake(&self) -> Option<f64> {
        if !self.memory.dirty.is_empty() {
            return Some(0.0);
        }
        let wakes = self.memory.wakes.iter().map(|(time, _)| *time);
        wakes
            .chain(self.panel.presence.due())
            .chain(self.panel.tries_until())
            .chain(self.fonts_due)
            .min_by(f64::total_cmp)
    }

    /// Whether it is still looking for the installed fonts. Until it has them, some
    /// letters are missing.
    pub fn is_loading(&self) -> bool {
        self.cache.fonts.is_loading()
    }

    /// The window that is needed now, in logical units of the screen. It is
    /// empty while the window is hidden.
    pub fn window(&mut self, state: &State, now: f64) -> Rect {
        self.sync(state, now);
        if self.hidden {
            return Rect::default();
        }
        self.panel.window(now)
    }

    /// Height of what is above the open page. It is more where the icons are below a notch.
    pub fn header_height(&self, state: &State) -> f32 {
        self.panel.header_height(state)
    }

    /// The part of the window that belongs to the panel, without its shadow.
    pub fn body(&self, now: f64) -> Rect {
        self.panel.body(now)
    }

    /// Where a setting floats beside it while somebody changes a size. Empty if none does.
    pub fn beside(&self, now: f64) -> Rect {
        self.panel.beside(now).unwrap_or_default()
    }

    /// Paints what changed. `target` gets the size of the window in pixels.
    /// Returns the areas that are different now.
    pub fn paint(&mut self, state: &State, target: &mut Pixmap, now: f64) -> Vec<PxRect> {
        let window = self.window(state, now);
        let scale = state.screen.scale;
        let size = |length: f32| (length * scale).round() as usize;
        let (width, height) = (size(window.w), size(window.h));
        if (target.width(), target.height()) != (width, height) || window != self.painted {
            target.reset(width, height);
            self.memory.dirty_all();
            self.painted = window;
        }
        let areas = self.damage(target.bounds(), window, scale, now);
        self.untold |= !areas.is_empty();
        for &area in &areas {
            let mut canvas = Canvas::new(target, &mut self.cache, scale, area);
            canvas.set_corner_smoothing(self.look.smoothing);
            canvas.shift(-window.x, -window.y);
            let (look, memory) = (&self.look, &mut self.memory);
            let mut ui = Ui::new(canvas, look, memory, window, Pass::Paint, now);
            ui.closed = &self.closed;
            self.panel.draw(&mut ui, state);
            ui.finish();
        }
        let loading = self.is_loading();
        self.cache.end_frame();
        self.fonts_due = self.is_loading().then_some(now + 0.05);
        if loading && !self.is_loading() {
            self.memory.dirty_all();
        }
        areas
    }

    /// The areas to paint, in pixels of the window. What is on them does not have to
    /// be painted again until it asks for that.
    fn damage(&mut self, bounds: PxRect, window: Rect, scale: f32, now: f64) -> Vec<PxRect> {
        let pixels = |area: Rect| {
            let area = area.shifted(-window.x, -window.y);
            let edge = |at: f32| (at * scale).clamp(-1e6, 1e6);
            PxRect::new(
                edge(area.x).floor() as i32,
                edge(area.y).floor() as i32,
                edge(area.right()).ceil() as i32,
                edge(area.bottom()).ceil() as i32,
            )
            .intersect(bounds)
        };
        let Memory { wakes, dirty, .. } = &mut self.memory;
        // Frames may come a little early.
        let due = wakes.iter().filter(|(time, _)| *time <= now + 0.004);
        let areas = due.map(|(_, area)| *area).chain(dirty.drain(..));
        let mut merged: Vec<PxRect> = Vec::new();
        for mut area in areas.map(pixels) {
            if area.is_empty() {
                continue;
            }
            // Painting twice costs more than painting a little too much.
            while let Some(at) = merged.iter().position(|other| {
                let both = other.union(area);
                size(both) <= (size(*other) + size(area)) * 5 / 4 || merged.len() > 3
            }) {
                area = area.union(merged.swap_remove(at));
            }
            merged.push(area);
        }
        // Something else may be painted before the time of the others comes. They still
        // have to be in time, unless nobody can see them.
        wakes.retain(|(_, area)| {
            let area = pixels(*area);
            !area.is_empty() && !merged.iter().any(|painted| painted.intersect(area) == area)
        });
        merged
    }

    /// Brings everything up to date that follows from the state and the time.
    fn sync(&mut self, state: &State, now: f64) {
        let place = Place::new(&state.screen, &state.settings);
        let mut look = look(state);
        if self.panel.follow(state, look.pace, now) {
            self.accent = self.look.accent;
        }
        // The colour that comes from the artwork changes along with it. On the closed
        // shape, nothing has the old one when the music begins.
        let covers = &self.panel.covers;
        let share = covers.share();
        if share < 1.0 && (self.panel.presence.is_open() || !covers.comes()) {
            look.accent = self.accent.mix(look.accent, share);
            look.on_accent = look.accent.readable();
        }
        let font = &state.settings.appearance.font;
        self.cache.fonts.set_family(Some(font));
        if place != self.panel.place || look != self.look {
            self.panel.move_to(place);
            self.closed = closed_look(&look, state);
            self.look = look;
            self.memory.dirty_all();
        }
        self.tick(state, now);
        if self.panel.put_back(now) {
            self.memory.dirty_all();
        }
        self.panel.listens &= self.is_open();
        self.panel.launches &= self.is_open();
        if self.is_open() {
            self.was_open = true;
        } else if self.panel.is_closed(now) {
            self.panel.rest(state);
            if std::mem::take(&mut self.was_open) {
                self.panel.give_back(state);
            }
        }
        let last = &self.panel.glances;
        let glances = Glances::new(state, &self.closed, &mut self.cache.fonts, last);
        if glances != self.panel.glances {
            self.panel.glances = glances;
            self.memory.dirty_all();
        }
        self.panel.aim(state, self.look.pace, now);
        if self.panel.presence.stage() != Stage::Peek && self.panel.is_still(now) {
            self.panel.news = None;
        }
    }

    /// Opens or closes the panel, if it is time to.
    pub fn tick(&mut self, state: &State, now: f64) {
        // Whoever answers the system comes back from there.
        let asks = state.camera == Camera::Asking || state.access == Access::Asked;
        let asks = asks && self.is_open();
        if std::mem::replace(&mut self.asks, asks) && !asks && self.is_open() {
            self.panel.presence.stay();
        }
        let over = self.panel.tries_until().is_some_and(|until| until <= now);
        if over && self.panel.look_further(now) {
            self.memory.dirty_all();
        } else if over || self.chooses() {
            self.stop_trying(state, now);
        }
        let before = self.panel.presence.stage();
        let busy = self.is_busy();
        if self.panel.presence.tick(busy, now) {
            self.opened_from(before, state);
            if !self.is_open() {
                self.memory.close_all();
            }
            self.memory.dirty_all();
            self.panel.aim(state, self.look.pace, now);
        }
    }

    /// Whether a menu opened while a size is tried out. There is more room for it with
    /// the settings around it.
    fn chooses(&self) -> bool {
        self.panel.is_trying() && self.memory.menu.is_some()
    }

    /// If the panel opened on a notice, shows the page it was about.
    fn opened_from(&mut self, before: Stage, state: &State) {
        if before != Stage::Peek || !self.is_open() {
            return;
        }
        let page = self.panel.news.as_ref().and_then(News::page);
        let view = page.map(View::Page);
        if let Some(view) = view.filter(|view| View::all(state).contains(view)) {
            self.panel.visits.get_or_insert(self.panel.view);
            self.panel.view = view;
        }
    }

    /// Whether there may be something new for a screen reader.
    pub fn has_untold(&self) -> bool {
        self.untold
    }

    /// Has the next answer of [`spoken`](Self::spoken) be everything again.
    pub fn forget_reading(&mut self) {
        self.untold = true;
    }

    /// Everything that a screen reader can read or use now, unless nothing happened
    /// since the last time.
    pub fn spoken(&mut self, state: &State, now: f64) -> Option<Spoken> {
        self.sync(state, now);
        let told = &mut self.panel.told;
        self.untold |= told.take_if(|(_, until)| now >= *until).is_some();
        if !std::mem::take(&mut self.untold) {
            return None;
        }
        if self.hidden {
            return Some(Spoken::default());
        }
        self.run(state, Pass::Describe, now);
        self.memory.spoken.take()
    }

    /// Returns whether something used the event.
    fn update(&mut self, state: &State, event: Option<Event>, now: f64) -> bool {
        self.untold = true;
        self.run(state, Pass::Update(event), now)
    }

    /// Goes over everything without drawing it. Returns whether something used the event.
    fn run(&mut self, state: &State, pass: Pass, now: f64) -> bool {
        let window = self.panel.window(now);
        let scale = state.screen.scale;
        let nothing = PxRect::default();
        let mut canvas = Canvas::new(&mut self.nowhere, &mut self.cache, scale, nothing);
        canvas.set_corner_smoothing(self.look.smoothing);
        let (look, memory) = (&self.look, &mut self.memory);
        let mut ui = Ui::new(canvas, look, memory, window, pass, now);
        ui.closed = &self.closed;
        self.panel.draw(&mut ui, state);
        let used = ui.event.is_none();
        ui.finish();
        used
    }
}

fn look(state: &State) -> Look {
    let accent = state.cover.as_ref().and_then(|cover| cover.accent());
    Look::new(&state.settings.appearance, accent, state.wishes)
}

/// What the closed shape looks like. A real notch is black, and so is the shape around it.
fn closed_look(look: &Look, state: &State) -> Look {
    match state.screen.notch {
        Some(_) => look.on_black(&state.settings.appearance, state.wishes),
        None => look.clone(),
    }
}

fn size(area: PxRect) -> usize {
    area.width() * area.height()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Button, Cover, Modifiers, Screen, spoken::Kind};
    use oriel_core::{
        clipboard::ClipContent,
        launcher::App,
        media::MediaState,
        settings::{Closing, FirstPage, Motion, Opening, Settings, Shape, Turning},
    };
    use oriel_draw::{Point, Size};
    use std::sync::Arc;

    mod sizes;

    /// A shell on a screen of 1000 by 600 with one pixel for each unit.
    struct Desk {
        state: State,
        shell: Shell,
        target: Pixmap,
        now: f64,
    }

    impl Desk {
        fn new(settings: Settings) -> Self {
            let size = Size {
                w: 1000.0,
                h: 600.0,
            };
            let state = State::new(
                settings,
                Screen {
                    size,
                    scale: 1.0,
                    notch: None,
                },
            );
            let shell = Shell::new(&state);
            Self {
                state,
                shell,
                target: Pixmap::new(0, 0),
                now: 50.0,
            }
        }

        fn send(&mut self, event: Event) {
            self.shell.handle(&self.state, Some(event), self.now);
        }

        fn point(&mut self, x: f32, y: f32) {
            self.send(Event::Moved(Point::new(x, y)));
        }

        fn show(&mut self, page: Page) {
            let view = Some(View::Page(page));
            self.shell.open(&self.state, view, self.now);
        }

        /// Goes to a page with the keyboard, by its place in the row.
        fn choose(&mut self, digit: char) {
            let held = Modifiers {
                command: true,
                control: true,
                ..Modifiers::default()
            };
            let key = Key::Character(digit);
            self.send(Event::Key { key, held });
        }

        fn click(&mut self, x: f32, y: f32) {
            self.point(x, y);
            let (button, held) = (Button::Primary, Modifiers::default());
            self.send(Event::Pressed {
                button,
                clicks: 1,
                held,
            });
            self.send(Event::Released(button));
        }

        fn paint(&mut self) -> Vec<PxRect> {
            self.shell.paint(&self.state, &mut self.target, self.now)
        }

        /// Lets time pass and paints whenever that is wanted. Returns how often.
        fn wait(&mut self, seconds: f64) -> usize {
            let (end, mut frames) = (self.now + seconds, 0);
            while let Some(wake) = self.shell.next_wake().filter(|wake| *wake <= end) {
                self.now = self.now.max(wake);
                self.paint();
                frames += 1;
                assert!(frames < 1000, "it never comes to rest");
            }
            self.now = end;
            frames
        }

        /// Lets time pass and paints 30 times in a second, which is enough to get there.
        fn run(&mut self, seconds: f64) {
            for _ in 0..(seconds * 30.0) as usize {
                self.now += 1.0 / 30.0;
                self.paint();
            }
        }

        /// The pixel at a place of the screen, if there is a window.
        fn pixel(&mut self, x: f32, y: f32) -> u32 {
            let window = self.shell.window(&self.state, self.now);
            if !window.contains(Point::new(x, y)) {
                return 0;
            }
            self.target.row((y - window.y) as usize)[(x - window.x) as usize]
        }

        /// How solid that is.
        fn alpha(&mut self, x: f32, y: f32) -> u32 {
            self.pixel(x, y) >> 24
        }

        /// How red it is.
        fn red(&mut self, x: f32, y: f32) -> u32 {
            self.pixel(x, y) >> 16 & 0xFF
        }

        /// Goes on to a track with artwork in one colour, or to silence.
        fn play(&mut self, color: Option<u32>) {
            let cover = |color| {
                let picture = Picture::new(Pixmap::from_pixels(8, 8, vec![color; 64]));
                Arc::new(Cover {
                    ambient: picture.ambient(),
                    accents: picture.accents(2),
                    picture,
                })
            };
            self.state.media = MediaState {
                available: color.is_some(),
                title: color.map_or(String::new(), |color| format!("{color:x}")),
                ..MediaState::default()
            };
            self.state.cover = color.map(cover);
            self.shell.handle(&self.state, None, self.now);
        }
    }

    /// Two desks on which the same happens. On the second one, everything is painted
    /// for every frame.
    struct Pair([Desk; 2]);

    impl Pair {
        fn new(prepare: fn(&mut Desk)) -> Self {
            Self([0; 2].map(|_| {
                let mut desk = Desk::new(Settings::default());
                prepare(&mut desk);
                desk
            }))
        }

        /// Lets a tenth of a second pass while the pointer moves from side to side at
        /// `y`. Returns how many pixels were not up to date at most.
        fn pass(&mut self, y: f32) -> usize {
            let mut most = 0;
            for step in 0..6_u8 {
                for desk in &mut self.0 {
                    let after = 1.0 / 60.0;
                    desk.now += after;
                    let unix = 1_790_000_000_000 + (desk.now * 1000.0) as u64;
                    desk.state.set_time(unix, 0);
                    desk.point(500.0 + f32::from(step), y);
                }
                let [usual, whole] = &mut self.0;
                if usual.shell.next_wake().is_some_and(|at| at <= usual.now) {
                    usual.paint();
                }
                whole.target = Pixmap::new(0, 0);
                whole.paint();
                assert_eq!(usual.target.bounds(), whole.target.bounds());
                let far = |(one, other): (&u32, &u32)| {
                    let parts = |color: &u32| color.to_le_bytes();
                    let pairs = parts(one).into_iter().zip(parts(other));
                    pairs.map(|(a, b)| a.abs_diff(b)).max() > Some(100)
                };
                let pixels = usual.target.pixels().iter().zip(whole.target.pixels());
                most = most.max(pixels.filter(|pair| far(*pair)).count());
            }
            most
        }
    }

    #[test]
    fn links_know_which_keys_are_held_before_a_click() {
        let mut desk = Desk::new(Settings::default());
        let keys = Modifiers {
            command: true,
            control: true,
            ..Modifiers::default()
        };
        for held in [keys, Modifiers::default()] {
            desk.send(Event::Pressed {
                button: Button::Secondary,
                clicks: 1,
                held,
            });
            assert_eq!(desk.shell.memory.follows, held.shortcut());
        }
    }

    #[test]
    fn events_do_not_tear_the_panel_while_it_moves() {
        let mut pair = Pair::new(|desk| {
            desk.play(Some(0xFFFF_0000));
            desk.show(Page::Home);
        });
        for step in 0..6 {
            let stale = pair.pass(12.0);
            assert!(stale < 20, "{stale} pixels, step {step}");
        }
    }

    #[test]
    fn a_timer_goes_on_while_other_things_move() {
        let mut pair = Pair::new(|desk| {
            desk.play(Some(0xFFFF_0000));
            desk.state.media.playing = true;
            desk.state.set_time(1_790_000_050_000, 0);
            let (name, length) = (String::new(), 5_000);
            let add = oriel_core::timers::Command::Add { name, length };
            let plan = oriel_core::timers::Plan::new(&desk.state.settings.timers);
            let unix = desk.state.unix;
            desk.state.timers.obey(add, unix, &plan);
        });
        pair.pass(300.0);
        for step in 0..25 {
            let stale = pair.pass(300.0);
            assert!(
                stale < 5,
                "{stale} pixels beside the screen's edge, step {step}"
            );
        }
        for desk in &mut pair.0 {
            desk.show(Page::Timers);
        }
        for step in 0..15 {
            let stale = pair.pass(120.0);
            assert!(stale < 20, "{stale} pixels on the page, step {step}");
        }
    }

    #[test]
    fn a_row_that_glides_away_leaves_nothing_behind() {
        let mut pair = Pair::new(|desk| {
            for text in ["third text", "second text", "first text"] {
                desk.state.clips.push(ClipContent::plain(text), None, 0);
            }
            desk.show(Page::Clipboard);
        });
        let rest = |pair: &mut Pair| (0..12).map(|_| pair.pass(500.0)).last();
        assert_eq!(rest(&mut pair), Some(0));
        for desk in &mut pair.0 {
            let first = desk.state.clips.entries(true)[0].id;
            desk.state.clips.remove(first).unwrap();
            desk.shell.handle(&desk.state, None, desk.now);
        }
        assert_eq!(rest(&mut pair), Some(0));
    }

    #[test]
    fn everything_changes_along_with_the_artwork() {
        let mut desk = Desk::new(Settings::default());
        desk.play(Some(0xFFFF_0000));
        desk.show(Page::Home);
        desk.wait(2.0);
        let body = desk.shell.body(desk.now);
        let corner = (body.x + 30.0, body.bottom() - 6.0);
        let artwork = (body.x + 60.0, 44.0);
        let reds = |desk: &mut Desk| [corner, artwork].map(|(x, y)| desk.red(x, y));
        let [light, cover] = reds(&mut desk);
        assert!(light > 70 && cover == 255, "{light}, {cover}");
        desk.play(Some(0xFF00_00FF));
        desk.wait(0.17);
        let [light, cover] = reds(&mut desk);
        assert!((25..70).contains(&light), "{light}");
        assert!((60..190).contains(&cover), "{cover}");
        desk.wait(1.0);
        let [light, cover] = reds(&mut desk);
        assert!(light < 20 && cover == 0, "{light}, {cover}");
        assert_eq!(desk.shell.next_wake(), None);
    }

    #[test]
    fn what_was_played_last_goes_gently() {
        let mut desk = Desk::new(Settings::default());
        for opens in [true, false] {
            desk.play(Some(0xFFFF_0000));
            if opens {
                desk.show(Page::Home);
            } else {
                desk.shell.close(&desk.state, desk.now);
            }
            desk.wait(2.0);
            let red = |desk: &mut Desk| {
                let body = desk.shell.body(desk.now);
                if opens {
                    desk.red(body.x + 60.0, 44.0)
                } else {
                    desk.red(body.x + 11.0, body.center().y)
                }
            };
            assert_eq!(red(&mut desk), 255);
            desk.play(None);
            desk.wait(0.03);
            let faded = red(&mut desk);
            assert!((50..230).contains(&faded), "{faded}, open: {opens}");
            desk.wait(1.0);
            assert!(red(&mut desk) < 20, "open: {opens}");
        }
    }

    #[test]
    fn a_menu_does_not_stay_when_another_page_comes() {
        let mut desk = Desk::new(Settings::default());
        let files: fn(&mut Desk) = |desk| desk.send(Event::FilesOver(Point::new(500.0, 80.0)));
        let command: fn(&mut Desk) = |desk| desk.show(Page::Stats);
        for (comes, page) in [(command, Page::Stats), (files, Page::Shelf)] {
            desk.show(Page::Translate);
            desk.wait(1.0);
            let body = desk.shell.body(desk.now);
            // The language that it is translated from.
            desk.click(body.x + 40.0, 58.0);
            assert!(desk.shell.memory.menu.is_some());
            desk.show(Page::Translate);
            assert!(desk.shell.memory.menu.is_some(), "nothing else came");
            comes(&mut desk);
            assert!(desk.shell.memory.menu.is_none());
            assert_eq!(desk.shell.view(), View::Page(page));
        }
    }

    #[test]
    fn a_shorter_page_does_not_close_the_panel_under_a_resting_pointer() {
        let mut desk = Desk::new(Settings::default());
        // Some systems say that the pointer has left, and others say nothing.
        for left in [true, false] {
            desk.shell.open(&desk.state, Some(View::Settings), desk.now);
            desk.wait(2.0);
            let low = desk.shell.body(desk.now).bottom() - 20.0;
            desk.point(500.0, low);
            desk.choose('1');
            desk.wait(2.0);
            assert!(desk.shell.body(desk.now).bottom() < low);
            if left {
                desk.send(Event::Left);
            }
            for _ in 0..3 {
                desk.shell.handle(&desk.state, None, desk.now);
                desk.wait(1.0);
                assert!(desk.shell.is_open(), "nobody moved");
            }
            desk.point(500.0, 50.0);
            desk.point(500.0, low);
            desk.wait(2.0);
            assert!(!desk.shell.is_open(), "now somebody did");
        }
    }

    #[test]
    fn a_pointer_that_left_long_ago_does_not_close_what_opens_now() {
        let mut desk = Desk::new(Settings::default());
        desk.point(500.0, 10.0);
        desk.wait(2.0);
        assert!(desk.shell.is_open());
        // It goes below the page, where a higher one has room.
        let low = desk.shell.body(desk.now).bottom() + 30.0;
        desk.point(500.0, low);
        desk.wait(2.0);
        assert!(!desk.shell.is_open());
        // From there it goes on, but the system only says so later.
        desk.shell.open(&desk.state, Some(View::Settings), desk.now);
        desk.wait(2.0);
        assert!(desk.shell.body(desk.now).bottom() > low);
        desk.send(Event::Left);
        desk.wait(2.0);
        assert!(desk.shell.is_open(), "it was never on this page");
        desk.point(500.0, low);
        desk.send(Event::Left);
        desk.wait(2.0);
        assert!(!desk.shell.is_open(), "now it was");
    }

    #[test]
    fn icons_and_page_go_below_a_notch_in_one_piece() {
        let mut desk = Desk::new(Settings::default());
        desk.state.screen.notch = Some(Rect::new(407.5, 0.0, 185.0, 32.0));
        desk.show(Page::Home);
        desk.wait(2.0);
        for (width, way) in [(340.0, -32.0), (540.0, 32.0)] {
            desk.state.settings.panel.width = width;
            desk.shell.handle(&desk.state, None, desk.now);
            desk.paint();
            let start = desk.shell.panel.lag(desk.now);
            assert!((start - way).abs() < 0.1, "nothing jumps: {start}");
            let bottom = |desk: &Desk| desk.shell.body(desk.now).bottom();
            let mut seen = Vec::new();
            for _ in 0..60 {
                seen.push(bottom(&desk) - desk.shell.panel.lag(desk.now));
                desk.now += 1.0 / 60.0;
                desk.paint();
            }
            assert_eq!(desk.shell.panel.lag(desk.now), 0.0);
            let end = bottom(&desk);
            let along = seen.iter().all(|at| (at - end).abs() < 0.2);
            assert!(along, "the page ends at the lower edge: {seen:?}");
        }
    }

    #[test]
    fn keys_lead_to_pages_from_an_open_menu() {
        let mut desk = Desk::new(Settings::default());
        desk.show(Page::Translate);
        desk.wait(1.0);
        let body = desk.shell.body(desk.now);
        desk.click(body.x + 40.0, 58.0);
        assert!(desk.shell.memory.menu.is_some());
        desk.choose('2');
        assert!(desk.shell.memory.menu.is_none());
        assert_eq!(desk.shell.view(), View::all(&desk.state)[1]);
    }

    #[test]
    fn pointing_at_the_shape_opens_the_panel() {
        let mut desk = Desk::new(Settings::default());
        desk.paint();
        assert_eq!(
            (desk.alpha(500.0, 10.0), desk.alpha(500.0, 100.0)),
            (255, 0)
        );
        desk.point(500.0, 10.0);
        desk.wait(2.0);
        assert!(desk.shell.is_open());
        assert_eq!(desk.alpha(500.0, 100.0), 255);
        desk.point(20.0, 500.0);
        desk.wait(2.0);
        assert!(!desk.shell.is_open());
        assert_eq!(desk.alpha(500.0, 100.0), 0);
        assert_eq!(
            desk.shell.next_wake(),
            None,
            "nothing happens while it is closed"
        );
    }

    #[test]
    fn the_welcome_waits_until_someone_has_seen_it() {
        let mut desk = Desk::new(Settings::default());
        desk.shell.open(&desk.state, Some(View::Welcome), desk.now);
        desk.point(500.0, 100.0);
        desk.point(20.0, 500.0);
        desk.wait(5.0);
        assert!(desk.shell.is_open(), "the pointer only passed by");
        desk.click(20.0, 500.0);
        desk.wait(2.0);
        assert!(!desk.shell.is_open());
        desk.point(500.0, 10.0);
        desk.wait(2.0);
        assert_eq!(desk.shell.view(), View::Welcome, "nobody has answered yet");
        // The button for the first page is in the corner.
        desk.click(735.0, 304.0);
        assert_eq!(desk.shell.view(), View::Page(Page::Home));
        desk.point(20.0, 500.0);
        desk.wait(2.0);
        assert!(!desk.shell.is_open());
    }

    #[test]
    fn letters_that_inter_lacks_come_by_themselves() {
        let mut desk = Desk::new(Settings::default());
        desk.state.media = MediaState {
            available: true,
            title: "夜に駆ける".into(),
            ..MediaState::default()
        };
        let home = View::Page(Page::Home);
        desk.shell.open(&desk.state, Some(home), desk.now);
        let version = |desk: &Desk| desk.shell.cache.fonts.version();
        let before = version(&desk);
        // It takes a few frames until the title comes into sight. The fonts may be
        // there right after that, or some time later.
        while version(&desk) == before {
            let due = desk.shell.next_wake().expect("it looks again");
            assert!(!desk.shell.is_loading() || due <= desk.now + 0.06);
            desk.now = desk.now.max(due);
            std::thread::yield_now();
            desk.paint();
        }
        assert_eq!(desk.shell.next_wake(), Some(0.0), "now it can draw them");
        let painted = desk.paint();
        assert_eq!(painted, [desk.target.bounds()]);
    }

    #[test]
    fn a_text_can_be_brought_to_the_translation() {
        let mut desk = Desk::new(Settings::default());
        desk.shell.translate(&desk.state, "Hallo".into(), desk.now);
        assert!(desk.shell.is_open());
        let actions = desk.shell.take_actions();
        let [Action::Translate(Some(question))] = actions.as_slice() else {
            panic!("{actions:?}");
        };
        assert_eq!(question.text, "Hallo");
        // The pages turn when it is open already.
        let home = View::Page(Page::Home);
        desk.shell.open(&desk.state, Some(home), desk.now);
        desk.wait(2.0);
        desk.shell.translate(&desk.state, "Hallo".into(), desk.now);
        assert_eq!(desk.shell.view(), View::Page(Page::Translate));
        assert!(desk.wait(0.2) > 5, "that takes some frames");
    }

    #[test]
    fn a_text_to_translate_does_not_let_the_panel_close() {
        let mut desk = Desk::new(Settings::default());
        // Without a field, no cursor holds it open.
        desk.state.translation.nobody = true;
        desk.show(Page::Shelf);
        desk.wait(2.0);
        desk.shell.translate(&desk.state, "Hallo".into(), desk.now);
        desk.shell.listen(&desk.state, desk.now);
        desk.wait(2.0);
        assert!(desk.shell.is_open(), "the pointer was not there yet");
        desk.point(500.0, 10.0);
        desk.point(20.0, 500.0);
        desk.wait(2.0);
        assert!(!desk.shell.is_open());
    }

    #[test]
    fn a_panel_opened_with_the_keyboard_has_it_until_it_closes() {
        let mut desk = Desk::new(Settings::default());
        desk.shell.listen(&desk.state, desk.now);
        assert_eq!(desk.shell.keyboard(), Keyboard::Nothing, "it is closed");
        desk.point(500.0, 10.0);
        desk.wait(2.0);
        let keyboard = desk.shell.keyboard();
        assert_eq!(keyboard, Keyboard::Nothing, "the pointer opened it");
        desk.shell.listen(&desk.state, desk.now);
        assert_eq!(desk.shell.keyboard(), Keyboard::Typing);
        desk.point(20.0, 500.0);
        desk.wait(2.0);
        assert_eq!(desk.shell.keyboard(), Keyboard::Nothing);
        desk.point(500.0, 10.0);
        desk.wait(2.0);
        assert!(desk.shell.is_open());
        assert_eq!(desk.shell.keyboard(), Keyboard::Nothing);
    }

    #[test]
    fn a_field_holds_the_panel_open_once_something_was_typed() {
        let mut desk = Desk::new(Settings::default());
        for typed in [false, true] {
            let clipboard = View::Page(Page::Clipboard);
            desk.shell.open(&desk.state, Some(clipboard), desk.now);
            desk.shell.listen(&desk.state, desk.now);
            if typed {
                desk.send(Event::Typed("text".into()));
            }
            desk.point(500.0, 10.0);
            desk.point(20.0, 500.0);
            desk.wait(2.0);
            assert_eq!(desk.shell.is_open(), typed);
            let keyboard = [Keyboard::Nothing, Keyboard::Typing][usize::from(typed)];
            assert_eq!(desk.shell.keyboard(), keyboard);
        }
    }

    #[test]
    fn a_field_on_another_page_does_not_hold_the_panel_open() {
        for page in [
            Page::Clipboard,
            Page::Launcher,
            Page::Notes,
            Page::Translate,
        ] {
            let mut desk = Desk::new(Settings::default());
            desk.shell
                .open(&desk.state, Some(View::Page(page)), desk.now);
            desk.shell.listen(&desk.state, desk.now);
            desk.send(Event::Typed("text".into()));
            desk.choose('1');
            assert_eq!(desk.shell.view(), View::Page(Page::Home));
            desk.point(500.0, 10.0);
            desk.point(20.0, 500.0);
            desk.wait(2.0);
            assert!(!desk.shell.is_open(), "{page:?}");
            assert_eq!(desk.shell.keyboard(), Keyboard::Nothing);
        }
    }

    #[test]
    fn typing_starts_the_launcher() {
        let mut desk = Desk::new(Settings::default());
        let home = View::Page(Page::Home);
        let launcher = View::Page(Page::Launcher);
        desk.shell.open(&desk.state, Some(home), desk.now);
        desk.shell.listen(&desk.state, desk.now);
        desk.send(Event::Typed(" ".into()));
        assert_eq!(desk.shell.view(), home);
        desk.send(Event::Typed("s".into()));
        assert_eq!(desk.shell.view(), launcher);
        desk.point(500.0, 10.0);
        desk.point(20.0, 500.0);
        desk.wait(2.0);
        assert!(desk.shell.is_open(), "one letter is enough to stay");
        desk.send(Event::Typed("af".into()));
        assert_eq!(desk.shell.panel.local.launcher_text, "saf");
        // On the clipboard page, the search there takes it.
        let clipboard = View::Page(Page::Clipboard);
        desk.shell.open(&desk.state, Some(clipboard), desk.now);
        desk.shell.listen(&desk.state, desk.now);
        desk.send(Event::Typed("text".into()));
        assert_eq!(desk.shell.view(), clipboard);
        assert_eq!(desk.shell.panel.local.clip_search, "text");
        // Some people do not want this.
        desk.shell.close(&desk.state, desk.now);
        desk.state.settings.launcher.types = false;
        desk.shell.open(&desk.state, Some(home), desk.now);
        desk.shell.listen(&desk.state, desk.now);
        desk.send(Event::Typed("s".into()));
        assert_eq!(desk.shell.view(), home);
    }

    #[test]
    fn a_preview_closes_before_the_panel_does() {
        for shortcut in [false, true] {
            let mut desk = Desk::new(Settings::default());
            let text = "a line\n".repeat(60);
            desk.state.clips.push(ClipContent::plain(text), None, 0);
            desk.shell.panel.view = View::Page(Page::Clipboard);
            desk.shell.open(&desk.state, None, desk.now);
            if shortcut {
                desk.shell.listen_to_launch(&desk.state, desk.now);
            } else {
                desk.shell.listen(&desk.state, desk.now);
            }
            desk.wait(1.0);
            let height = desk.shell.body(desk.now).h;
            let press = |desk: &mut Desk, key: Key| {
                let held = Modifiers::default();
                desk.send(Event::Key { key, held });
                desk.wait(2.0);
            };
            press(&mut desk, Key::Down);
            desk.send(Event::Typed(" ".into()));
            assert!(desk.shell.previews(), "{shortcut}");
            desk.wait(2.0);
            assert!(desk.shell.body(desk.now).h > height + 50.0);
            press(&mut desk, Key::Escape);
            assert!(desk.shell.is_open() && !desk.shell.previews());
            assert_eq!(desk.shell.body(desk.now).h, height);
            press(&mut desk, Key::Escape);
            assert!(!desk.shell.is_open());
        }
    }

    #[test]
    fn a_page_with_a_search_takes_what_is_typed() {
        for view in [View::Page(Page::Clipboard), View::Settings] {
            for shortcut in [false, true] {
                let mut desk = Desk::new(Settings::default());
                desk.shell.panel.view = view;
                desk.shell.open(&desk.state, None, desk.now);
                if shortcut {
                    desk.shell.listen_to_launch(&desk.state, desk.now);
                } else {
                    desk.shell.listen(&desk.state, desk.now);
                }
                desk.wait(1.0);
                // The cursor is gone after a click beside the field.
                let body = desk.shell.body(desk.now);
                desk.click(body.x + body.w / 2.0, body.bottom() - 3.0);
                assert!(desk.shell.memory.editing.is_none());
                for typed in [" ", "o", "n"] {
                    desk.send(Event::Typed(typed.into()));
                }
                let local = &desk.shell.panel.local;
                let found = [&local.clip_search, &local.settings_search].map(|text| &**text);
                let wanted = if view == View::Settings {
                    ["", "on"]
                } else {
                    ["on", ""]
                };
                assert_eq!((desk.shell.view(), found), (view, wanted), "{shortcut}");
            }
        }
    }

    #[test]
    fn typing_after_the_shortcut_finds_apps_on_every_page() {
        let launcher = View::Page(Page::Launcher);
        let views = View::all(&Desk::new(Settings::default()).state);
        for view in views.into_iter().filter(|view| *view != launcher) {
            let mut desk = Desk::new(Settings::default());
            desk.shell.panel.view = view;
            desk.shell.open(&desk.state, None, desk.now);
            desk.shell.listen_to_launch(&desk.state, desk.now);
            for typed in [" ", "s", "af"] {
                desk.send(Event::Typed(typed.into()));
            }
            let found = &desk.shell.panel.local.launcher_text;
            assert_eq!((desk.shell.view(), &**found), (launcher, "saf"), "{view:?}");
            desk.shell.close(&desk.state, desk.now);
            desk.wait(2.0);
            assert_eq!(desk.shell.view(), view, "there it is again");
            // Some letters are composed first.
            desk.shell.open(&desk.state, None, desk.now);
            desk.shell.listen_to_launch(&desk.state, desk.now);
            desk.send(Event::Composing("ka".into()));
            desk.send(Event::Composing(String::new()));
            desk.send(Event::Typed("か".into()));
            let found = &desk.shell.panel.local.launcher_text;
            assert_eq!((desk.shell.view(), &**found), (launcher, "か"), "{view:?}");
        }
    }

    #[test]
    fn a_page_that_nobody_chose_does_not_stay() {
        let mut desk = Desk::new(Settings::default());
        let show = |desk: &mut Desk, page: Page, chosen: Option<char>| {
            desk.show(page);
            assert_eq!(desk.shell.view(), View::Page(page));
            if let Some(digit) = chosen {
                desk.choose(digit);
            }
            desk.shell.close(&desk.state, desk.now);
            desk.wait(2.0);
            desk.shell.view()
        };
        let pages = View::all(&desk.state);
        assert_eq!(show(&mut desk, Page::Clipboard, None), pages[0]);
        assert_eq!(show(&mut desk, Page::Clipboard, Some('5')), pages[4]);
        assert_eq!(show(&mut desk, Page::Notes, None), pages[4]);
        // The page for files is not left again if some were put there.
        let at = Point::new(500.0, 5.0);
        desk.send(Event::FilesOver(at));
        desk.send(Event::FilesLeft);
        desk.wait(2.0);
        assert_eq!(desk.shell.view(), pages[4]);
        desk.send(Event::FilesOver(at));
        desk.send(Event::FilesDropped(vec!["/a.txt".into()]));
        desk.shell.close(&desk.state, desk.now);
        desk.wait(2.0);
        assert_eq!(desk.shell.view(), View::Page(Page::Shelf));
        // There is another one if it is gone, or if that is wanted.
        desk.state.settings.shelf.enabled = false;
        desk.wait(1.0);
        desk.shell.handle(&desk.state, None, desk.now);
        assert_eq!(desk.shell.view(), pages[0]);
    }

    #[test]
    fn the_page_stays_until_the_panel_is_closed() {
        let mut desk = Desk::new(Settings::default());
        desk.show(Page::Clipboard);
        desk.shell.listen(&desk.state, desk.now);
        desk.send(Event::Typed("text".into()));
        desk.wait(2.0);
        desk.shell.close(&desk.state, desk.now);
        desk.wait(0.05);
        assert_eq!(desk.shell.view(), View::Page(Page::Clipboard));
        assert_eq!(desk.shell.panel.local.clip_search, "text");
        desk.wait(2.0);
        assert_eq!(desk.shell.view(), View::first(&desk.state));
        assert_eq!(desk.shell.panel.local.clip_search, "");
    }

    #[test]
    fn nothing_is_pointed_at_while_files_are_held_over_the_panel() {
        let mut desk = Desk::new(Settings::default());
        desk.show(Page::Shelf);
        desk.wait(1.0);
        let body = desk.shell.body(desk.now);
        // The pointer brings files, and passes an icon on its way.
        desk.point(body.x + 33.0, 18.0);
        desk.wait(2.0);
        let memory = &desk.shell.memory;
        assert!(memory.hot.is_some() && memory.tip_area.is_some());
        let place = body.center();
        desk.send(Event::FilesOver(place));
        desk.wait(2.0);
        let memory = &desk.shell.memory;
        assert!(memory.hot.is_none() && memory.tip_area.is_none());
        assert!(desk.shell.is_open(), "they are still there");
        // Then it is where it let go of them.
        desk.send(Event::FilesDropped(vec!["/a.txt".into()]));
        assert_eq!(desk.shell.memory.pointer, Some(place));
        desk.wait(2.0);
        assert!(desk.shell.is_open());
        desk.send(Event::Left);
        desk.wait(2.0);
        assert!(!desk.shell.is_open());
    }

    #[test]
    fn the_panel_closes_when_files_go_on() {
        let mut desk = Desk::new(Settings::default());
        for open in [false, true] {
            if open {
                desk.point(500.0, 10.0);
                desk.wait(2.0);
            }
            assert_eq!(desk.shell.is_open(), open);
            desk.send(Event::FilesOver(Point::new(500.0, 80.0)));
            desk.wait(2.0);
            assert!(desk.shell.is_open());
            desk.send(Event::FilesLeft);
            desk.wait(2.0);
            assert!(!desk.shell.is_open());
        }
    }

    #[test]
    fn it_opens_with_the_first_page_if_that_is_wanted() {
        let mut desk = Desk::new(Settings::default());
        desk.state.settings.panel.first_page = FirstPage::First;
        desk.show(Page::Home);
        desk.choose('7');
        assert_ne!(desk.shell.view(), View::first(&desk.state));
        desk.shell.close(&desk.state, desk.now);
        desk.wait(2.0);
        desk.point(500.0, 5.0);
        desk.wait(1.0);
        assert!(desk.shell.is_open());
        assert_eq!(desk.shell.view(), View::first(&desk.state));
    }

    #[test]
    fn what_was_looked_for_is_forgotten_when_the_panel_closes() {
        let mut desk = Desk::new(Settings::default());
        let words = |desk: &Desk| {
            let local = &desk.shell.panel.local;
            [
                &*local.clip_search,
                &*local.launcher_text,
                &*local.settings_search,
            ]
            .concat()
        };
        for view in [
            View::Page(Page::Clipboard),
            View::Page(Page::Launcher),
            View::Settings,
        ] {
            // What is typed the second time is not added to the words before.
            for typed in ["folder", "accent"] {
                desk.shell.open(&desk.state, Some(view), desk.now);
                desk.shell.listen(&desk.state, desk.now);
                desk.wait(1.0);
                desk.send(Event::Typed(typed.into()));
                assert_eq!((desk.shell.view(), words(&desk)), (view, typed.into()));
                desk.send(Event::PressedOutside);
                desk.wait(2.0);
                assert_eq!(words(&desk), "");
            }
        }
    }

    #[test]
    fn only_pictures_that_are_seen_first_stay_when_the_panel_closes() {
        let mut desk = Desk::new(Settings::default());
        for number in 0..60 {
            let path = format!("/{number}.png");
            let content = ClipContent::Image {
                width: 9,
                height: number,
                size: 9,
                path: path.clone(),
                thumbnail: path,
                digest: number.into(),
            };
            desk.state.clips.push(content, None, number.into());
        }
        let app = |number: u32| App {
            name: format!("{number:03}"),
            path: format!("/{number:03}.app"),
        };
        desk.state.set_apps((0..200).map(app).collect());
        let icon = |app: &App| (app.path.clone(), None);
        desk.state.icons = desk.state.apps.iter().map(icon).collect();
        desk.show(Page::Clipboard);
        for number in 0..60 {
            desk.shell.panel.thumbs.get(&format!("/{number}.png"));
        }
        let asked = desk.shell.take_actions();
        assert!(matches!(&asked[..], [Action::Thumbs(all)] if all.len() == 60));
        desk.wait(1.0);
        assert_eq!(
            desk.shell.take_actions(),
            [],
            "it needs them while it is open"
        );
        desk.shell.close(&desk.state, desk.now);
        desk.wait(0.05);
        assert_eq!(desk.shell.take_actions(), [], "and while it closes");
        desk.wait(2.0);
        let thumbs = &desk.shell.panel.thumbs;
        assert!(thumbs.has("/59.png") && !thumbs.has("/0.png"));
        let actions = desk.shell.take_actions();
        let [Action::KeepIcons(kept)] = &actions[..] else {
            panic!("{actions:?}");
        };
        assert_eq!(kept[0], "/000.app");
        assert!((20..100).contains(&kept.len()), "{}", kept.len());
        desk.state.icons.retain(|path, _| kept.contains(path));
        desk.wait(2.0);
        assert_eq!(desk.shell.take_actions(), [], "once is enough");
    }

    #[test]
    fn a_click_that_opens_or_closes_the_panel_taps_back() {
        let mut desk = Desk::new(Settings::default());
        desk.click(500.0, 10.0);
        assert_eq!(desk.shell.take_actions(), [Action::Tap]);
        desk.click(500.0, 100.0);
        assert!(
            desk.shell.take_actions().is_empty(),
            "a click inside is not one"
        );
        desk.click(20.0, 100.0);
        assert_eq!(desk.shell.take_actions(), [Action::Tap]);
    }

    #[test]
    fn a_hidden_panel_needs_no_window() {
        let mut desk = Desk::new(Settings::default());
        assert!(!desk.paint().is_empty());
        desk.shell.hide(true);
        assert_eq!(desk.shell.window(&desk.state, desk.now), Rect::default());
        assert!(desk.paint().is_empty());
        desk.shell.hide(false);
        assert!(
            !desk.paint().is_empty(),
            "it is painted again when it is back"
        );
    }

    #[test]
    fn whoever_answers_the_system_finds_the_panel_open() {
        for page in [Page::Mirror, Page::Calendar] {
            answers_the_system(page);
        }
    }

    fn answers_the_system(page: Page) {
        let mut desk = Desk::new(Settings::default());
        desk.shell
            .open(&desk.state, Some(View::Page(page)), desk.now);
        desk.point(500.0, 100.0);
        if page == Page::Mirror {
            desk.state.camera = Camera::Asking;
        } else {
            desk.state.access = Access::Asked;
        }
        desk.shell.handle(&desk.state, None, desk.now);
        desk.point(500.0, 500.0);
        desk.wait(30.0);
        desk.send(Event::PressedOutside);
        assert!(desk.shell.is_open(), "the question is somewhere else");

        desk.state.camera = Camera::Starting;
        desk.state.access = Access::Granted;
        desk.shell.handle(&desk.state, None, desk.now);
        desk.point(500.0, 400.0);
        desk.wait(8.0);
        assert!(desk.shell.is_open(), "nobody was back yet");
        desk.point(500.0, 100.0);
        desk.point(500.0, 500.0);
        desk.wait(5.0);
        assert!(!desk.shell.is_open());
    }

    #[test]
    fn a_click_in_another_application_closes_it() {
        let mut desk = Desk::new(Settings::default());
        desk.click(500.0, 10.0);
        assert!(desk.shell.is_open());
        desk.send(Event::PressedOutside);
        assert!(!desk.shell.is_open());
        desk.send(Event::PressedOutside);
        assert!(!desk.shell.is_open(), "and does nothing to a closed one");
    }

    #[test]
    fn a_click_next_to_the_panel_closes_it() {
        let mut desk = Desk::new(Settings::default());
        desk.click(500.0, 10.0);
        assert!(desk.shell.is_open(), "a click does not wait");
        desk.wait(1.0);
        desk.click(500.0, 100.0);
        assert!(desk.shell.is_open());
        desk.click(20.0, 100.0);
        assert!(!desk.shell.is_open());
    }

    #[test]
    fn a_change_of_the_settings_is_seen_at_once() {
        let mut desk = Desk::new(Settings::default());
        desk.paint();
        desk.state.settings.panel.idle_height = 50.0;
        desk.shell.handle(&desk.state, None, desk.now);
        desk.wait(2.0);
        assert_eq!(desk.alpha(500.0, 40.0), 255);
    }

    #[test]
    fn every_way_to_open_and_to_close_ends_in_the_same_place() {
        for (shape, width) in [(Shape::Notch, 540.0), (Shape::Island, 280.0)] {
            let desk = |change: &dyn Fn(&mut Settings)| {
                let mut settings = Settings::default();
                settings.panel.shape = shape;
                settings.panel.width = width;
                change(&mut settings);
                let mut desk = Desk::new(settings);
                desk.shell.handle(&desk.state, None, desk.now);
                desk.paint();
                desk
            };
            let mut still = desk(&|settings| settings.appearance.motion = Motion::Off);
            let closed = still.target.clone();
            still.show(Page::Home);
            still.paint();
            for (opening, closing) in Opening::ALL.iter().zip(Closing::ALL) {
                let mut desk = desk(&|settings| {
                    settings.appearance.opening = *opening;
                    settings.appearance.closing = *closing;
                });
                desk.show(Page::Home);
                desk.paint();
                let there = desk.target == still.target;
                assert_eq!(there, *opening == Opening::Off, "{opening:?}");
                desk.run(1.5);
                assert!(
                    desk.target == still.target,
                    "{opening:?}, {shape:?}, {width}"
                );
                assert_eq!(desk.wait(9.0), 0, "{opening:?}: it is over");
                desk.shell.close(&desk.state, desk.now);
                desk.run(1.5);
                assert!(desk.target == closed, "{closing:?}, {shape:?}, {width}");
                assert_eq!(desk.wait(9.0), 0, "{closing:?}: it is over");
            }
        }
    }

    #[test]
    fn a_panel_at_the_edge_leaves_no_gap_there_whatever_it_does() {
        for (opening, closing) in Opening::ALL.iter().zip(Closing::ALL) {
            let mut settings = Settings::default();
            settings.panel.shape = Shape::Notch;
            settings.appearance.motion = Motion::Bouncy;
            settings.appearance.opening = *opening;
            settings.appearance.closing = *closing;
            let mut desk = Desk::new(settings);
            for step in 0..120 {
                match step {
                    1 | 14 | 30 => desk.show(Page::Home),
                    10 | 18 | 80 => desk.shell.close(&desk.state, desk.now),
                    _ => {}
                }
                desk.now += 1.0 / 60.0;
                desk.paint();
                assert_eq!(desk.alpha(500.0, 0.0), 255, "{opening:?}, {step}");
            }
        }
    }

    #[test]
    fn a_panel_that_slides_is_solid_until_it_is_gone() {
        for (shape, width, speed) in [
            (Shape::Notch, 540.0, 100.0),
            (Shape::Notch, 280.0, 40.0),
            (Shape::Island, 540.0, 40.0),
            (Shape::Island, 280.0, 100.0),
        ] {
            let desk = |shade: f32| {
                let mut settings = Settings::default();
                settings.panel.shape = shape;
                settings.panel.width = width;
                settings.panel.idle_width = 100.0;
                settings.appearance.corner_radius = 10.0;
                settings.appearance.shadow = shade;
                settings.appearance.glow = shade;
                settings.appearance.motion_speed = speed;
                settings.appearance.opening = Opening::Drop;
                settings.appearance.closing = Closing::Lift;
                Desk::new(settings)
            };
            let (mut plain, mut shaded) = (desk(0.0), desk(100.0));
            // Beside the closed shape, and away from the corners of the panel.
            let x = 500.0 - width / 2.0 + 60.0;
            let (mut height, mut shade) = (0, 0);
            for frame in 0..600 {
                for desk in [&mut plain, &mut shaded] {
                    match frame {
                        0 => desk.show(Page::Home),
                        300 => desk.shell.close(&desk.state, desk.now),
                        _ => {}
                    }
                    desk.now += 1.0 / 120.0;
                    desk.paint();
                }
                let column = (0..400).map(|y| plain.alpha(x, y as f32 + 0.5));
                let column: Vec<u32> = column.filter(|alpha| *alpha > 0).collect();
                let edges = column.iter().filter(|alpha| **alpha < 255).count();
                assert!(edges <= 2, "{shape:?}, {width}, {frame}: {column:?}");
                let moved = column.len().abs_diff(height);
                assert!(moved < 40, "{shape:?}, {width}, {frame}: {moved}");
                height = column.len();
                let before = std::mem::replace(&mut shade, shaded.alpha(x, 0.5));
                assert!(shade > 0 || before < 12, "{shape:?}, {width}: {before}");
                assert!(frame != 299 || height > 100, "it is open");
            }
            assert_eq!((height, shade), (0, 0), "{shape:?}, {width}");
        }
    }

    #[test]
    fn a_way_that_somebody_chooses_is_shown_at_once() {
        let mut desk = Desk::new(Settings::default());
        desk.shell.open(&desk.state, Some(View::Settings), desk.now);
        desk.run(1.0);
        desk.point(500.0, 150.0);
        desk.run(0.5);
        let body = desk.shell.body(desk.now);
        let changes: [fn(&mut Settings); 3] = [
            |settings| settings.appearance.opening = Opening::Drop,
            |settings| settings.appearance.closing = Closing::Fade,
            |settings| settings.appearance.motion = Motion::Bouncy,
        ];
        for change in changes {
            change(&mut desk.state.settings);
            desk.shell.handle(&desk.state, None, desk.now);
            let mut hidden = 0;
            for _ in 0..80 {
                desk.now += 1.0 / 30.0;
                desk.paint();
                hidden += u32::from(desk.alpha(500.0, 150.0) == 0);
                assert!(desk.shell.is_open() && desk.shell.view() == View::Settings);
                assert!(
                    desk.shell.body(desk.now).encloses(body),
                    "it can be pointed at"
                );
            }
            assert!((5..30).contains(&hidden), "{hidden}");
            assert_eq!(desk.alpha(500.0, 150.0), 255);
            assert_eq!(desk.wait(9.0), 0, "it is over");
        }
        // It does not happen again, and never without movement.
        desk.state.settings.appearance.motion_speed = 200.0;
        desk.shell.handle(&desk.state, None, desk.now);
        assert!(desk.wait(3.0) < 3);
        desk.state.settings.appearance.motion = Motion::Off;
        desk.state.settings.appearance.opening = Opening::Zoom;
        desk.shell.handle(&desk.state, None, desk.now);
        assert!(desk.wait(3.0) < 3);
    }

    #[test]
    fn whoever_has_seen_enough_goes_on() {
        let mut desk = Desk::new(Settings::default());
        desk.shell.open(&desk.state, Some(View::Settings), desk.now);
        desk.wait(2.0);
        let closed = |desk: &mut Desk| {
            desk.state.settings.appearance.closing = Closing::Off;
            desk.state.settings.appearance.opening = Opening::Off;
            desk.shell.handle(&desk.state, None, desk.now);
            desk.wait(0.1);
            assert_eq!(desk.alpha(500.0, 150.0), 0);
        };
        closed(&mut desk);
        desk.click(500.0, 150.0);
        desk.paint();
        assert_eq!(desk.alpha(500.0, 150.0), 255, "a click ends it");
        desk.state.settings.appearance.closing = Closing::Fold;
        desk.shell.handle(&desk.state, None, desk.now);
        desk.run(2.0);
        closed(&mut desk);
        let spoken = desk.hear().expect("something has changed");
        let mut parts = spoken.parts.iter();
        let tab = parts.find(|part| part.name == "Timers");
        let id = tab.expect("a screen reader still finds everything").id;
        desk.wish(id, Wish::Press);
        desk.run(1.0);
        assert_eq!(desk.shell.view(), View::Page(Page::Timers));
        assert_eq!(desk.alpha(500.0, 100.0), 255);
        desk.shell.open(&desk.state, Some(View::Settings), desk.now);
        desk.state.settings.appearance.closing = Closing::Fold;
        desk.shell.handle(&desk.state, None, desk.now);
        desk.run(2.0);
        closed(&mut desk);
        let (key, held) = (Key::Escape, Modifiers::default());
        desk.send(Event::Key { key, held });
        desk.run(1.0);
        assert!(!desk.shell.is_open(), "Escape closes the panel as always");
        assert_eq!(desk.alpha(500.0, 150.0), 0);
    }

    #[test]
    fn it_opens_again_if_the_pointer_left_when_it_closed_to_show_that() {
        let mut desk = Desk::new(Settings::default());
        desk.shell.open(&desk.state, Some(View::Settings), desk.now);
        desk.run(1.0);
        // It was there, so nothing else keeps the panel open.
        desk.point(500.0, 150.0);
        desk.state.settings.appearance.opening = Opening::Zoom;
        desk.shell.handle(&desk.state, None, desk.now);
        desk.run(0.2);
        // The window only has the pointer where something is painted.
        desk.send(Event::Left);
        desk.run(5.0);
        assert!(desk.shell.is_open());
        assert_eq!(desk.alpha(500.0, 150.0), 255);
        desk.point(500.0, 150.0);
        desk.send(Event::Left);
        desk.run(2.0);
        assert!(!desk.shell.is_open(), "whoever leaves later closes it");
    }

    #[test]
    fn every_way_to_change_pages_ends_in_the_same_place() {
        let mut still = Desk::new(Settings::default());
        still.show(Page::Shelf);
        still.run(1.5);
        for turning in Turning::ALL {
            let mut settings = Settings::default();
            settings.appearance.turning = *turning;
            let mut desk = Desk::new(settings);
            desk.show(Page::Home);
            desk.run(1.5);
            desk.show(Page::Shelf);
            desk.run(1.5);
            assert!(desk.target == still.target, "{turning:?}");
            assert_eq!(desk.wait(9.0), 0, "{turning:?}: it is over");
        }
    }

    #[test]
    fn it_glides_to_another_place_on_the_same_screen() {
        let mut desk = Desk::new(Settings::default());
        let middle = |desk: &Desk| desk.shell.body(desk.now).center().x;
        desk.paint();
        desk.state.settings.panel.position = 80.0;
        desk.shell.handle(&desk.state, None, desk.now);
        assert_eq!(middle(&desk), 500.0, "nothing jumps");
        desk.wait(0.1);
        assert!((520.0..780.0).contains(&middle(&desk)));
        desk.wait(1.0);
        assert_eq!((middle(&desk), desk.shell.next_wake()), (800.0, None));
        // Between two screens, there is no way.
        desk.state.screen.size.w = 2000.0;
        desk.shell.handle(&desk.state, None, desk.now);
        assert_eq!(middle(&desk), 1600.0);
    }

    #[test]
    fn the_window_stands_still_while_the_shape_moves() {
        let mut desk = Desk::new(Settings::default());
        desk.paint();
        let closed = desk.shell.window(&desk.state, desk.now);
        desk.click(500.0, 10.0);
        let open = desk.shell.window(&desk.state, desk.now);
        assert!(open.w > 540.0 && open.h > 180.0 && open.y == 0.0);
        let mut last = 0.0;
        while !desk.shell.panel.is_still(desk.now) {
            desk.now += 1.0 / 60.0;
            desk.paint();
            let body = desk.shell.body(desk.now);
            assert!(body.w >= last, "it only grows");
            last = body.w;
            assert_eq!(desk.shell.window(&desk.state, desk.now), open);
        }
        desk.shell.close(&desk.state, desk.now);
        desk.wait(2.0);
        assert_eq!(desk.shell.window(&desk.state, desk.now), closed);
    }

    #[test]
    fn without_motion_it_is_open_at_once() {
        let mut settings = Settings::default();
        settings.appearance.motion = oriel_core::settings::Motion::Off;
        let mut desk = Desk::new(settings);
        desk.paint();
        desk.click(500.0, 10.0);
        assert!(desk.wait(1.0) <= 2);
        assert_eq!(desk.alpha(500.0, 100.0), 255);
    }

    #[test]
    fn close_areas_are_painted_together() {
        let mut desk = Desk::new(Settings::default());
        desk.click(500.0, 10.0);
        desk.wait(2.0);
        let window = desk.shell.window(&desk.state, desk.now);
        let area = |x: f32| Rect::new(window.x + x, 20.0, 20.0, 20.0);
        desk.shell
            .memory
            .dirty
            .extend([area(10.0), area(26.0), area(300.0), area(12.0)]);
        let mut painted = desk.paint();
        painted.sort_by_key(|area| area.x0);
        assert_eq!(
            painted,
            [PxRect::new(10, 20, 46, 40), PxRect::new(300, 20, 320, 40)]
        );
        assert!(desk.paint().is_empty(), "nothing is left");
    }

    #[test]
    fn a_click_on_a_notice_leads_to_what_it_was_about() {
        let mut desk = Desk::new(Settings::default());
        let news = News::Copied("text".into());
        desk.shell.tell(&desk.state, news, 5.0, desk.now);
        desk.now += 1.0;
        desk.click(500.0, 10.0);
        assert!(desk.shell.is_open());
        assert_eq!(desk.shell.view(), View::Page(Page::Clipboard));
        // Later, there is the page from before.
        desk.shell.close(&desk.state, desk.now);
        desk.wait(1.0);
        desk.point(500.0, 400.0);
        desk.click(500.0, 10.0);
        assert!(desk.shell.is_open());
        assert_eq!(desk.shell.view(), View::Page(Page::Home));
    }

    #[test]
    fn what_was_told_before_is_not_there_any_more_when_the_panel_closes() {
        let mut desk = Desk::new(Settings::default());
        let closes = |desk: &mut Desk| {
            desk.shell.open(&desk.state, None, desk.now);
            desk.wait(1.0);
            desk.shell.close(&desk.state, desk.now);
            desk.now += 0.1;
            desk.paint();
            (0..200)
                .map(|x| desk.pixel(400.0 + x as f32, 46.0))
                .collect::<Vec<_>>()
        };
        let before = closes(&mut desk);
        desk.wait(1.0);
        desk.shell
            .tell(&desk.state, News::Copied("text".into()), 5.0, desk.now);
        desk.wait(1.0);
        assert_eq!(closes(&mut desk), before);
    }

    #[test]
    fn what_is_beside_a_notch_can_be_read_with_every_theme() {
        for theme in oriel_core::themes::THEMES {
            for notch in [Some(Rect::new(400.0, 0.0, 200.0, 32.0)), None] {
                let mut desk = Desk::new(Settings::default());
                theme.apply(&mut desk.state.settings.appearance);
                desk.state.screen.notch = notch;
                desk.shell.handle(&desk.state, None, desk.now);
                let news = News::Copied("text".into());
                desk.shell.tell(&desk.state, news, 5.0, desk.now);
                desk.wait(1.0);
                // Below the notch, the text is as far from its ground as it gets.
                let row = (36..60).flat_map(|y| (380..620).map(move |x| (x as f32, y as f32)));
                let mut seen: Vec<Color> = Vec::new();
                for (x, y) in row {
                    let [_, r, g, b] = desk.pixel(x, y).to_be_bytes();
                    seen.push(Color::rgb(r, g, b));
                }
                let ground = seen[0];
                let contrast = |color: &Color| color.contrast(ground);
                let most = seen.iter().map(contrast).fold(0.0, f32::max);
                assert!(most > 9.0, "{} with {notch:?}: {most}", theme.name);
                if notch.is_some() {
                    assert_eq!(ground, Color::BLACK, "{}", theme.name);
                }
            }
        }
    }

    #[test]
    fn the_shape_changes_its_colour_evenly_with_every_theme() {
        for theme in oriel_core::themes::THEMES {
            for notch in [Some(Rect::new(400.0, 0.0, 200.0, 32.0)), None] {
                let mut desk = Desk::new(Settings::default());
                theme.apply(&mut desk.state.settings.appearance);
                desk.state.screen.notch = notch;
                desk.shell.handle(&desk.state, None, desk.now);
                desk.paint();
                // Above everything that is on it.
                let color = |desk: &mut Desk| desk.pixel(500.0, 3.0).to_be_bytes();
                let closed = color(&mut desk);
                let mut last = closed;
                for frame in 0..80 {
                    match frame {
                        0 => desk.show(Page::Home),
                        40 => desk.shell.close(&desk.state, desk.now),
                        _ => {}
                    }
                    desk.now += 1.0 / 60.0;
                    desk.paint();
                    let now = color(&mut desk);
                    let moved = now.iter().zip(last).map(|(now, last)| now.abs_diff(last));
                    let moved = moved.max();
                    assert!(
                        moved < Some(96),
                        "{} with {notch:?}, {frame}: {last:x?} to {now:x?}",
                        theme.name
                    );
                    last = now;
                }
                assert_eq!(last, closed, "{} with {notch:?}", theme.name);
            }
        }
    }

    #[test]
    fn a_new_track_is_announced_below_the_shape() {
        let mut desk = Desk::new(Settings::default());
        desk.paint();
        desk.state.media.title = "Song".into();
        desk.shell.tell(&desk.state, News::Track, 2.5, desk.now);
        desk.wait(1.0);
        assert_eq!(desk.alpha(500.0, 50.0), 255);
        desk.wait(3.0);
        assert_eq!(desk.alpha(500.0, 50.0), 0);
        assert_eq!(desk.shell.next_wake(), None);
    }

    impl Desk {
        fn hear(&mut self) -> Option<Spoken> {
            self.shell.spoken(&self.state, self.now)
        }

        fn wish(&mut self, id: Id, wish: Wish) {
            self.send(Event::Wished(id, wish));
        }
    }

    #[test]
    fn a_screen_reader_opens_the_closed_shape() {
        let mut desk = Desk::new(Settings::default());
        let spoken = desk.hear().expect("nobody has listened yet");
        assert_eq!(spoken.parts.len(), 1);
        let (id, name) = (spoken.parts[0].id, &spoken.parts[0].name);
        assert_eq!(name, "Oriel");
        assert_eq!(desk.hear(), None, "nothing has happened since");
        desk.wish(id, Wish::Focus);
        assert!(!desk.shell.is_open());
        desk.wish(id, Wish::Press);
        assert!(desk.shell.is_open());
        assert_eq!(desk.shell.keyboard(), Keyboard::Typing);
        // Everything is there at once, however long the shape takes to grow.
        let spoken = desk.hear().expect("it has opened");
        assert!(spoken.parts.iter().any(|part| part.name == "Settings"));
        assert!(spoken.parts.iter().all(|part| part.id != id));
        // Nothing moves on for somebody who leaves it alone.
        desk.wait(5.0);
        assert!(desk.shell.is_open());
    }

    #[test]
    fn the_ring_goes_along_with_the_page() {
        let mut desk = Desk::new(Settings::default());
        desk.show(Page::Home);
        let tab = |desk: &mut Desk, control| {
            let held = Modifiers {
                control,
                ..Modifiers::default()
            };
            let key = Key::Tab;
            desk.send(Event::Key { key, held });
        };
        // Somebody is quicker than the shape, which has no room for the icons yet.
        tab(&mut desk, false);
        let home = crate::header::id(View::Page(Page::Home));
        assert_eq!(desk.shell.memory.focus, Some(home));
        tab(&mut desk, true);
        let view = View::Page(Page::Shelf);
        assert_eq!(desk.shell.view(), view);
        assert_eq!(desk.shell.memory.focus, Some(crate::header::id(view)));
        let spoken = desk.hear().expect("the page has changed");
        let part = spoken
            .parts
            .iter()
            .find(|part| Some(part.id) == spoken.focus);
        assert_eq!(part.expect("it is there").name, view.name());
    }

    #[test]
    fn a_screen_reader_hears_where_everything_will_be() {
        let mut desk = Desk::new(Settings::default());
        desk.paint();
        for open in [true, false] {
            if open {
                desk.show(Page::Timers);
            } else {
                desk.shell.close(&desk.state, desk.now);
            }
            desk.wait(0.02);
            let spoken = desk.hear().expect("it has begun to move");
            desk.wait(3.0);
            assert_eq!(desk.hear(), Some(spoken), "it is there now");
        }
    }

    #[test]
    fn a_hidden_panel_has_nothing_to_say() {
        let mut desk = Desk::new(Settings::default());
        assert!(desk.hear().is_some_and(|spoken| !spoken.parts.is_empty()));
        desk.shell.hide(true);
        assert_eq!(desk.hear(), Some(Spoken::default()));
        desk.shell.hide(false);
        assert!(desk.hear().is_some_and(|spoken| !spoken.parts.is_empty()));
    }

    #[test]
    fn a_screen_reader_turns_the_pages() {
        let mut desk = Desk::new(Settings::default());
        desk.show(Page::Home);
        let spoken = desk.hear().expect("it has opened");
        let tab = spoken.parts.iter().find(|part| part.name == "Timers");
        let id = tab.expect("it has a tab").id;
        desk.wish(id, Wish::Press);
        assert_eq!(desk.shell.view(), View::Page(Page::Timers));
        let spoken = desk.hear().expect("the page has changed");
        let tab = spoken.parts.iter().find(|part| part.id == id);
        assert_eq!(tab.expect("it is still there").on, Some(true));
    }

    #[test]
    fn news_are_said_while_the_panel_is_open_too() {
        let news = |spoken: Option<Spoken>| {
            let mut parts = spoken.expect("something happened").parts.into_iter();
            parts.find(|part| part.kind == Kind::News)
        };
        for open in [false, true] {
            let mut desk = Desk::new(Settings::default());
            if open {
                desk.show(Page::Home);
            }
            assert_eq!(news(desk.hear()), None);
            let told = News::Copied("a line".into());
            desk.shell.tell(&desk.state, told, 3.0, desk.now);
            let said = news(desk.hear()).expect("they are said");
            assert!(said.name.contains("a line"), "{}", said.name);
            desk.wait(4.0);
            assert_eq!(news(desk.hear()), None, "they are over");
        }
    }
}
