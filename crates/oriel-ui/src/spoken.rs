//! What a screen reader knows about the interface, and what it can do with it.
//!
//! Nothing of this exists until somebody asks. Then a pass of its own, which draws
//! nothing, writes down every widget and every text that it comes along. A widget has a
//! name if it has a tip, if there is text on it, or if it is in something that is
//! [`named`](Ui::named). So whatever is made of the usual widgets is read as well.

use crate::{Event, Id, Response, Ui};
use oriel_draw::Rect;
use std::{collections::HashSet, fmt};

/// How far out of sight things in a list are written down. Whoever reads on there has
/// the list follow.
pub(crate) const FAR: f32 = 600.0;

/// What a part of the interface is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// Things that belong together.
    #[default]
    Group,
    /// The icons that lead to the pages.
    Tabs,
    /// One of them.
    Tab,
    /// One of several things that can be chosen.
    Row,
    Text,
    Heading,
    Button,
    Switch,
    /// A box to tick.
    Box,
    Slider,
    /// A few options side by side.
    Choices,
    /// One of them.
    Choice,
    /// Something that shows what is chosen, and opens a menu with the rest.
    Opener,
    /// A field for text.
    Field {
        /// Whether it can have several lines.
        lines: bool,
        /// Whether it can only be read.
        fixed: bool,
    },
    Menu,
    /// Something in a menu.
    Entry,
    /// The keys for something, which can be changed.
    Keys,
    /// Something that has just happened, and is said once.
    News,
}

impl Kind {
    /// Whether text on it is part of it.
    fn has_words(self) -> bool {
        !matches!(
            self,
            Self::Group | Self::Tabs | Self::Choices | Self::Menu | Self::Text | Self::News
        )
    }

    /// Whether text on it says what it is set to, and not what it is.
    fn has_value(self) -> bool {
        matches!(
            self,
            Self::Switch | Self::Slider | Self::Opener | Self::Keys | Self::Field { .. }
        )
    }
}

/// A number that can be changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Number {
    pub now: f32,
    pub least: f32,
    pub most: f32,
    pub step: f32,
}

impl Number {
    /// A share between 0 and 1 in whole percent.
    pub(crate) fn percent(share: f32) -> Self {
        Self {
            now: (100.0 * share).round(),
            least: 0.0,
            most: 100.0,
            step: 1.0,
        }
    }
}

/// Something that a screen reader can read or use.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub id: Id,
    pub kind: Kind,
    /// What it is part of, which comes before it.
    pub within: Option<Id>,
    pub name: String,
    /// What else there is to say about it.
    pub more: String,
    /// What it is set to, or the text in a field.
    pub value: String,
    pub number: Option<Number>,
    /// Whether it is on, or chosen, if it can be.
    pub on: Option<bool>,
    /// The part of the text in a field that is selected, in bytes. The cursor is at the
    /// second one, which may be before the other.
    pub selected: Option<(usize, usize)>,
    /// Whether the keyboard can go there.
    pub keys: bool,
    /// Whether there is a list of things to do with it.
    pub actions: bool,
    /// Where it can be seen. It has no height if it is out of sight.
    pub area: Rect,
}

/// Everything that a screen reader can read or use, in the order in which that is read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spoken {
    pub parts: Vec<Part>,
    /// What the keyboard acts on.
    pub focus: Option<Id>,
}

impl Spoken {
    /// What a screen reader goes to by itself: what the keyboard acts on, or else the page
    /// as a whole.
    pub fn rests_on(&self) -> Option<Id> {
        let whole = |part: &&Part| {
            let kinds = [Kind::Group, Kind::Menu, Kind::Button];
            part.within.is_none() && kinds.contains(&part.kind)
        };
        let whole = || self.parts.iter().rfind(whole).map(|part| part.id);
        self.focus.or_else(whole)
    }
}

