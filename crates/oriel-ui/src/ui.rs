//! One pass over the interface.
//!
//! The interface is a function that is called for every event and for every
//! frame. There are two kinds of passes. An update pass handles one event and
//! draws nothing; it finds out what has to be painted. A paint pass draws
//! exactly that. Widgets run the same code in both, and what they have to
//! remember in between is kept in [`Memory`].

use crate::{
    Button, Event, Key, Look, Pointer, backdrop,
    motion::{FRAME, Tween, next_frame},
    spoken::{FAR, Kind, Listing, Spoken, Wish},
    widgets::{Changing, Editing, Marked, Menu, Offer, Picker, Recording, Scroll, Tip},
};
use oriel_draw::{Canvas, Paint, Picture, Point, Rect, Shape, TextStyle};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher as _},
};

/// Tells widgets apart from one pass to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Id(u64);

impl Id {
    /// The same source always gives the same id.
    pub fn new(source: impl Hash) -> Self {
        let mut hasher = DefaultHasher::new();
        source.hash(&mut hasher);
        Self(hasher.finish())
    }

    /// The id of a part of this widget.
    pub fn part(self, source: impl Hash) -> Self {
        Self::new((self.0, source))
    }

    /// The same as a number, for those who only know numbers.
    pub fn number(self) -> u64 {
        self.0
    }

    /// The id that has this number.
    pub fn from_number(number: u64) -> Self {
        Self(number)
    }
}

/// What a pass is for.
pub enum Pass {
    /// Drawing what has to be painted.
    Paint,
    /// Finding out what an event changes. Without an event, what other changes did.
    Update(Option<Event>),
    /// Writing down what is there, for a screen reader.
    Describe,
}

/// What widgets remember between passes, and what they ask for.
#[derive(Default)]
pub struct Memory {
    /// Areas that have to be painted again.
    pub(crate) dirty: Vec<Rect>,
    /// The light behind everything.
    pub(crate) light: backdrop::Kept,
    /// What the panel is filled with, below everything else.
    pub(crate) ground: Option<Paint>,
    /// The texts in fields, as they were laid out last.
    pub(crate) marked: HashMap<Id, Marked>,
    /// Areas that have to be painted again at some time. They stay until that has
    /// happened, whatever else is painted or takes place before.
    pub(crate) wakes: Vec<(f64, Rect)>,
    pub(crate) pointer: Option<Point>,
    /// Whether the key is held with which a click opens a link.
    pub(crate) follows: bool,
    /// The shape the pointer should have.
    pub(crate) shape: Pointer,
    /// The widget under the pointer, and where it can be seen.
    pub(crate) hot: Option<(Id, Rect)>,
    /// The widget on which the button went down, and where it can be seen.
    pub(crate) held: Option<(Id, Rect)>,
    /// The slider that was pressed last, and where it was then. What it changes may move it.
    pub(crate) grip: Option<(Id, Rect)>,
    tweens: HashMap<Id, (Tween, u32)>,
    /// When widgets appeared.
    appeared: HashMap<Id, (f64, u32)>,
    pub(crate) changing: HashMap<Id, Changing>,
    pub(crate) pickers: HashMap<Id, Picker>,
    /// Counts paint passes.
    pub(crate) frame: u32,
    pub(crate) scrolls: HashMap<Id, Scroll>,
    /// The text field that is being edited.
    pub(crate) editing: Option<Editing>,
    /// What waits for keys to be recorded.
    pub(crate) recording: Option<Recording>,
    /// Text that was copied from a field.
    pub(crate) copied: Option<String>,
    /// The button that copied something last, and when.
    pub(crate) copied_at: Option<(Id, f64)>,
    /// Whether a field waits for an [`Event::Pasted`].
    pub(crate) wants_paste: bool,
    pub(crate) menu: Option<Menu>,
    /// The entry that was picked from a menu, until its widget has seen it.
    pub(crate) picked: Option<(Id, usize)>,
    /// Whether another update pass is needed to finish handling an event.
    pub(crate) again: bool,
    /// When the pointer came to the widget it is on.
    pub(crate) hot_since: f64,
    pub(crate) tip: Option<Tip>,
    /// Where the last tip was drawn.
    pub(crate) tip_area: Option<Rect>,
    /// The widget that the Tab key went to last.
    pub(crate) focus: Option<Id>,
    /// The widgets that it can go to, in order.
    order: Vec<Id>,
    /// Whether the keyboard just went to that widget.
    arrives: bool,
    /// What a list should bring into sight.
    pub(crate) arrival: Option<Rect>,
    /// What the last pass wrote down for a screen reader.
    pub(crate) spoken: Option<Spoken>,
}