/// A line for each part, for people who look for mistakes.
impl fmt::Display for Spoken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut within: Vec<Id> = Vec::new();
        for part in &self.parts {
            while !within.is_empty() && part.within != within.last().copied() {
                within.pop();
            }
            let kind = match part.kind {
                Kind::Field { fixed: true, .. } => "Text to read".into(),
                Kind::Field { lines: true, .. } => "Field with lines".into(),
                Kind::Field { .. } => "Field".into(),
                kind => format!("{kind:?}"),
            };
            write!(f, "{:1$}{kind} {2:?}", "", 2 * within.len(), part.name)?;
            if !part.value.is_empty() {
                write!(f, " = {:?}", part.value)?;
            }
            if let Some(Number {
                now, least, most, ..
            }) = part.number
            {
                write!(f, " {now} of {least} to {most}")?;
            }
            if !part.more.is_empty() {
                write!(f, " ({})", part.more)?;
            }
            let marks = [
                (part.on == Some(true), "on"),
                (part.on == Some(false), "off"),
                (part.actions, "with actions"),
                (part.area.is_empty(), "out of sight"),
                (self.focus == Some(part.id), "<- keyboard"),
            ];
            for (_, mark) in marks.iter().filter(|(is, _)| *is) {
                write!(f, ", {mark}")?;
            }
            writeln!(f)?;
            within.push(part.id);
        }
        Ok(())
    }
}

/// What a screen reader does with something, for the person.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    /// Do what a click does.
    Press,
    /// Have the keyboard act on it.
    Focus,
    /// Bring it into sight.
    Show,
    /// Open the list of things to do with it.
    Actions,
    /// Set it to a number.
    Set(f32),
    /// Go some steps up, or down below 0.
    Step(f32),
    /// Write this in place of the text in it.
    Write(String),
    /// Select this part of the text, in bytes, with the cursor at the end.
    Select(usize, usize),
}

/// Something that was come along, before it is known what belongs to it.
struct Found {
    part: Part,
    /// What a tip or the like calls it.
    label: Option<String>,
    /// The text on it.
    words: Words,
    /// The name of what it is in, and what else that says.
    named: Option<(String, String)>,
    /// Where it can be seen.
    clip: Rect,
}

/// Texts that belong together: those that matter, and those that can come later.
#[derive(Default)]
struct Words {
    first: Vec<String>,
    later: Vec<String>,
}

impl Words {
    fn add(&mut self, text: &str, later: bool) {
        let to = if later {
            &mut self.later
        } else {
            &mut self.first
        };
        to.push(text.to_owned());
    }
}

/// How texts are taken that are on nothing.
enum Mode {
    /// Each on its own.
    Each,
    /// As one, together with others since so many things were found.
    Together(usize, Words),
    /// Not at all.
    Silent,
}

/// What a pass has written down so far.
pub(crate) struct Listing {
    found: Vec<Found>,
    within: Vec<Id>,
    /// The name of what comes now.
    named: Option<(String, String)>,
    /// The last thing with an id of its own, and how many texts came since then.
    after: (Id, usize),
    mode: Mode,
    /// Whether what comes now can be said later.
    later: bool,
    /// What the keyboard acts on in a menu.
    pub at: Option<Id>,
    /// What Enter opens while somebody writes in a field.
    leads: Option<Id>,
}

impl Default for Listing {
    fn default() -> Self {
        Self {
            found: Vec::new(),
            within: Vec::new(),
            named: None,
            after: (Id::default(), 0),
            mode: Mode::Each,
            later: false,
            at: None,
            leads: None,
        }
    }
}

impl Listing {
    fn add(&mut self, part: Part, clip: Rect) {
        self.after = (part.id, 0);
        let within = self.within.last().copied();
        self.found.push(Found {
            part: Part { within, ..part },
            label: None,
            words: Words::default(),
            named: self.named.clone(),
            clip,
        });
    }

    fn find(&mut self, id: Id) -> Option<&mut Found> {
        self.found.iter_mut().rfind(|found| found.part.id == id)
    }

    fn text(&mut self, text: &str, area: Rect, clip: Rect) {
        let text = text.trim();
        if text.is_empty() || matches!(self.mode, Mode::Silent) {
            return;
        }
        let middle = area.center();
        let on = |found: &&mut Found| {
            // What is out of sight in a list can be behind something else.
            let alike = clip.contains(middle) == found.clip.contains(middle);
            alike && found.part.kind.has_words() && found.part.area.contains(middle)
        };
        let from = match self.mode {
            Mode::Together(from, _) => from,
            _ => 0,
        };
        if let Some(found) = self.found[from..].iter_mut().rev().find(on) {
            found.words.add(text, self.later);
        } else if let Mode::Together(_, words) = &mut self.mode {
            words.add(text, self.later);
        } else {
            // Whatever is named says that itself.
            let named = self.named.as_ref();
            if named.is_none_or(|(name, more)| text != name && text != more) {
                self.alone(text, area, clip, Kind::Text);
            }
        }
    }

    /// Writes down a text that is on nothing else.
    fn alone(&mut self, text: &str, area: Rect, clip: Rect, kind: Kind) {
        let (after, count) = self.after;
        let id = match kind {
            // There is only one at a time.
            Kind::News => Id::new("news"),
            _ => after.part(("text", count)),
        };
        let part = Part {
            id,
            kind,
            name: text.to_owned(),
            area,
            ..Part::default()
        };
        self.add(part, clip);
        self.after = (after, count + 1);
    }

    /// Everything, once it is known what belongs together.
    pub fn finish(self, focus: Option<Id>) -> Spoken {
        let mut known = HashSet::new();
        let mut parts: Vec<Part> = self.found.into_iter().map(Found::finish).collect();
        for part in &mut parts {
            while !known.insert(part.id) {
                part.id = part.id.part("again");
            }
        }
        let focus = self.at.or(focus).filter(|id| known.contains(id));
        let find = |id| parts.iter().find(|part| part.id == id);
        let writes = focus
            .and_then(find)
            .is_some_and(|part| matches!(part.kind, Kind::Field { .. }));
        let leads = self.leads.filter(|_| writes).and_then(find);
        let said = leads.map(|part| Part {
            id: Id::new("what leads"),
            kind: Kind::News,
            name: match part.more.as_str() {
                "" => part.name.clone(),
                more => format!("{}, {more}", part.name),
            },
            area: part.area,
            ..Part::default()
        });
        parts.extend(said);
        Spoken { parts, focus }
    }
}

impl Found {
    fn finish(self) -> Part {
        let Self {
            mut part,
            label,
            mut words,
            named,
            clip,
        } = self;
        let (named, help) = named.unwrap_or_default();
        if let Some(label) = label {
            part.name = label;
        }
        if part.kind.has_value() {
            if !named.is_empty() {
                part.name.clone_from(&named);
            }
            if part.value.is_empty() && !matches!(part.kind, Kind::Field { .. }) {
                part.value = std::mem::take(&mut words.first).join(", ");
            }
            words.first.retain(|word| *word != part.value);
        } else if part.name.is_empty() && !words.first.is_empty() {
            part.name = std::mem::take(&mut words.first).join(", ");
        } else if part.name.is_empty() {
            part.name.clone_from(&named);
        }
        if part.more.is_empty() {
            // What is on it, or else what it is about.
            let words = words.first.into_iter().chain(words.later);
            let words: Vec<String> = words.filter(|word| !part.name.contains(word)).collect();
            part.more = match words.join(", ") {
                words if !words.is_empty() => words,
                _ if !part.name.contains(&named) => named,
                _ => help,
            };
        }
        let seen = clip.intersect(part.area);
        part.area = if seen.is_empty() {
            let y = part.area.y.clamp(clip.y, clip.bottom().max(clip.y));
            Rect {
                y,
                h: 0.0,
                ..part.area
            }
        } else {
            seen
        };
        part
    }
}