/// How much is shown next to what the keyboard went to. Any row is less than that.
pub(crate) const NEXT: f32 = 48.0;

/// Covers any screen.
pub(crate) const EVERYWHERE: Rect = Rect::new(-1e5, -1e5, 2e5, 2e5);

impl Memory {
    /// Asks for everything to be painted again.
    pub(crate) fn dirty_all(&mut self) {
        self.dirty.push(EVERYWHERE);
    }

    /// Where the Tab key went, unless somebody writes in a field since then.
    pub(crate) fn tabbed(&self) -> Option<Id> {
        self.focus.filter(|_| self.editing.is_none())
    }

    /// The widget that the keyboard acts on. While a field has the cursor, that is it.
    fn keyed(&self) -> Option<Id> {
        let field = self.editing.as_ref().map(|editing| editing.id);
        field.or(self.focus)
    }

    /// Ends whatever was going on, such as typing.
    pub(crate) fn close_all(&mut self) {
        self.menu = None;
        self.editing = None;
        self.marked.clear();
        self.recording = None;
        self.focus = None;
        self.held = None;
    }
}

/// What the pointer does with a widget.
#[derive(Clone, Copy, Debug, Default)]
pub struct Response {
    /// The widget.
    pub(crate) id: Option<Id>,
    /// The pointer is on it, and nothing outside it is on top. A widget inside
    /// it may be, so a row stays hovered while its own buttons are.
    pub hovered: bool,
    /// The button went down on it and is still down.
    pub held: bool,
    /// The button just went down: once, twice, ...
    pub pressed: Option<u8>,
    /// The button went down and up again on it.
    pub clicked: bool,
    /// The second button went down on it.
    pub secondary: bool,
    /// Where the pointer is while the button is held.
    pub drag: Option<Point>,
    /// The keyboard acts on it.
    pub focused: bool,
}

/// One pass over the interface.
pub struct Ui<'a> {
    pub canvas: Canvas<'a>,
    pub look: &'a Look,
    /// For the closed shape, which is black beside a real notch on any theme.
    pub(crate) closed: &'a Look,
    pub(crate) memory: &'a mut Memory,
    /// What this pass handles. Taken by the widget that uses it.
    pub(crate) event: Option<Event>,
    painting: bool,
    now: f64,
    /// The area in which widgets can be seen.
    pub(crate) clip: Rect,
    /// The area that cuts off what is outside of it, whatever of it is painted now.
    bounds: Rect,
    /// How far out of sight things in a list count as seen while nothing is painted.
    pub(crate) reach: f32,
    /// The widget that turned out to be under the pointer in this pass.
    under: Option<(Id, Rect)>,
    /// Whether something on top of the widgets gets the pointer.
    pub(crate) covered: bool,
    /// What this pass handles, until that is drawn.
    pub(crate) kept: Option<Event>,
    /// Whether the widget that uses the keyboard was part of this pass.
    pub(crate) tended: bool,
    /// What was written down so far, if this pass does that.
    pub(crate) listing: Option<Box<Listing>>,
    /// Whether this is about a screen reader, which may be ahead of what can be seen.
    pub(crate) far: bool,
    /// What a key scrolls if nothing else uses it.
    pub(crate) offer: Option<Offer>,
}

impl<'a> Ui<'a> {
    /// Starts a pass over what is inside `area`. `now` is in seconds.
    pub fn new(
        canvas: Canvas<'a>,
        look: &'a Look,
        memory: &'a mut Memory,
        area: Rect,
        pass: Pass,
        now: f64,
    ) -> Self {
        let (painting, event, listing) = match pass {
            Pass::Paint => (true, None, None),
            Pass::Update(event) => (false, event, None),
            Pass::Describe => (false, None, Some(Box::default())),
        };
        let far = listing.is_some() || matches!(event, Some(Event::Wished(..)));
        match event {
            Some(Event::Moved(at)) => memory.pointer = Some(at),
            Some(Event::Left) => memory.pointer = None,
            Some(Event::Held(held)) => memory.follows = held.shortcut(),
            _ => {}
        }
        memory.shape = Pointer::Arrow;
        memory.tip = None;
        if !painting {
            memory.order.clear();
        }
        // What is behind a menu does not notice anything.
        let covered = memory.menu.is_some();
        let (event, kept) = if covered {
            (None, event)
        } else {
            (event, None)
        };
        Self {
            canvas,
            look,
            closed: look,
            memory,
            event,
            painting,
            now,
            clip: area,
            bounds: EVERYWHERE,
            reach: 0.0,
            under: None,
            covered,
            kept,
            tended: false,
            listing,
            far,
            offer: None,
        }
    }