impl Ui<'_> {
    /// Whether this pass writes down what is there for a screen reader.
    pub(crate) fn describes(&self) -> bool {
        self.listing.is_some()
    }

    /// Writes down something that has an id.
    pub(crate) fn describe(&mut self, id: Id, kind: Kind, area: Rect) {
        let clip = self.clip;
        // What is behind a menu is not there for anybody.
        if let Some(listing) = self.listing.as_mut().filter(|_| !self.covered) {
            let part = Part {
                id,
                kind,
                area,
                ..Part::default()
            };
            listing.add(part, clip);
        }
    }

    /// Says more about something that was written down.
    pub(crate) fn about(&mut self, id: Id, say: impl FnOnce(&mut Part)) {
        if let Some(listing) = &mut self.listing
            && let Some(found) = listing.find(id)
        {
            say(&mut found.part);
        }
    }

    /// Says what a widget is called for a screen reader, if nothing on it does.
    pub fn label(&mut self, response: &Response, text: &str) {
        if let Some(listing) = &mut self.listing
            && let Some(found) = response.id.and_then(|id| listing.find(id))
        {
            found.label = Some(text.to_owned());
        }
    }

    /// Says that a widget is a row of a list, and whether it is the chosen one.
    pub fn row(&mut self, response: &Response, chosen: bool) {
        if let Some(id) = response.id {
            self.about(id, |part| (part.kind, part.on) = (Kind::Row, Some(chosen)));
        }
    }

    /// Says that a widget can be on or off, and which of them it is.
    pub fn on_or_off(&mut self, response: &Response, on: bool) {
        if let Some(id) = response.id {
            self.about(id, |part| part.on = Some(on));
        }
    }

    /// Says that Enter opens this while somebody writes in a field.
    pub fn leads(&mut self, response: &Response) {
        if let Some(listing) = &mut self.listing {
            listing.leads = response.id;
        }
    }

    pub(crate) fn describe_text(&mut self, text: &str, area: Rect) {
        let clip = self.clip;
        if let Some(listing) = self.listing.as_mut().filter(|_| !self.covered) {
            listing.text(text, area, clip);
        }
    }

    /// Writes down a text that is more than others.
    pub(crate) fn describe_alone(&mut self, text: &str, area: Rect, kind: Kind) {
        let clip = self.clip;
        if let Some(listing) = self.listing.as_mut().filter(|_| !self.covered) {
            listing.alone(text, area, clip, kind);
        }
    }

    /// Runs `content`, in which widgets without a name of their own have this one. `more`
    /// is what else there is to say about them.
    pub fn named<R>(&mut self, name: &str, more: &str, content: impl FnOnce(&mut Self) -> R) -> R {
        let Some(listing) = &mut self.listing else {
            return content(self);
        };
        let from = listing.found.len();
        let before = listing.named.replace((name.to_owned(), more.to_owned()));
        let result = content(self);
        if let Some(listing) = &mut self.listing {
            listing.named = before;
            give_value(&mut listing.found, from);
        }
        result
    }

    /// Runs `content`, everything in which belongs together.
    pub fn group<R>(
        &mut self,
        id: Id,
        kind: Kind,
        name: &str,
        area: Rect,
        content: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let named = self.enter(id, kind, name, area);
        let result = content(self);
        self.leave(named);
        result
    }

    /// Begins with things that belong together. Hand what it returns to
    /// [`leave`](Self::leave) after the last of them.
    pub(crate) fn enter(&mut self, id: Id, kind: Kind, name: &str, area: Rect) -> Entered {
        if !self.describes() || self.covered {
            return Entered(None);
        }
        self.describe(id, kind, area);
        self.about(id, |part| part.name = name.to_owned());
        let listing = self.listing.as_mut();
        // The name of what it is in is its own, and not that of everything in it.
        Entered(listing.map(|listing| {
            listing.within.push(id);
            listing.named.take()
        }))
    }

    pub(crate) fn leave(&mut self, entered: Entered) {
        if let (Some(listing), Some(named)) = (&mut self.listing, entered.0) {
            listing.within.pop();
            listing.named = named;
        }
    }

    /// Runs `content`, no text in which is read.
    pub fn silent<R>(&mut self, content: impl FnOnce(&mut Self) -> R) -> R {
        self.with_mode(Mode::Silent, content).0
    }

    /// Runs `content`, in place of which a screen reader says these words.
    pub fn says<R>(
        &mut self,
        area: Rect,
        words: impl FnOnce() -> String,
        content: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let result = self.silent(content);
        if self.describes() {
            self.describe_text(&words(), area);
        }
        result
    }

    /// Runs `content`, all texts of which are read as one.
    pub fn together<R>(&mut self, area: Rect, content: impl FnOnce(&mut Self) -> R) -> R {
        self.together_as(Kind::Text, area, content)
    }

    pub(crate) fn together_as<R>(
        &mut self,
        kind: Kind,
        area: Rect,
        content: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let from = self.found();
        let mode = Mode::Together(from, Words::default());
        let (result, mode) = self.with_mode(mode, content);
        if let Some(Mode::Together(_, words)) = mode {
            let words = [words.first, words.later].concat().join(", ");
            let before = self.found();
            match kind {
                _ if words.is_empty() => {}
                Kind::Text => self.describe_text(&words, area),
                kind => self.describe_alone(&words, area, kind),
            }
            // It comes before what is on it.
            let is_new = self.found() > before;
            if let Some(listing) = self.listing.as_mut().filter(|_| is_new) {
                listing.found[from..].rotate_right(1);
            }
        }
        result
    }

    /// Runs `content`, which shows one thing and what can be done with it.
    pub fn thing<R>(&mut self, name: &str, area: Rect, content: impl FnOnce(&mut Self) -> R) -> R {
        self.named(name, "", |ui| ui.together(area, content))
    }

    /// Runs `content`, the texts in which can be read after the others that belong to the
    /// same thing.
    pub fn later<R>(&mut self, content: impl FnOnce(&mut Self) -> R) -> R {
        let set = |ui: &mut Self, later| {
            let listing = ui.listing.as_mut();
            listing.is_some_and(|listing| std::mem::replace(&mut listing.later, later))
        };
        let before = set(self, true);
        let result = content(self);
        set(self, before);
        result
    }

    /// Runs `content` with texts taken in some way. Returns what became of that.
    fn with_mode<R>(
        &mut self,
        mode: Mode,
        content: impl FnOnce(&mut Self) -> R,
    ) -> (R, Option<Mode>) {
        let Some(listing) = &mut self.listing else {
            return (content(self), None);
        };
        let before = std::mem::replace(&mut listing.mode, mode);
        let result = content(self);
        let listing = self.listing.as_mut();
        let mode = listing.map(|listing| std::mem::replace(&mut listing.mode, before));
        (result, mode)
    }

    /// How much was written down so far.
    fn found(&self) -> usize {
        self.listing
            .as_ref()
            .map_or(0, |listing| listing.found.len())
    }

    /// Says that something is a slider. Returns where a screen reader wants it to be.
    pub(crate) fn slides(&mut self, id: Id, number: Number) -> Option<f32> {
        self.about(id, |part| {
            (part.kind, part.number) = (Kind::Slider, Some(number));
        });
        let Number {
            now,
            least,
            most,
            step,
        } = number;
        let to = self.wished(id, |wish| match wish {
            Wish::Set(to) => Some(*to),
            Wish::Step(by) => Some(now + by * step),
            _ => None,
        })?;
        Some(to.max(least).min(most))
    }

    /// What a screen reader wants to do with a widget, if `take` can do that.
    pub(crate) fn wished<T>(&mut self, id: Id, take: impl FnOnce(&Wish) -> Option<T>) -> Option<T> {
        let taken = match &self.event {
            Some(Event::Wished(wanted, wish)) if *wanted == id => take(wish),
            _ => None,
        };
        if taken.is_some() {
            self.event = None;
        }
        taken
    }

    /// Whether a screen reader wants to press a widget.
    pub(crate) fn wants_press(&mut self, id: Id) -> bool {
        let press = |wish: &Wish| (*wish == Wish::Press).then_some(());
        self.wished(id, press).is_some()
    }
}

/// What was going on before things that belong together.
#[must_use]
pub(crate) struct Entered(Option<Option<(String, String)>>);

/// The number that is written beside a slider is what the slider says.
fn give_value(found: &mut Vec<Found>, from: usize) {
    let slides = |found: &&mut Found| found.part.kind == Kind::Slider;
    if !found[from..].iter_mut().any(|found| slides(&found)) {
        return;
    }
    let texts = found.extract_if(from.., |found| found.part.kind == Kind::Text);
    let words: Vec<String> = texts.map(|text| text.part.name).collect();
    if let Some(slider) = found[from..].iter_mut().find(slides) {
        slider.words.first.extend(words);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{bench::Bench, widgets::Field};
    use oriel_draw::{Icon, TextStyle};

    const AREA: Rect = Rect::new(0.0, 0.0, 200.0, 30.0);

    /// The place of a line of a page.
    fn line(index: usize) -> Rect {
        AREA.shifted(0.0, 40.0 * index as f32)
    }

    fn style(ui: &Ui) -> TextStyle {
        ui.look.text(12.0)
    }

    /// What is written down about a page, a line for each part.
    fn lines(bench: &mut Bench, page: impl FnOnce(&mut Ui)) -> Vec<String> {
        let spoken = bench.describe(page).to_string();
        spoken.lines().map(str::to_owned).collect()
    }

    #[test]
    fn widgets_are_called_what_is_on_them_or_around_them() {
        let page = |ui: &mut Ui| {
            let style = style(ui);
            ui.button("go", line(0), "Go", crate::widgets::Tone::Plain);
            let response = ui.icon_button("close", line(1), Icon::X, 12.0, false);
            ui.tip(&response, line(1), "Close");
            ui.named("Sound", "Play a sound.", |ui| {
                ui.text(line(2), "Sound", &style);
                ui.switch("sound", line(2), true);
            });
            ui.named("Volume", "", |ui| {
                ui.text(line(3), "45%", &style);
                ui.slider("volume", line(3), 45.0, 0.0..=100.0, 5.0);
            });
            ui.named("Sides", "", |ui| {
                ui.segments("sides", line(4), &["Left", "Right"], 1)
            });
            ui.text(line(5), "That is all.", &style);
        };
        let expected = [
            "Button \"Go\"",
            "Button \"Close\"",
            "Switch \"Sound\" (Play a sound.), on",
            "Slider \"Volume\" = \"45%\" 45 of 0 to 100",
            "Choices \"Sides\"",
            "  Choice \"Left\", off",
            "  Choice \"Right\", on",
            "Text \"That is all.\"",
        ];
        assert_eq!(lines(&mut Bench::new(200, 300), page), expected);
    }

    #[test]
    fn what_is_scrolled_under_something_is_not_on_it() {
        let mut bench = Bench::new(100, 60);
        let found = lines(&mut bench, |ui| {
            let (top, list) = (Rect::new(0.0, 0.0, 100.0, 20.0), line(1));
            ui.button("top", top, "Top", crate::widgets::Tone::Plain);
            let style = style(ui);
            ui.clipped(list, |ui| ui.text(top, "Under it", &style));
        });
        assert_eq!(found, ["Button \"Top\"", "Text \"Under it\", out of sight"]);
    }

    #[test]
    fn nothing_is_written_down_for_nobody() {
        let mut bench = Bench::new(200, 40);
        let page = |ui: &mut Ui| {
            let style = style(ui);
            assert!(!ui.describes());
            ui.says(
                AREA,
                || unreachable!("nobody listens"),
                |ui| {
                    ui.text(AREA, "Go", &style);
                },
            );
        };
        bench.paint(page);
        bench.send(Event::Left, page);
        assert!(bench.memory.spoken.is_none());
    }

    #[test]
    fn texts_can_be_one() {
        let page = |ui: &mut Ui| {
            let style = style(ui);
            ui.thing("Tea", line(0), |ui| {
                ui.later(|ui| ui.text(line(0), "until 14:35", &style));
                ui.text(line(0), "Tea", &style);
                ui.button("stop", line(1), "Stop", crate::widgets::Tone::Plain);
            });
            ui.silent(|ui| ui.text(line(2), "T", &style));
            ui.says(
                line(2),
                || "2 files".into(),
                |ui| {
                    ui.text(line(2), "2", &style);
                },
            );
        };
        let expected = [
            "Text \"Tea, until 14:35\"",
            "Button \"Stop\" (Tea)",
            "Text \"2 files\"",
        ];
        assert_eq!(lines(&mut Bench::new(200, 300), page), expected);
    }

    #[test]
    fn what_leads_is_said_to_somebody_who_writes() {
        let mut bench = Bench::new(200, 300);
        let page = |ui: &mut Ui| {
            let style = style(ui);
            ui.field("search", line(0), "ca", Field::default());
            let response = ui.tile(Id::new("row"), line(1), 8.0);
            ui.row(&response, true);
            ui.leads(&response);
            ui.text(line(1), "Calendar", &style);
        };
        assert_eq!(lines(&mut bench, page).len(), 2);
        bench.send(Event::Wished(Id::new("search"), Wish::Focus), page);
        bench.settle(page);
        let expected = [
            "Field \"\" = \"ca\", <- keyboard",
            "Row \"Calendar\", on",
            "News \"Calendar\"",
        ];
        assert_eq!(lines(&mut bench, page), expected);
    }

    #[test]
    fn everything_has_its_own_id() {
        let page = |ui: &mut Ui| {
            for index in 0..3 {
                ui.button("same", line(index), "Go", crate::widgets::Tone::Plain);
            }
        };
        let spoken = Bench::new(200, 300).describe(page);
        let ids: HashSet<Id> = spoken.parts.iter().map(|part| part.id).collect();
        assert_eq!(ids.len(), 3);
    }

    #[test]
    fn a_wish_does_what_a_click_does() {
        let mut bench = Bench::new(200, 300);
        let page = |ui: &mut Ui| {
            let go = ui.button("go", line(0), "Go", crate::widgets::Tone::Plain);
            (go, ui.switch("on", line(1), false))
        };
        let wish = |id, wish| Event::Wished(Id::new(id), wish);
        assert_eq!(bench.send(wish("go", Wish::Press), page), (true, None));
        assert_eq!(
            bench.send(wish("on", Wish::Press), page),
            (false, Some(true))
        );
        assert_eq!(bench.send(wish("gone", Wish::Press), page), (false, None));
        assert_eq!(bench.send(wish("on", Wish::Focus), page), (false, None));
        assert_eq!(bench.memory.focus, Some(Id::new("on")));
    }

    #[test]
    fn sliders_go_where_a_screen_reader_wants_them() {
        let mut bench = Bench::new(200, 40);
        let mut after = |wish| {
            let event = Event::Wished(Id::new("size"), wish);
            bench.send(event, |ui| ui.slider("size", AREA, 40.0, 0.0..=100.0, 5.0))
        };
        assert_eq!(after(Wish::Set(72.0)), Some(70.0), "it has steps");
        assert_eq!(after(Wish::Set(1000.0)), Some(100.0));
        assert_eq!(after(Wish::Step(-1.0)), Some(35.0));
        assert_eq!(after(Wish::Press), None);
    }

    #[test]
    fn a_screen_reader_writes_and_selects() {
        let mut bench = Bench::new(200, 40);
        let id = Id::new("name");
        let page = |ui: &mut Ui| ui.field("name", AREA, "Tea time", Field::default()).text;
        let written = bench.send(Event::Wished(id, Wish::Write("Soup".into())), page);
        assert_eq!(written.as_deref(), Some("Soup"));
        assert_eq!(bench.memory.focus, Some(id));
        bench.send(Event::Wished(id, Wish::Select(8, 4)), page);
        let part = &bench.describe(|ui| drop(page(ui))).parts[0];
        assert_eq!(
            (part.value.as_str(), part.selected),
            ("Tea time", Some((8, 4)))
        );
    }

    #[test]
    fn a_list_goes_on_out_of_sight() {
        let mut bench = Bench::new(200, 60);
        let page = |ui: &mut Ui| {
            ui.scroll(
                "list",
                Rect::new(0.0, 0.0, 200.0, 60.0),
                400.0,
                |ui, full| {
                    for (index, row) in full.rows(10, 0.0).enumerate() {
                        if ui.sees(row) {
                            ui.button(("row", index), row, "Go", crate::widgets::Tone::Plain);
                        }
                    }
                },
            );
        };
        let spoken = bench.describe(page);
        let seen = |part: &&Part| !part.area.is_empty();
        assert_eq!(spoken.parts.len(), 10);
        assert_eq!(spoken.parts.iter().filter(seen).count(), 2);
        // Going there brings it into sight.
        let id = spoken.parts[8].id;
        bench.send(Event::Wished(id, Wish::Focus), page);
        bench.settle(page);
        bench.paint(page);
        bench.now += 2.0;
        bench.paint(page);
        let spoken = bench.describe(page);
        assert_eq!(spoken.focus, Some(id));
        assert!(!spoken.parts[8].area.is_empty());
    }

    #[test]
    fn a_menu_is_all_there_is_while_it_is_open() {
        let (mut bench, mut picked) = (Bench::new(200, 300), None);
        let mut page = |ui: &mut Ui| {
            let window = Rect::new(0.0, 0.0, 200.0, 300.0);
            picked = ui.menu("menu", line(0), &["One", "Two"], 0).or(picked);
            ui.overlays(window);
        };
        let id = Id::new("menu");
        let opener = "Opener \"\" = \"One\"";
        assert_eq!(lines(&mut bench, &mut page), [opener]);
        bench.send(Event::Wished(id, Wish::Press), &mut page);
        bench.paint(&mut page);
        let spoken = bench.describe(&mut page);
        let text = spoken.to_string();
        let expected = [
            "Menu \"Menu\"",
            "  Entry \"One\", on, <- keyboard",
            "  Entry \"Two\", off",
        ];
        assert_eq!(text.lines().collect::<Vec<_>>(), expected);
        let two = spoken.parts[2].id;
        bench.send(Event::Wished(two, Wish::Press), &mut page);
        bench.paint(&mut page);
        assert_eq!(picked, Some(1));
    }
}