    /// The time in seconds, counted from any moment.
    pub fn now(&self) -> f64 {
        self.now
    }

    /// Whether this pass draws. Things that change with time should only change then.
    pub fn is_painting(&self) -> bool {
        self.painting
    }

    /// Asks for an area to be painted again.
    pub fn redraw(&mut self, area: Rect) {
        self.memory.dirty.push(area.inset(-3.0));
    }

    /// Asks for everything to be painted again.
    pub fn redraw_everything(&mut self) {
        self.memory.dirty_all();
    }

    /// Asks for an area to be painted again at some time. Whatever is painted has to
    /// ask again.
    pub fn redraw_at(&mut self, time: f64, area: Rect) {
        // One that is over, if only by a rounding error, would be over again and
        // again.
        let time = time.max(self.now + 0.001);
        let area = area.inset(-3.0);
        // Every event leads here once more. What was asked for first still counts.
        let wakes = &mut self.memory.wakes;
        let known = |(at, other): &(f64, Rect)| *at <= time && other.encloses(area);
        if !wakes.iter().any(known) {
            wakes.retain(|(at, other)| *at < time || !area.encloses(*other));
            wakes.push((time, area));
        }
    }

    /// Runs `content` so that nothing of it shows outside `area`.
    pub fn clipped<R>(&mut self, area: Rect, content: impl FnOnce(&mut Self) -> R) -> R {
        let (saved, clip, bounds) = (self.canvas.save(), self.clip, self.bounds);
        self.canvas.clip(area);
        self.clip = clip.intersect(area);
        self.bounds = bounds.intersect(area);
        let result = content(self);
        self.canvas.restore(saved);
        (self.clip, self.bounds) = (clip, bounds);
        result
    }

    /// Runs `content` more transparent.
    pub fn faded<R>(&mut self, opacity: f32, content: impl FnOnce(&mut Self) -> R) -> R {
        let saved = self.canvas.save();
        self.canvas.fade(opacity);
        let result = content(self);
        self.canvas.restore(saved);
        result
    }

    /// Runs `content` as if it was somewhere else. Only what is seen of it moves: the
    /// pointer finds it where it belongs.
    pub fn moved<R>(&mut self, dx: f32, dy: f32, content: impl FnOnce(&mut Self) -> R) -> R {
        let (saved, clip, bounds) = (self.canvas.save(), self.clip, self.bounds);
        if self.painting {
            self.canvas.shift(dx, dy);
            (self.clip, self.bounds) = (clip.shifted(-dx, -dy), bounds.shifted(-dx, -dy));
        }
        let result = content(self);
        self.canvas.restore(saved);
        (self.clip, self.bounds) = (clip, bounds);
        result
    }

    /// Runs `content`, which belongs into `area`, and shows all of it at once with its
    /// corner at `to`, `size` times as large and more transparent. Again, the pointer finds
    /// it where it belongs.
    pub fn apart(
        &mut self,
        area: Rect,
        to: Point,
        size: f32,
        opacity: f32,
        content: impl FnOnce(&mut Self),
    ) {
        if !self.painting {
            return content(self);
        }
        if opacity * 255.0 < 0.5 {
            return;
        }
        let (clip, bounds) = (self.clip, self.bounds);
        (self.clip, self.bounds) = (area, area);
        let apart = self.canvas.set_apart(area);
        content(self);
        let from = Point::new(area.x, area.y);
        self.canvas.put_back(apart, from, to, size, opacity);
        (self.clip, self.bounds) = (clip, bounds);
    }

    /// Runs `content` with shapes exactly where they are, also between pixels. That
    /// is for things that move.
    pub fn exactly<R>(&mut self, content: impl FnOnce(&mut Self) -> R) -> R {
        let saved = self.canvas.save();
        self.canvas.set_exact(true);
        let result = content(self);
        self.canvas.restore(saved);
        result
    }

    /// Whether any of `area` can be seen, so that lists can skip the rest. What is
    /// next to that counts too while nothing is painted: the keyboard can go there.
    pub fn sees(&self, area: Rect) -> bool {
        let reach = match self.painting {
            true => 0.0,
            false if self.far => FAR,
            false => self.reach,
        };
        !self.clip.inset(-reach).intersect(area).is_empty()
    }

    /// The area in which widgets can be seen.
    pub(crate) fn sight(&self) -> Rect {
        self.clip
    }

    /// Where something is once all of it can be seen, for what is on its way there.
    pub(crate) fn in_sight(&self, area: Rect) -> Rect {
        let clip = self.clip;
        let x = area.x.min(clip.right() - area.w).max(clip.x);
        let y = area.y.min(clip.bottom() - area.h).max(clip.y);
        Rect { x, y, ..area }
    }

    /// Writes text and returns the area it covers.
    pub fn text(&mut self, area: Rect, text: &str, style: &TextStyle) -> Rect {
        let place = self.canvas.text(area, text, style);
        self.describe_text(text, place);
        place
    }

    /// Writes what the things below it are about. A screen reader can go from one of
    /// these to the next.
    pub fn heading(&mut self, area: Rect, text: &str, style: &TextStyle) -> Rect {
        let place = self.canvas.text(area, text, style);
        self.describe_alone(text, place, Kind::Heading);
        place
    }

    /// Draws a small picture. A line around it that is hardly to be seen gives a white
    /// one an edge on a white panel, and a black one on a black panel.
    pub fn picture(&mut self, area: Rect, radius: f32, picture: &Picture) {
        self.canvas.picture(area, radius, picture);
        if picture.has_corners() {
            let shape = Shape::Rounded(area, radius.into());
            self.canvas.outline(shape, 0.5, self.look.line);
        }
    }

    /// Makes `area` something that can be clicked. When areas overlap, the last
    /// one is on top.
    pub fn interact(&mut self, id: Id, area: Rect) -> Response {
        let seen = self.clip.intersect(area);
        let pointer = self.memory.pointer;
        let inside = !self.covered && pointer.is_some_and(|pointer| seen.contains(pointer));
        if inside {
            self.under = Some((id, seen));
        }
        // Another widget takes the pointer away only from outside: one that is
        // inside this widget is part of it.
        let foreign = |other: Option<(Id, Rect)>| {
            other.is_some_and(|(other, place)| other != id && !seen.encloses(place))
        };
        let hot = self.memory.hot.is_some_and(|(hot, _)| hot == id);
        let held = self.memory.held.is_some_and(|(held, _)| held == id);
        let mut response = Response {
            id: Some(id),
            hovered: inside && !foreign(self.memory.hot) && !foreign(self.memory.held),
            held,
            drag: pointer.filter(|_| held),
            ..Response::default()
        };
        match &self.event {
            Some(Event::Pressed {
                button: Button::Primary,
                clicks,
                ..
            }) if hot => {
                response.pressed = Some(*clicks);
                response.drag = pointer;
                response.held = true;
                self.memory.held = Some((id, seen));
                self.redraw(area);
            }
            Some(Event::Pressed {
                button: Button::Secondary,
                ..
            }) if hot => {
                response.secondary = true;
            }
            Some(Event::Released(Button::Primary)) if held => {
                response.clicked = hot;
                self.redraw(area);
            }
            Some(Event::Moved(_)) if held => self.redraw(area),
            _ => {}
        }
        response
    }

    /// Changes the shape of the pointer while it is on a widget.
    pub fn point_with(&mut self, response: &Response, shape: Pointer) {
        if response.hovered {
            self.memory.shape = shape;
        }
    }

    /// Moves smoothly to `target` whenever that changes. `area` is where the
    /// movement can be seen.
    pub fn ease(&mut self, id: Id, target: f32, area: Rect) -> f32 {
        self.ease_from(id, target, target, 0.16, area)
    }

    /// The same with a value to start from when it is first seen, and a time.
    pub fn ease_from(&mut self, id: Id, start: f32, target: f32, seconds: f32, area: Rect) -> f32 {
        self.ease_along(id, start, target, seconds, area, f32::INFINITY)
    }

    /// The same for something that moves by `length` between 0 and 1. It is painted only
    /// as often as somebody can see that.
    pub fn ease_along(
        &mut self,
        id: Id,
        start: f32,
        target: f32,
        seconds: f32,
        area: Rect,
        length: f32,
    ) -> f32 {
        // Something that is no number could never be reached.
        let [start, target] = [start, target].map(|to| if to.is_finite() { to } else { 0.0 });
        let (now, frame) = (self.now, self.memory.frame);
        let known = self.memory.tweens.get(&id).map(|(tween, _)| *tween);
        let mut tween = known.unwrap_or(Tween::resting(start));
        if !self.painting {
            // Moving starts with the next frame. Once it has, it asks for the others.
            if tween.target() != target {
                self.redraw(area);
            }
            return tween.at(now);
        }
        if tween.target() != target {
            tween.go(target, seconds * self.look.pace, now);
        }
        if !tween.is_done(now) {
            let next = if length.is_finite() {
                next_frame(now, tween.end(), |time| tween.at(time) * length)
            } else {
                now + FRAME
            };
            self.redraw_at(next, area);
        }
        self.memory.tweens.insert(id, (tween, frame));
        tween.at(now)
    }

    /// How many seconds ago something was drawn first, without a pause since then.
    pub fn since(&mut self, id: Id) -> f64 {
        let (now, frame) = (self.now, self.memory.frame);
        let Some((start, drawn)) = self.memory.appeared.get_mut(&id) else {
            if self.painting {
                self.memory.appeared.insert(id, (now, frame));
            }
            return 0.0;
        };
        if self.painting {
            *drawn = frame;
        }
        now - *start
    }

    /// 1 while `on`, 0 otherwise, and everything between on the way.
    pub fn ease_bool(&mut self, id: Id, on: bool, area: Rect) -> f32 {
        self.ease(id, if on { 1.0 } else { 0.0 }, area)
    }

    /// Lets the Tab key reach a widget that knows what to do with the other keys.
    pub(crate) fn reachable(&mut self, id: Id, area: Rect, response: &mut Response) {
        if !self.painting {
            self.memory.order.push(id);
            self.describe(id, Kind::Button, area);
            self.about(id, |part| part.keys = true);
            self.lead(id, area);
        }
        response.focused = self.memory.keyed() == Some(id);
        if response.focused && !self.painting && std::mem::take(&mut self.memory.arrives) {
            // What comes next should be seen too.
            self.memory.arrival = Some(area.inset(-NEXT));
        }
    }

    /// Goes to a widget if a screen reader does, or has it brought into sight.
    fn lead(&mut self, id: Id, area: Rect) {
        let lead = |wish: &Wish| match wish {
            Wish::Focus => Some(true),
            Wish::Show => Some(false),
            _ => None,
        };
        let Some(focus) = self.wished(id, lead) else {
            return;
        };
        self.memory.arrival = Some(area.inset(-NEXT));
        if focus && self.memory.keyed() != Some(id) {
            self.memory.editing = None;
            self.memory.recording = None;
            self.memory.focus = Some(id);
            // What comes before it may have been different with the keyboard.
            self.memory.again = true;
            self.redraw(self.clip);
        }
    }

    /// Lets the Tab key reach a widget. Enter and the space bar then click it.
    pub fn focusable(&mut self, id: Id, area: Rect, response: &mut Response) {
        self.reachable(id, area, response);
        if self.wants_press(id) {
            response.clicked = true;
            self.redraw(area);
        }
        if !response.focused {
            return;
        }
        let pressed = match &self.event {
            Some(Event::Key {
                key: Key::Enter, ..
            }) => !self.asks_for_menu(),
            Some(Event::Typed(text)) => text == " ",
            _ => false,
        };
        if pressed {
            self.event = None;
            response.clicked = true;
            self.redraw(area);
        }
    }

    /// Whether somebody presses what stands in for the second button: a key of its own,
    /// Shift with F10, or on a Mac Control with Enter.
    pub(crate) fn asks_for_menu(&self) -> bool {
        let Some(Event::Key { key, held }) = self.event else {
            return false;
        };
        match key {
            Key::Menu => true,
            Key::Function(10) => held.shift,
            Key::Enter => cfg!(target_os = "macos") && held.control,
            _ => false,
        }
    }

    /// One step back or on, if an arrow key asks for that while the keyboard acts on
    /// something that goes from left to right.
    pub(crate) fn step(&mut self, response: &Response) -> Option<f32> {
        let step = match &self.event {
            Some(Event::Key { key: Key::Left, .. }) if response.focused => -1.0,
            Some(Event::Key {
                key: Key::Right, ..
            }) if response.focused => 1.0,
            _ => return None,
        };
        self.event = None;
        Some(step)
    }

    /// Has the keyboard act on what the arrow keys went to in a list. Before, it did on
    /// whatever the Tab key had gone to, if on anything.
    pub(crate) fn go_along(&mut self, id: Id) {
        if self.memory.tabbed().is_some() {
            self.memory.focus = Some(id);
        }
    }

    /// Leaves a list for the field above it, if the keyboard does not write there yet.
    pub(crate) fn go_back(&mut self, field: impl Hash, text: &str) {
        if self.memory.tabbed().is_some() {
            self.edit(field, text);
        }
    }

    /// Runs `content`, and says whether the keyboard acts on something in it. That
    /// is not known while painting.
    pub(crate) fn with_keys<R>(&mut self, content: impl FnOnce(&mut Self) -> R) -> (R, bool) {
        let before = self.memory.order.len();
        let result = content(self);
        let inside = self.memory.order.get(before..).unwrap_or_default();
        let keyed = self.memory.keyed();
        (result, keyed.is_some_and(|id| inside.contains(&id)))
    }

    /// Shows which widget the keyboard acts on.
    pub fn focus_ring(&mut self, response: &Response, area: Rect, radius: f32) {
        if response.focused {
            let color = self.look.accent;
            // In a list, all of the frame stays inside of it.
            let frame = area.inset(-3.0).intersect(self.bounds.inset(0.75));
            let shape = Shape::Rounded(frame, (radius + 3.0).into());
            self.canvas.outline(shape, 1.5, color);
        }
    }

    /// Goes to the next widget when Tab was pressed, or back with Shift.
    fn move_focus(&mut self) {
        let Some(Event::Key {
            key: Key::Tab,
            held,
        }) = self.event
        else {
            return;
        };
        let order = &self.memory.order;
        let count = order.len();
        let at = self
            .memory
            .keyed()
            .and_then(|id| order.iter().position(|other| *other == id));
        let next = match at {
            _ if count == 0 => return,
            None if held.shift => count - 1,
            None => 0,
            Some(at) if held.shift => (at + count - 1) % count,
            Some(at) => (at + 1) % count,
        };
        self.memory.focus = Some(order[next]);
        self.memory.arrives = true;
        self.memory.again = true;
        self.memory.editing = None;
        self.memory.recording = None;
        self.redraw(self.clip);
    }

    /// Ends the pass.
    pub fn finish(mut self) {
        self.memory.arrival = None;
        self.scroll_with_keys();
        self.move_focus();
        if !self.painting {
            // What the Tab key went to may be gone.
            let order = &self.memory.order;
            self.memory.focus = self.memory.focus.filter(|id| order.contains(id));
        }
        if matches!(self.event, Some(Event::Pressed { .. })) {
            // No tip from now on, until the pointer comes to something else.
            self.memory.hot_since = f64::INFINITY;
            if self.memory.focus.take().is_some() {
                self.redraw(self.clip);
            }
            // It cannot see the click where it is out of sight.
            if !self.tended {
                self.memory.editing = None;
                self.memory.recording = None;
            }
        }
        let id = |hot: Option<(Id, Rect)>| hot.map(|(id, _)| id);
        if id(self.under) != id(self.memory.hot) {
            for (_, area) in [self.under, self.memory.hot].into_iter().flatten() {
                self.redraw(area);
            }
            self.memory.hot_since = self.now;
        }
        self.memory.hot = self.under;
        if matches!(self.event, Some(Event::Released(Button::Primary))) {
            self.memory.held = None;
            if let Some((_, area)) = self.under {
                self.redraw(area);
            }
        }
        if let Some(listing) = self.listing {
            self.memory.spoken = Some(listing.finish(self.memory.keyed()));
        }
        if self.painting {
            let frame = self.memory.frame;
            self.memory.tweens.retain(|_, (_, used)| *used == frame);
            self.memory.appeared.retain(|_, (_, used)| *used == frame);
            self.memory.changing.retain(|_, text| text.frame == frame);
            self.memory
                .pickers
                .retain(|_, picker| picker.frame == frame);
            self.memory.marked.retain(|_, text| text.frame == frame);
            self.memory.frame = frame.wrapping_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Bench;
    use oriel_draw::{Color, Pixmap};

    const LEFT: Rect = Rect::new(0.0, 0.0, 40.0, 40.0);
    const RIGHT: Rect = Rect::new(30.0, 0.0, 40.0, 40.0);

    /// Two widgets that overlap a little.
    fn pair(ui: &mut Ui) -> [Response; 2] {
        [
            ui.interact(Id::new("left"), LEFT),
            ui.interact(Id::new("right"), RIGHT),
        ]
    }

    #[test]
    fn a_white_picture_has_an_edge_on_white() {
        const WHITE: u32 = 0xFFFF_FFFF;
        let mut bench = Bench::new(60, 40);
        bench.look.line = Color::BLACK.faded(0.12);
        let mut paint = |corner: u32| {
            let mut pixels = Pixmap::from_pixels(40, 20, vec![WHITE; 800]);
            pixels.row_mut(0)[0] = corner;
            let picture = Picture::new(pixels);
            bench.paint(|ui| {
                let page = Rect::new(0.0, 0.0, 60.0, 40.0);
                ui.canvas
                    .fill(Shape::Rounded(page, 0.0.into()), Color::WHITE);
                ui.picture(Rect::new(10.0, 10.0, 40.0, 20.0), 4.0, &picture);
            });
            bench.target.row(20).to_vec()
        };
        let row = paint(WHITE);
        assert_eq!((row[5], row[30], row[55]), (WHITE, WHITE, WHITE));
        assert!(row[8..12].iter().any(|pixel| *pixel < WHITE), "{row:x?}");
        // Icons and pages with a shadow have an edge of their own.
        assert!(paint(0).iter().all(|pixel| *pixel == WHITE));
    }

    #[test]
    fn a_time_that_is_over_is_not_asked_for() {
        let mut bench = Bench::new(100, 40);
        bench.paint(|ui| {
            let now = ui.now();
            ui.redraw_at(now - 1.0, LEFT);
            ui.redraw_at(now, LEFT);
        });
        let now = bench.now;
        assert!(bench.memory.wakes.iter().all(|(time, _)| *time > now));
    }

    #[test]
    fn what_is_painted_earlier_anyway_is_not_asked_for_twice() {
        let mut bench = Bench::new(100, 40);
        let now = bench.now;
        let inner = LEFT.inset(5.0);
        bench.paint(|ui| {
            for (time, area) in [(3.0, inner), (2.0, LEFT), (4.0, inner), (1.0, inner)] {
                ui.redraw_at(now + time, area);
            }
        });
        let times = |bench: &Bench| {
            let wakes = bench.memory.wakes.iter();
            wakes.map(|(time, _)| time - now).collect::<Vec<_>>()
        };
        assert_eq!(times(&bench), [2.0, 1.0]);
        bench.send(Event::Left, |ui| ui.redraw_at(now + 9.0, LEFT));
        assert_eq!(times(&bench), [2.0, 1.0], "an event puts nothing off");
    }

    #[test]
    fn the_widget_on_top_is_under_the_pointer() {
        let mut bench = Bench::new(100, 40);
        for (x, expected) in [
            (10.0, [true, false]),
            (35.0, [false, true]),
            (80.0, [false; 2]),
        ] {
            bench.send(Event::Moved(Point::new(x, 20.0)), pair);
            assert_eq!(
                bench.paint(pair).map(|response| response.hovered),
                expected,
                "{x}"
            );
        }
    }

    /// A button that is only there while the pointer is on the widget around it.
    fn nested(ui: &mut Ui) -> [Response; 2] {
        let outer = ui.interact(Id::new("outer"), LEFT);
        let inner = if outer.hovered {
            ui.interact(Id::new("inner"), Rect::new(20.0, 10.0, 15.0, 15.0))
        } else {
            Response::default()
        };
        [outer, inner]
    }

    #[test]
    fn a_widget_stays_hovered_while_a_button_inside_it_is_on_top() {
        let mut bench = Bench::new(100, 40);
        bench.send(Event::Moved(Point::new(25.0, 15.0)), nested);
        let hovered = bench.paint(nested).map(|response| response.hovered);
        assert_eq!(hovered, [true, true]);
        let [outer, inner] = bench.click(25.0, 15.0, nested);
        assert!(inner.clicked && !outer.clicked);
        let hovered = bench.paint(nested).map(|response| response.hovered);
        assert_eq!(hovered, [true, true], "still there after the click");
        bench.send(Event::Moved(Point::new(5.0, 5.0)), nested);
        let hovered = bench.paint(nested).map(|response| response.hovered);
        assert_eq!(hovered, [true, false], "beside the button");
    }

    #[test]
    fn a_click_needs_both_ends_on_the_same_widget() {
        let mut bench = Bench::new(100, 40);
        assert!(bench.click(10.0, 20.0, pair)[0].clicked);
        bench.send(Event::Moved(Point::new(10.0, 20.0)), pair);
        let press = Event::Pressed {
            button: Button::Primary,
            clicks: 2,
            held: Default::default(),
        };
        assert_eq!(bench.send(press, pair)[0].pressed, Some(2));
        let [left, right] = bench.send(Event::Moved(Point::new(60.0, 20.0)), pair);
        assert!(left.held && !right.hovered);
        assert_eq!(left.drag, Some(Point::new(60.0, 20.0)));
        let [left, right] = bench.send(Event::Released(Button::Primary), pair);
        assert!(!left.clicked && !right.clicked);
        assert!(bench.paint(pair)[1].hovered);
    }

    #[test]
    fn only_what_changes_is_painted_again() {
        let mut bench = Bench::new(100, 40);
        bench.send(Event::Moved(Point::new(10.0, 20.0)), pair);
        assert!(!bench.memory.dirty.is_empty());
        bench.paint(pair);
        bench.send(Event::Moved(Point::new(12.0, 20.0)), pair);
        assert!(bench.memory.dirty.is_empty(), "nothing looks different");
        bench.send(Event::Left, pair);
        assert!(bench.memory.dirty.iter().all(|area| area.right() < 50.0));
        assert!(!bench.memory.dirty.is_empty());
    }

    #[test]
    fn what_is_cut_off_cannot_be_clicked() {
        let mut bench = Bench::new(100, 40);
        let page = |ui: &mut Ui| {
            ui.clipped(Rect::new(0.0, 0.0, 20.0, 40.0), |ui| {
                ui.interact(Id::new(1), LEFT).clicked
            })
        };
        assert!(bench.click(10.0, 5.0, page));
        assert!(!bench.click(25.0, 5.0, page));
    }

    #[test]
    fn values_move_from_frame_to_frame() {
        let mut bench = Bench::new(40, 40);
        let id = Id::new("value");
        assert_eq!(
            bench.paint(|ui| ui.ease(id, 1.0, LEFT)),
            1.0,
            "it starts where it should be"
        );
        assert_eq!(bench.send(Event::Left, |ui| ui.ease(id, 3.0, LEFT)), 1.0);
        assert!(!bench.memory.dirty.is_empty(), "an update asks for a frame");
        assert_eq!(bench.paint(|ui| ui.ease(id, 3.0, LEFT)), 1.0);
        assert!(!bench.memory.wakes.is_empty());
        bench.now += 0.05;
        let halfway = bench.paint(|ui| ui.ease(id, 3.0, LEFT));
        assert!(halfway > 1.0 && halfway < 3.0);
        bench.now += 1.0;
        assert_eq!(bench.paint(|ui| ui.ease(id, 3.0, LEFT)), 3.0);
        assert!(bench.memory.wakes.is_empty(), "nothing is left to do");
    }

    #[test]
    fn what_is_no_number_keeps_nobody_busy() {
        let mut bench = Bench::new(40, 40);
        let id = Id::new("value");
        for _ in 0..3 {
            assert_eq!(bench.paint(|ui| ui.ease(id, f32::NAN, LEFT)), 0.0);
            assert!(bench.memory.wakes.is_empty());
        }
    }

    #[test]
    fn tab_goes_from_widget_to_widget() {
        let mut bench = Bench::new(100, 40);
        let page = |ui: &mut Ui| {
            [("a", LEFT), ("b", RIGHT)].map(|(id, area)| {
                let mut response = ui.interact(Id::new(id), area);
                ui.focusable(Id::new(id), area, &mut response);
                response
            })
        };
        let tab = |shift| Event::Key {
            key: Key::Tab,
            held: crate::Modifiers {
                shift,
                ..Default::default()
            },
        };
        let mut focus = |shift| {
            bench.send(tab(shift), page);
            bench.paint(page).map(|response| response.focused)
        };
        assert_eq!(focus(false), [true, false]);
        assert_eq!(focus(false), [false, true]);
        assert_eq!(focus(false), [true, false]);
        assert_eq!(focus(true), [false, true]);
        let enter = Event::Key {
            key: Key::Enter,
            held: Default::default(),
        };
        assert!(bench.send(enter, page)[1].clicked);
        bench.click(10.0, 10.0, page);
        assert!(!bench.paint(page)[1].focused, "clicking ends it");
    }

    #[test]
    fn the_keyboard_lets_go_of_what_is_gone() {
        let mut bench = Bench::new(100, 40);
        let mut send = |key, there: bool| {
            let held = Default::default();
            bench.send(Event::Key { key, held }, |ui| {
                if there {
                    let mut response = ui.interact(Id::new("a"), LEFT);
                    ui.focusable(Id::new("a"), LEFT, &mut response);
                }
            });
            bench.memory.focus.is_some()
        };
        assert!(send(Key::Tab, true));
        assert!(send(Key::Enter, true));
        assert!(!send(Key::Enter, false));
    }
}
