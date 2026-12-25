//! The interface in the words of AT-SPI, which screen readers on Linux speak.
//!
//! The program has one window, and the parts of the interface are in it. Each of them has
//! a path on the bus that ends in its number.

use oriel_draw::{Point, Rect};
use oriel_ui::{
    Id,
    spoken::{Kind, Part, Spoken, Wish},
};
use std::collections::{HashMap, HashSet};
use zbus::{Message, ObjectPath, OwnedObjectPath, Structure, Variant, message::Body};

/// Where the program is, and with a number in place of the last word, its parts.
pub(super) const ROOT: &str = "/org/a11y/atspi/accessible/root";
const WINDOW: &str = "/org/a11y/atspi/accessible/window";
const PARTS: &str = "/org/a11y/atspi/accessible/";
/// Who could tell everything at once.
const CACHE: &str = "/org/a11y/atspi/cache";
/// What stands for nothing.
const NULL: &str = "/org/a11y/atspi/null";

pub(super) const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const APPLICATION: &str = "org.a11y.atspi.Application";
const COMPONENT: &str = "org.a11y.atspi.Component";
const ACTION: &str = "org.a11y.atspi.Action";
const VALUE: &str = "org.a11y.atspi.Value";
const TEXT: &str = "org.a11y.atspi.Text";
const EDITABLE: &str = "org.a11y.atspi.EditableText";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const PEER: &str = "org.freedesktop.DBus.Peer";

/// News about something in the window.
const OBJECT: &str = "org.a11y.atspi.Event.Object";

type Value = Variant<'static>;
type Place = (String, OwnedObjectPath);
/// Something with the program it is in, what is around it, where it is in that, how many
/// parts it has, its interfaces, name, role, description and states.
type Item = (
    Place,
    Place,
    Place,
    i32,
    i32,
    Vec<String>,
    String,
    u32,
    String,
    Vec<u32>,
);

/// Whether somebody wants to know what is in the window. Whoever keeps all programs
/// together also says something to each of them.
pub(super) fn is_question(message: &Message) -> bool {
    let header = message.header();
    let interface = header.interface().map(|interface| interface.as_str());
    let path = header.path().map(|path| path.as_str());
    match interface {
        Some(PROPERTIES) => path != Some(ROOT),
        Some(interface) => interface.starts_with("org.a11y.atspi.") && interface != APPLICATION,
        None => false,
    }
}

/// What a screen reader is told about how something is. The numbers are those of AT-SPI.
#[derive(Clone, Copy)]
enum State {
    Active = 1,
    Checked = 4,
    Editable = 7,
    Enabled = 8,
    Focusable = 11,
    Focused = 12,
    Horizontal = 14,
    MultiLine = 17,
    Pressed = 20,
    Selectable = 22,
    Selected = 23,
    Sensitive = 24,
    Showing = 25,
    SingleLine = 26,
    Visible = 30,
    SelectableText = 38,
    Checkable = 41,
    HasPopup = 42,
    ReadOnly = 43,
}

/// What was read out, and where the window was then.
#[derive(Clone, Debug, Default)]
pub(crate) struct Page {
    pub spoken: Spoken,
    /// The top left of the window, in logical units from that of the display.
    pub from: Point,
    /// Pixels in one logical unit, if places are told in pixels.
    pub scale: f32,
    /// The top left of the display among all of them, if that is known.
    pub corner: (i32, i32),
    /// Whether the window has the keyboard.
    pub has_keys: bool,
}

/// Something that has a path.
#[derive(Clone, Copy)]
enum Thing<'a> {
    Program,
    Window,
    Part(&'a Part),
}

/// What comes back to a screen reader.
#[derive(Debug, PartialEq)]
pub(super) enum Answer {
    Said(Vec<Value>),
    /// The person wants something, and it is on its way.
    Wished(Id, Wish),
    /// There is no such thing, or nothing like that can be asked of it.
    Unknown,
}

/// Something that screen readers hear about.
#[derive(Debug, PartialEq)]
pub(super) struct Change {
    pub path: String,
    pub interface: &'static str,
    pub member: &'static str,
    pub detail: &'static str,
    pub one: i32,
    pub two: i32,
    pub any: Value,
}

fn said(value: impl Into<Value>) -> Answer {
    Answer::Said(vec![value.into()])
}

fn path(id: Id) -> String {
    format!("{PARTS}{}", id.number())
}

/// Something on the bus, by the name of the program there.
fn place(name: &str, path: &str) -> Place {
    let path = ObjectPath::try_from(path.to_owned()).expect("numbers and words are fine");
    (name.to_owned(), path.into())
}

/// The first of these characters that is different, and how many are the same at the end.
fn differ(before: &[char], after: &[char]) -> (usize, usize) {
    let same = |(one, other): &(&char, &char)| one == other;
    let start = before.iter().zip(after).take_while(same).count();
    let (before, after) = (before[start..].iter().rev(), after[start..].iter().rev());
    (start, before.zip(after).take_while(same).count())
}

impl Page {
    fn find(&self, path: &str) -> Option<Thing<'_>> {
        match path {
            ROOT => return Some(Thing::Program),
            WINDOW => return self.is_seen().then_some(Thing::Window),
            _ => {}
        }
        let id = Id::from_number(path.strip_prefix(PARTS)?.parse().ok()?);
        self.part(id).map(Thing::Part)
    }

    /// Whether there is a window. The panel may be hidden.
    fn is_seen(&self) -> bool {
        !self.spoken.parts.is_empty()
    }

    fn part(&self, id: Id) -> Option<&Part> {
        self.spoken.parts.iter().find(|part| part.id == id)
    }

    /// What the keyboard acts on.
    fn focus(&self) -> Option<Id> {
        self.spoken.rests_on().filter(|_| self.has_keys)
    }

    /// The parts that are right in another one, or in nothing but the window.
    fn within(&self, id: Option<Id>) -> impl Iterator<Item = &Part> {
        let parts = self.spoken.parts.iter();
        parts.filter(move |part| part.within == id)
    }

    fn children(&self, thing: Thing) -> Vec<String> {
        let id = match thing {
            Thing::Program if self.is_seen() => return vec![WINDOW.into()],
            Thing::Program => return Vec::new(),
            Thing::Window => None,
            Thing::Part(part) => Some(part.id),
        };
        self.within(id).map(|part| path(part.id)).collect()
    }

    /// Where something is, by a way to count: from the corner of all displays, from that of
    /// the window, or from that of what it is in.
    fn area(&self, thing: Thing, from: u32) -> (i32, i32, i32, i32) {
        let pixels = |length: f32| (length * self.scale).round() as i32;
        let area = match thing {
            Thing::Part(part) => part.area,
            _ => self.bounds(),
        };
        let start = match (from, thing) {
            (0, _) => Point::default(),
            (2, Thing::Part(Part { within, .. })) => {
                let around = within.and_then(|id| self.part(id));
                let around = around.map_or(self.bounds(), |part| part.area);
                Point::new(around.x, around.y)
            }
            _ => self.from,
        };
        let corner = if from == 0 { self.corner } else { (0, 0) };
        (
            corner.0 + pixels(area.x - start.x),
            corner.1 + pixels(area.y - start.y),
            pixels(area.w),
            pixels(area.h),
        )
    }

    /// Everything that can be seen, in logical units.
    fn bounds(&self) -> Rect {
        let parts = self.spoken.parts.iter();
        let ends = parts.map(|part| (part.area.right(), part.area.bottom()));
        let most = |one: (f32, f32), other: (f32, f32)| (one.0.max(other.0), one.1.max(other.1));
        let (right, bottom) = ends.fold((self.from.x, self.from.y), most);
        let Point { x, y } = self.from;
        Rect::new(x, y, right - x, bottom - y)
    }

    /// What is at a point, and the innermost of that.
    fn at(&self, x: i32, y: i32, from: u32) -> Option<&Part> {
        let mut parts = self.spoken.parts.iter().rev();
        parts.find(|part| holds(self.area(Thing::Part(part), from), x, y))
    }

    /// Answers a question. `name` is what this program is called on the bus.
    pub(super) fn answer(
        &self,
        name: &str,
        path: &str,
        (interface, member): (&str, &str),
        body: &Body,
    ) -> Answer {
        if (interface, member) == (PEER, "Ping") {
            // Whoever does not answer this is taken for a program that hangs.
            return Answer::Said(Vec::new());
        }
        if (path, member) == (CACHE, "GetItems") {
            // Without any, everything is asked for once it matters.
            return said(Vec::<Item>::new());
        }
        let Some(thing) = self.find(path) else {
            return Answer::Unknown;
        };
        let answer = match (interface, thing) {
            (PROPERTIES, _) => self.property(name, thing, member, body),
            (ACCESSIBLE, _) => self.accessible(name, thing, member, body),
            (COMPONENT, _) => self.component(name, thing, member, body),
            (APPLICATION, Thing::Program) if member == "GetLocale" => Some(said("")),
            (ACTION, Thing::Part(part)) => action(part, member, body),
            (TEXT, Thing::Part(part)) => self.text(part, member, body),
            (EDITABLE, Thing::Part(part)) => edit(part, member, body),
            _ => None,
        };
        answer.unwrap_or(Answer::Unknown)
    }

    fn property(&self, name: &str, thing: Thing, member: &str, body: &Body) -> Option<Answer> {
        match member {
            "Get" => {
                let (interface, wanted): (&str, &str) = body.deserialize().ok()?;
                let all = self.properties(name, thing, interface);
                let (_, value) = all.into_iter().find(|(name, _)| *name == wanted)?;
                Some(said(Variant::Variant(value.into())))
            }
            "GetAll" => {
                let interface: &str = body.deserialize().ok()?;
                let all = self.properties(name, thing, interface).into_iter();
                let all = all.map(|(name, value)| (name.to_owned(), value));
                Some(said(all.collect::<HashMap<String, Value>>()))
            }
            "Set" => {
                let (interface, name, value): (&str, &str, Variant) = body.deserialize().ok()?;
                match (interface, name, thing, value) {
                    (VALUE, "CurrentValue", Thing::Part(part), Variant::F64(to)) => {
                        part.number?;
                        Some(Answer::Wished(part.id, Wish::Set(to as f32)))
                    }
                    // Whoever keeps all programs together gives each a number.
                    (APPLICATION, "Id", Thing::Program, _) => Some(Answer::Said(Vec::new())),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn properties(&self, name: &str, thing: Thing, interface: &str) -> Vec<(&'static str, Value)> {
        match (interface, thing) {
            (ACCESSIBLE, _) => {
                let around = match thing {
                    // The registry is above all programs.
                    Thing::Program => place("org.a11y.atspi.Registry", ROOT),
                    Thing::Window => place(name, ROOT),
                    Thing::Part(part) => place(name, &part.within.map_or(WINDOW.to_owned(), path)),
                };
                let (name, more) = match thing {
                    Thing::Part(part) => (called(part), part.more.clone()),
                    _ => ("Oriel".to_owned(), String::new()),
                };
                vec![
                    ("Name", name.into()),
                    ("Description", more.into()),
                    ("Parent", around.into()),
                    ("ChildCount", (self.children(thing).len() as i32).into()),
                    ("Locale", "".into()),
                    ("AccessibleId", "".into()),
                    ("HelpText", "".into()),
                ]
            }
            (APPLICATION, Thing::Program) => vec![
                ("ToolkitName", "Oriel".into()),
                ("Version", env!("CARGO_PKG_VERSION").into()),
                ("ToolkitVersion", env!("CARGO_PKG_VERSION").into()),
                ("AtspiVersion", "2.1".into()),
                ("InterfaceVersion", 1u32.into()),
                ("Id", 0i32.into()),
            ],
            (ACTION, Thing::Part(part)) => {
                vec![("NActions", (actions(part).len() as i32).into())]
            }
            (VALUE, Thing::Part(part)) => part.number.map_or_else(Vec::new, |number| {
                vec![
                    ("MinimumValue", f64::from(number.least).into()),
                    ("MaximumValue", f64::from(number.most).into()),
                    ("MinimumIncrement", f64::from(number.step).into()),
                    ("CurrentValue", f64::from(number.now).into()),
                    ("Text", part.value.clone().into()),
                ]
            }),
            (TEXT, Thing::Part(part)) if is_field(part) => {
                let count = part.value.chars().count() as i32;
                let (_, cursor) = selected(part);
                vec![
                    ("CharacterCount", count.into()),
                    ("CaretOffset", cursor.into()),
                ]
            }
            _ => Vec::new(),
        }
    }

    fn accessible(&self, name: &str, thing: Thing, member: &str, body: &Body) -> Option<Answer> {
        let children = || self.children(thing);
        Some(match member {
            "GetChildAtIndex" => {
                let index: i32 = body.deserialize().ok()?;
                let children = children();
                let child = usize::try_from(index).ok().and_then(|at| children.get(at));
                said(child.map_or_else(|| place("", NULL), |path| place(name, path)))
            }
            "GetChildren" => {
                let children = children();
                let places: Vec<_> = children.iter().map(|path| place(name, path)).collect();
                said(places)
            }
            "GetIndexInParent" => said(match thing {
                Thing::Program => -1,
                Thing::Window => 0,
                Thing::Part(part) => {
                    let mut all = self.within(part.within);
                    all.position(|other| other.id == part.id)? as i32
                }
            }),
            "GetRelationSet" => said(Vec::<(u32, Vec<Place>)>::new()),
            "GetRole" => said(role(thing).0),
            "GetRoleName" | "GetLocalizedRoleName" => said(role(thing).1),
            "GetState" => {
                let bits = self.states(thing);
                said(vec![bits as u32, (bits >> 32) as u32])
            }
            "GetAttributes" => said(attributes(thing)),
            "GetApplication" => said(place(name, ROOT)),
            "GetInterfaces" => {
                let all = interfaces(thing).into_iter().map(str::to_owned);
                said(all.collect::<Vec<String>>())
            }
            _ => return None,
        })
    }

    fn component(&self, name: &str, thing: Thing, member: &str, body: &Body) -> Option<Answer> {
        Some(match member {
            "GetExtents" => said(Structure::from(self.area(thing, body.deserialize().ok()?))),
            "GetPosition" => {
                let (x, y, _, _) = self.area(thing, body.deserialize().ok()?);
                Answer::Said(vec![x.into(), y.into()])
            }
            "GetSize" => {
                let (_, _, width, height) = self.area(thing, 1);
                Answer::Said(vec![width.into(), height.into()])
            }
            "Contains" => {
                let (x, y, from) = body.deserialize().ok()?;
                said(holds(self.area(thing, from), x, y))
            }
            "GetAccessibleAtPoint" => {
                let (x, y, from) = body.deserialize().ok()?;
                let found = self.at(x, y, from);
                said(found.map_or_else(|| place("", NULL), |part| place(name, &path(part.id))))
            }
            // Windows are on a layer of their own.
            "GetLayer" => said(if matches!(thing, Thing::Part(_)) {
                3u32
            } else {
                7
            }),
            "GetMDIZOrder" => said(-1i16),
            "GetAlpha" => said(1.0f64),
            "GrabFocus" => match thing {
                Thing::Part(part) if part.keys => Answer::Wished(part.id, Wish::Focus),
                _ => said(false),
            },
            "ScrollTo" => match thing {
                Thing::Part(part) => Answer::Wished(part.id, Wish::Show),
                _ => said(false),
            },
            _ => return None,
        })
    }

    fn text(&self, part: &Part, member: &str, body: &Body) -> Option<Answer> {
        if !is_field(part) {
            return None;
        }
        let all: Vec<char> = part.value.chars().collect();
        let count = all.len() as i32;
        let inside = |at: i32| at.clamp(0, count) as usize;
        let piece = |from: usize, to: usize| all[from..to.max(from)].iter().collect::<String>();
        let select = |from: i32, to: i32| {
            let bytes = |at: i32| piece(0, inside(at)).len();
            Some(Answer::Wished(
                part.id,
                Wish::Select(bytes(from), bytes(to)),
            ))
        };
        let (anchor, cursor) = selected(part);
        let plain = HashMap::<String, String>::new;
        Some(match member {
            "GetText" => {
                let (from, to): (i32, i32) = body.deserialize().ok()?;
                let to = if to < 0 { count } else { to };
                said(piece(inside(from), inside(to)))
            }
            "GetStringAtOffset" => {
                let (at, by): (i32, u32) = body.deserialize().ok()?;
                let (from, to) = around(&all, inside(at), by);
                let ends = [from as i32, to as i32];
                Answer::Said(vec![piece(from, to).into(), ends[0].into(), ends[1].into()])
            }
            "GetCharacterAtOffset" => {
                let at: i32 = body.deserialize().ok()?;
                let letter = usize::try_from(at).ok().and_then(|at| all.get(at));
                said(letter.map_or(0, |letter| *letter as i32))
            }
            "GetNSelections" => said(i32::from(anchor != cursor)),
            "GetSelection" => {
                Answer::Said(vec![anchor.min(cursor).into(), anchor.max(cursor).into()])
            }
            "SetCaretOffset" => {
                let at = body.deserialize().ok()?;
                return select(at, at);
            }
            "AddSelection" => {
                let (from, to) = body.deserialize().ok()?;
                return select(from, to);
            }
            "SetSelection" => {
                let (_, from, to): (i32, i32, i32) = body.deserialize().ok()?;
                return select(from, to);
            }
            "RemoveSelection" => return select(cursor, cursor),
            "GetDefaultAttributes" | "GetDefaultAttributeSet" => said(plain()),
            "GetAttributes" | "GetAttributeRun" => {
                Answer::Said(vec![plain().into(), 0i32.into(), count.into()])
            }
            // Where each letter is stays with the field.
            "GetCharacterExtents" => {
                let (_, from): (i32, u32) = body.deserialize().ok()?;
                let (x, y, width, height) = self.area(Thing::Part(part), from);
                Answer::Said([x, y, width, height].map(Value::from).into())
            }
            "GetRangeExtents" => {
                let (_, _, from): (i32, i32, u32) = body.deserialize().ok()?;
                let (x, y, width, height) = self.area(Thing::Part(part), from);
                Answer::Said([x, y, width, height].map(Value::from).into())
            }
            _ => return None,
        })
    }

    /// How something is, with a bit for each state.
    fn states(&self, thing: Thing) -> u64 {
        let mut all = vec![State::Enabled, State::Sensitive, State::Visible];
        let mut add = |is: bool, states: &[State]| {
            if is {
                all.extend_from_slice(states);
            }
        };
        match thing {
            Thing::Program => {}
            Thing::Window => {
                add(true, &[State::Showing]);
                add(self.has_keys, &[State::Active]);
            }
            Thing::Part(part) => {
                add(!part.area.is_empty(), &[State::Showing]);
                let is_here = self.focus() == Some(part.id);
                add(part.keys || is_here, &[State::Focusable]);
                add(is_here, &[State::Focused]);
                let on = part.on == Some(true);
                match part.kind {
                    Kind::Row | Kind::Tab => {
                        add(true, &[State::Selectable]);
                        add(on, &[State::Selected]);
                    }
                    Kind::Button => add(on, &[State::Pressed, State::Checked]),
                    _ => {
                        add(part.on.is_some(), &[State::Checkable]);
                        add(on, &[State::Checked]);
                    }
                }
                add(part.kind == Kind::Slider, &[State::Horizontal]);
                add(part.kind == Kind::Opener, &[State::HasPopup]);
                if let Kind::Field { lines, fixed } = part.kind {
                    let size = if lines {
                        State::MultiLine
                    } else {
                        State::SingleLine
                    };
                    let use_ = if fixed {
                        State::ReadOnly
                    } else {
                        State::Editable
                    };
                    add(true, &[size, use_, State::SelectableText]);
                }
            }
        }
        all.iter().fold(0, |bits, state| bits | 1 << *state as u64)
    }

    /// What screen readers hear about when this comes after `before`.
    pub(super) fn changes(&self, before: Option<&Self>, name: &str) -> Vec<Change> {
        let nothing = Self::default();
        let old = before.unwrap_or(&nothing);
        let mut changes = Changes(Vec::new());
        if self.has_keys != old.has_keys {
            changes.window(self.has_keys);
        }
        if before.is_some() {
            self.move_parts(old, name, &mut changes);
        }
        let known: HashMap<Id, &Part> = old
            .spoken
            .parts
            .iter()
            .map(|part| (part.id, part))
            .collect();
        for part in &self.spoken.parts {
            let last = known.get(&part.id).copied();
            if let Some(last) = last.filter(|last| *last != part) {
                changes.part(last, part);
            }
            if part.kind == Kind::News && last.is_none_or(|last| last.name != part.name) {
                // 1 is polite: it waits until the reader has said everything else.
                let text = part.name.as_str().to_owned();
                changes.add(WINDOW.into(), "Announcement", "", (1, 0), text);
            }
        }
        let (last, focus) = (old.focus(), self.focus());
        if last != focus {
            if let Some(id) = last.filter(|id| self.part(*id).is_some()) {
                changes.state(id, "focused", false);
            }
            if let Some(id) = focus {
                changes.state(id, "focused", true);
            }
        }
        changes.0
    }

    /// Tells which parts are gone, and which are new.
    fn move_parts(&self, old: &Self, name: &str, changes: &mut Changes) {
        let groups = |page: &Self| -> HashSet<Option<Id>> {
            let parts = page.spoken.parts.iter();
            parts.map(|part| part.within).chain([None]).collect()
        };
        let mut around: Vec<_> = groups(old).union(&groups(self)).copied().collect();
        // What is around others comes first.
        let order = |id: &Option<Id>| {
            let parts = self.spoken.parts.iter();
            id.and_then(|id| parts.clone().position(|part| part.id == id))
        };
        around.sort_by_cached_key(order);
        if old.is_seen() != self.is_seen() {
            let what = if self.is_seen() { "add" } else { "remove" };
            let window = place(name, WINDOW);
            changes.add(ROOT.into(), "ChildrenChanged", what, (0, 0), window);
            return;
        }
        for group in around {
            let is_there = |page: &Self| group.is_none_or(|id| page.part(id).is_some());
            if !is_there(old) || !is_there(self) {
                // Whoever wants to know what is in something new will ask.
                continue;
            }
            let at = group.map_or(WINDOW.into(), path);
            let before: Vec<Id> = old.within(group).map(|part| part.id).collect();
            let after: Vec<Id> = self.within(group).map(|part| part.id).collect();
            let (had, has): (HashSet<_>, HashSet<_>) =
                (before.iter().collect(), after.iter().collect());
            for (index, id) in before.iter().enumerate().rev() {
                if !has.contains(id) {
                    let gone = place(name, &path(*id));
                    let index = (index as i32, 0);
                    changes.add(at.clone(), "ChildrenChanged", "remove", index, gone);
                }
            }
            for (index, id) in after.iter().enumerate() {
                if !had.contains(id) {
                    let new = place(name, &path(*id));
                    let index = (index as i32, 0);
                    changes.add(at.clone(), "ChildrenChanged", "add", index, new);
                }
            }
        }
    }
}

/// Collects what screen readers hear about.
struct Changes(Vec<Change>);

impl Changes {
    fn add(
        &mut self,
        path: String,
        member: &'static str,
        detail: &'static str,
        (one, two): (i32, i32),
        any: impl Into<Value>,
    ) {
        self.0.push(Change {
            path,
            interface: OBJECT,
            member,
            detail,
            one,
            two,
            any: any.into(),
        });
    }

    fn state(&mut self, id: Id, state: &'static str, on: bool) {
        self.add(path(id), "StateChanged", state, (on.into(), 0), 0i32);
    }

    /// The window has the keyboard now, or not any more.
    fn window(&mut self, active: bool) {
        self.0.push(Change {
            path: WINDOW.into(),
            interface: "org.a11y.atspi.Event.Window",
            member: if active { "Activate" } else { "Deactivate" },
            detail: "",
            one: 0,
            two: 0,
            any: "Oriel".into(),
        });
        self.add(
            WINDOW.into(),
            "StateChanged",
            "active",
            (active.into(), 0),
            0i32,
        );
    }

    /// Tells what is different about a part.
    fn part(&mut self, before: &Part, part: &Part) {
        let to = |property| ("PropertyChange", property);
        let id = part.id;
        let texts = [
            ("accessible-name", called(before), called(part)),
            (
                "accessible-description",
                before.more.clone(),
                part.more.clone(),
            ),
        ];
        for (property, before, now) in texts {
            if before != now {
                let (member, detail) = to(property);
                self.add(path(id), member, detail, (0, 0), now);
            }
        }
        if part.number != before.number
            && let Some(number) = part.number
        {
            let (member, detail) = to("accessible-value");
            self.add(path(id), member, detail, (0, 0), f64::from(number.now));
        }
        if part.on != before.on {
            let on = part.on == Some(true);
            match part.kind {
                Kind::Row | Kind::Tab => self.state(id, "selected", on),
                Kind::Button => self.state(id, "pressed", on),
                _ => self.state(id, "checked", on),
            }
        }
        if part.area.is_empty() != before.area.is_empty() {
            self.state(id, "showing", !part.area.is_empty());
        }
        if is_field(part) {
            self.write(before, part);
        }
    }

    /// Tells what is different about the text in a field.
    fn write(&mut self, before: &Part, part: &Part) {
        let at = || path(part.id);
        if before.value != part.value {
            let old: Vec<char> = before.value.chars().collect();
            let new: Vec<char> = part.value.chars().collect();
            let (start, end) = differ(&old, &new);
            for (detail, text) in [("delete", &old), ("insert", &new)] {
                let piece: String = text[start..text.len() - end].iter().collect();
                let count = piece.chars().count() as i32;
                if count > 0 {
                    self.add(at(), "TextChanged", detail, (start as i32, count), piece);
                }
            }
        }
        let (was, is) = (selected(before), selected(part));
        if was.1 != is.1 {
            self.add(at(), "TextCaretMoved", "", (is.1, 0), 0i32);
        }
        if was != is && (was.0 != was.1 || is.0 != is.1) {
            self.add(at(), "TextSelectionChanged", "", (0, 0), 0i32);
        }
    }
}

fn holds((left, top, width, height): (i32, i32, i32, i32), x: i32, y: i32) -> bool {
    (left..left + width).contains(&x) && (top..top + height).contains(&y)
}

fn is_field(part: &Part) -> bool {
    matches!(part.kind, Kind::Field { .. })
}

/// What a part is called. Keys are part of that, because a button has no value.
fn called(part: &Part) -> String {
    match part.kind {
        Kind::Keys => format!("{}: {}", part.name, part.value),
        _ => part.name.clone(),
    }
}

/// The selection in a field and its cursor, in characters.
fn selected(part: &Part) -> (i32, i32) {
    let count = |bytes: usize| {
        let text = part.value.get(..bytes).unwrap_or(&part.value);
        text.chars().count() as i32
    };
    let (anchor, cursor) = part.selected.unwrap_or_default();
    (count(anchor), count(cursor))
}

/// The letter, the word or the line at a place in a text, and where it ends.
fn around(text: &[char], at: usize, by: u32) -> (usize, usize) {
    let begins = |index: usize| match by {
        0 => true,
        1 => !text[index].is_whitespace() && text[index - 1].is_whitespace(),
        _ => text[index - 1] == '\n',
    };
    let start = (1..=at.min(text.len().saturating_sub(1))).rev();
    // After the last line break, there is an empty line.
    if at == text.len() && (by == 0 || text.last().is_none_or(|last| *last == '\n')) {
        return (at, at);
    }
    let start = start.into_iter().find(|index| begins(*index)).unwrap_or(0);
    let end = (start + 1..text.len()).find(|index| begins(*index));
    (start, end.unwrap_or(text.len()))
}

/// What something is, as a number and in words.
fn role(thing: Thing) -> (u32, &'static str) {
    let part = match thing {
        Thing::Program => return (75, "application"),
        Thing::Window => return (23, "frame"),
        Thing::Part(part) => part,
    };
    match part.kind {
        Kind::Group | Kind::Choices => (39, "panel"),
        Kind::Tabs => (38, "page tab list"),
        Kind::Tab => (37, "page tab"),
        Kind::Row => (32, "list item"),
        Kind::Text => (29, "label"),
        Kind::Heading => (83, "heading"),
        Kind::Button if part.on.is_some() => (62, "toggle button"),
        Kind::Switch => (62, "toggle button"),
        Kind::Button | Kind::Keys => (43, "button"),
        Kind::Box => (7, "check box"),
        Kind::Slider => (51, "slider"),
        Kind::Choice => (44, "radio button"),
        Kind::Opener => (11, "combo box"),
        Kind::Field { lines: false, .. } => (79, "entry"),
        Kind::Field { .. } => (61, "text"),
        Kind::Menu => (33, "menu"),
        Kind::Entry if part.on.is_some() => (45, "radio menu item"),
        Kind::Entry => (35, "menu item"),
        Kind::News => (101, "notification"),
    }
}

/// What else there is to say about something.
fn attributes(thing: Thing) -> HashMap<String, String> {
    let mut all = vec![("toolkit", "Oriel")];
    if let Thing::Part(part) = thing {
        match part.kind {
            Kind::Slider | Kind::Opener if !part.value.is_empty() => {
                all.push(("valuetext", &part.value));
            }
            Kind::Switch => all.push(("xml-roles", "switch")),
            Kind::Heading => all.push(("level", "2")),
            _ => {}
        }
    }
    let all = all.into_iter();
    all.map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

fn interfaces(thing: Thing) -> Vec<&'static str> {
    let mut all = vec![ACCESSIBLE];
    match thing {
        Thing::Program => all.push(APPLICATION),
        Thing::Window => all.push(COMPONENT),
        Thing::Part(part) => {
            all.push(COMPONENT);
            if !actions(part).is_empty() {
                all.push(ACTION);
            }
            if part.number.is_some() {
                all.push(VALUE);
            }
            if let Kind::Field { fixed, .. } = part.kind {
                all.push(TEXT);
                if !fixed {
                    all.push(EDITABLE);
                }
            }
        }
    }
    all
}

/// What can be done with a part, and what that is called.
fn actions(part: &Part) -> Vec<(&'static str, Wish)> {
    let mut all = Vec::new();
    let still = matches!(
        part.kind,
        Kind::Group
            | Kind::Tabs
            | Kind::Text
            | Kind::Heading
            | Kind::Choices
            | Kind::Menu
            | Kind::News
            | Kind::Slider
            | Kind::Field { .. }
    );
    if !still {
        all.push(("click", Wish::Press));
    }
    if part.actions {
        all.push(("menu", Wish::Actions));
    }
    all
}

fn action(part: &Part, member: &str, body: &Body) -> Option<Answer> {
    let mut all = actions(part);
    let chosen = |body: &Body| {
        let index: i32 = body.deserialize().ok()?;
        usize::try_from(index).ok()
    };
    Some(match member {
        "GetActions" => {
            let named = |(name, _): (&str, Wish)| (name.to_owned(), String::new(), String::new());
            let all: Vec<(String, String, String)> = all.into_iter().map(named).collect();
            said(all)
        }
        "GetName" | "GetLocalizedName" => said(all.get(chosen(body)?)?.0),
        "GetDescription" | "GetKeyBinding" => said(""),
        "DoAction" => {
            let index = chosen(body).filter(|index| *index < all.len())?;
            Answer::Wished(part.id, all.swap_remove(index).1)
        }
        _ => return None,
    })
}

/// Changes the text in a field.
fn edit(part: &Part, member: &str, body: &Body) -> Option<Answer> {
    if !matches!(part.kind, Kind::Field { fixed: false, .. }) {
        return None;
    }
    let all: Vec<char> = part.value.chars().collect();
    let piece = |from: usize, to: usize| all[from..to.max(from)].iter().collect::<String>();
    let inside = |at: i32| at.clamp(0, all.len() as i32) as usize;
    let text = match member {
        "SetTextContents" => body.deserialize::<String>().ok()?,
        "InsertText" => {
            let (at, text, count): (i32, &str, i32) = body.deserialize().ok()?;
            let at = inside(at);
            let count = usize::try_from(count).unwrap_or(usize::MAX);
            let new: String = text.chars().take(count).collect();
            piece(0, at) + &new + &piece(at, all.len())
        }
        "DeleteText" => {
            let (from, to): (i32, i32) = body.deserialize().ok()?;
            piece(0, inside(from)) + &piece(inside(to).max(inside(from)), all.len())
        }
        _ => return None,
    };
    Some(Answer::Wished(part.id, Wish::Write(text)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use oriel_ui::spoken::Number;
    use zbus::DynamicType;

    const US: &str = ":1.7";

    fn part(id: u64, kind: Kind, name: &str) -> Part {
        Part {
            id: Id::from_number(id),
            kind,
            name: name.into(),
            keys: true,
            area: Rect::new(110.0, 20.0, 40.0, 10.0),
            ..Part::default()
        }
    }

    fn within(id: u64, part: Part) -> Part {
        Part {
            within: Some(Id::from_number(id)),
            ..part
        }
    }

    fn slider(now: f32) -> Part {
        Part {
            number: Some(Number {
                now,
                least: 0.0,
                most: 10.0,
                step: 0.5,
            }),
            value: format!("{now} pt"),
            ..part(4, Kind::Slider, "Size")
        }
    }

    fn field(value: &str, selected: (usize, usize)) -> Part {
        let kind = Kind::Field {
            lines: true,
            fixed: false,
        };
        Part {
            value: value.into(),
            selected: Some(selected),
            ..part(5, kind, "Note")
        }
    }

    fn page(parts: Vec<Part>) -> Page {
        Page {
            spoken: Spoken { parts, focus: None },
            from: Point::new(100.0, 0.0),
            scale: 2.0,
            corner: (1000, 50),
            has_keys: true,
        }
    }

    /// Two tabs, one of which is chosen, and a page with a slider.
    fn tabs() -> Page {
        let tab = |id, name, on| Part {
            on: Some(on),
            ..within(1, part(id, Kind::Tab, name))
        };
        page(vec![
            part(1, Kind::Tabs, "Pages"),
            tab(2, "Home", true),
            tab(3, "Timers", false),
            part(6, Kind::Group, "Home"),
            within(6, slider(2.5)),
        ])
    }

    fn at(number: u64) -> String {
        path(Id::from_number(number))
    }

    fn ask<B>(page: &Page, path: &str, what: (&str, &str), body: &B) -> Answer
    where
        B: serde::Serialize + DynamicType,
    {
        let message = Message::signal(path, what.0, what.1).build(body).unwrap();
        page.answer(US, path, what, &message.body())
    }

    fn get(page: &Page, path: &str, interface: &str, name: &str) -> Answer {
        let answer = ask(page, path, (PROPERTIES, "Get"), &(interface, name));
        match answer {
            Answer::Said(mut values) => match values.remove(0) {
                Variant::Variant(value) => Answer::Said(vec![*value]),
                value => panic!("{value:?} has to be in a box"),
            },
            answer => answer,
        }
    }

    fn wished(id: u64, wish: Wish) -> Answer {
        Answer::Wished(Id::from_number(id), wish)
    }

    #[test]
    fn everything_is_where_it_belongs() {
        let page = tabs();
        let children = |path: &str| ask(&page, path, (ACCESSIBLE, "GetChildren"), &());
        let places = |paths: &[&str]| {
            let places: Vec<_> = paths.iter().map(|path| place(US, path)).collect();
            said(places)
        };
        assert_eq!(children(ROOT), places(&[WINDOW]));
        assert_eq!(children(WINDOW), places(&[&at(1), &at(6)]));
        assert_eq!(children(&at(1)), places(&[&at(2), &at(3)]));
        assert_eq!(children(&at(2)), places(&[]));
        assert_eq!(children(&at(9)), Answer::Unknown);
        let parent = |path: &str| get(&page, path, ACCESSIBLE, "Parent");
        assert_eq!(parent(&at(3)), said(place(US, &at(1))));
        assert_eq!(parent(&at(1)), said(place(US, WINDOW)));
        assert_eq!(parent(WINDOW), said(place(US, ROOT)));
        let index = (ACCESSIBLE, "GetIndexInParent");
        assert_eq!(ask(&page, &at(3), index, &()), said(1));
        let child = |index: i32| ask(&page, &at(1), (ACCESSIBLE, "GetChildAtIndex"), &index);
        assert_eq!(child(1), said(place(US, &at(3))));
        assert_eq!(child(2), said(place("", NULL)));
        assert_eq!(child(-1), said(place("", NULL)));
    }

    #[test]
    fn it_says_what_something_is_and_how() {
        let page = tabs();
        assert_eq!(get(&page, &at(2), ACCESSIBLE, "Name"), said("Home"));
        assert_eq!(get(&page, ROOT, ACCESSIBLE, "Name"), said("Oriel"));
        assert_eq!(get(&page, &at(2), ACCESSIBLE, "Age"), Answer::Unknown);
        assert_eq!(
            ask(&page, &at(2), (ACCESSIBLE, "GetRole"), &()),
            said(37u32)
        );
        let has = |id, state| page.states(page.find(&at(id)).unwrap()) >> state as u64 & 1 == 1;
        assert!(has(2, State::Selected) && has(2, State::Selectable));
        assert!(!has(3, State::Selected) && has(3, State::Showing));
        // Nothing has the keyboard, so the page as a whole does.
        assert!(has(6, State::Focused) && !has(4, State::Focused));
        assert_eq!(get(&page, &at(4), VALUE, "CurrentValue"), said(2.5f64));
        let all = ask(&page, &at(4), (PROPERTIES, "GetAll"), &VALUE);
        let Answer::Said(all) = all else {
            panic!("{all:?}");
        };
        assert!(format!("{all:?}").contains("2.5 pt"));
        let interfaces = |id| interfaces(page.find(&at(id)).unwrap());
        assert_eq!(interfaces(2), [ACCESSIBLE, COMPONENT, ACTION]);
        assert_eq!(interfaces(4), [ACCESSIBLE, COMPONENT, VALUE]);
    }

    #[test]
    fn places_are_told_from_different_corners() {
        let page = tabs();
        let extents = |from: u32| ask(&page, &at(2), (COMPONENT, "GetExtents"), &from);
        let area = |x: i32, y: i32| said(Structure::from((x, y, 80i32, 20i32)));
        assert_eq!(extents(0), area(1220, 90));
        assert_eq!(extents(1), area(20, 40));
        assert_eq!(extents(2), area(0, 0));
        let hit = |x: i32, y: i32| {
            let point = (x, y, 1u32);
            ask(&page, WINDOW, (COMPONENT, "GetAccessibleAtPoint"), &point)
        };
        assert_eq!(hit(30, 50), said(place(US, &at(4))));
        assert_eq!(hit(5, 5), said(place("", NULL)));
    }

    #[test]
    fn what_is_asked_for_is_a_wish() {
        let page = tabs();
        let act = |id, index: i32| ask(&page, &at(id), (ACTION, "DoAction"), &index);
        assert_eq!(act(3, 0), wished(3, Wish::Press));
        assert_eq!(act(3, 1), Answer::Unknown);
        let to = (VALUE, "CurrentValue", Variant::F64(7.0));
        let set = ask(&page, &at(4), (PROPERTIES, "Set"), &to);
        assert_eq!(set, wished(4, Wish::Set(7.0)));
        let grab = (COMPONENT, "GrabFocus");
        assert_eq!(ask(&page, &at(3), grab, &()), wished(3, Wish::Focus));
        assert_eq!(ask(&page, WINDOW, grab, &()), said(false));
    }

    #[test]
    fn text_is_told_in_pieces() {
        let page = page(vec![field("ça va bien\nune fête\n", (3, 6))]);
        let ask = |member, body: &(i32, u32)| ask(&page, &at(5), (TEXT, member), body);
        let piece = |text: &str, from: i32, to: i32| {
            Answer::Said(vec![text.to_owned().into(), from.into(), to.into()])
        };
        assert_eq!(ask("GetStringAtOffset", &(0, 0)), piece("ç", 0, 1));
        assert_eq!(ask("GetStringAtOffset", &(4, 1)), piece("va ", 3, 6));
        assert_eq!(ask("GetStringAtOffset", &(14, 1)), piece("une ", 11, 15));
        assert_eq!(
            ask("GetStringAtOffset", &(12, 3)),
            piece("une fête\n", 11, 20)
        );
        assert_eq!(ask("GetStringAtOffset", &(20, 3)), piece("", 20, 20));
        assert_eq!(get(&page, &at(5), TEXT, "CaretOffset"), said(5));
        assert_eq!(get(&page, &at(5), TEXT, "CharacterCount"), said(20));
    }

    #[test]
    fn a_text_without_a_last_line_break_ends_in_a_line() {
        let text: Vec<char> = "one\ntwo".chars().collect();
        assert_eq!(around(&text, 7, 3), (4, 7));
        assert_eq!(around(&text, 7, 0), (7, 7));
        assert_eq!(around(&text, 0, 3), (0, 4));
        assert_eq!(around(&[], 0, 3), (0, 0));
        assert_eq!(around(&[], 0, 1), (0, 0));
    }

    #[test]
    fn text_is_changed_in_bytes() {
        let page = page(vec![field("ça va", (0, 0))]);
        let select = ask(&page, &at(5), (TEXT, "SetSelection"), &(0i32, 3i32, 5i32));
        assert_eq!(select, wished(5, Wish::Select(4, 6)));
        let insert = ask(
            &page,
            &at(5),
            (EDITABLE, "InsertText"),
            &(3i32, "ne ", 3i32),
        );
        assert_eq!(insert, wished(5, Wish::Write("ça ne va".into())));
        let delete = ask(&page, &at(5), (EDITABLE, "DeleteText"), &(0i32, 3i32));
        assert_eq!(delete, wished(5, Wish::Write("va".into())));
    }

    /// The changes in short.
    fn heard(before: &Page, after: &Page) -> Vec<String> {
        let changes = after.changes(Some(before), US).into_iter();
        let words = changes.map(|change| {
            let end = change.path.rsplit('/').next().unwrap().to_owned();
            let Change {
                member,
                detail,
                one,
                two,
                ..
            } = change;
            format!("{end} {member} {detail} {one} {two}")
        });
        words.collect()
    }

    #[test]
    fn only_what_is_new_is_told() {
        let before = tabs();
        assert!(heard(&before, &before.clone()).is_empty());
        let mut after = tabs();
        after.spoken.focus = Some(Id::from_number(4));
        after.spoken.parts[4] = within(6, slider(3.0));
        assert_eq!(
            heard(&before, &after),
            [
                "4 PropertyChange accessible-value 0 0",
                "6 StateChanged focused 0 0",
                "4 StateChanged focused 1 0",
            ]
        );
        let mut after = tabs();
        after.spoken.parts.remove(2);
        let news = part(8, Kind::News, "Tea is over");
        after.spoken.parts.push(news);
        assert_eq!(
            heard(&before, &after),
            [
                "window ChildrenChanged add 2 0",
                "1 ChildrenChanged remove 1 0",
                "window Announcement  1 0",
            ]
        );
        let away = Page {
            has_keys: false,
            ..tabs()
        };
        assert_eq!(
            heard(&before, &away),
            [
                "window Deactivate  0 0",
                "window StateChanged active 0 0",
                "6 StateChanged focused 0 0",
            ]
        );
    }

    #[test]
    fn it_says_that_it_is_still_there() {
        let nothing = Answer::Said(Vec::new());
        assert_eq!(ask(&tabs(), "/", (PEER, "Ping"), &()), nothing);
        assert_eq!(ask(&Page::default(), "/", (PEER, "Ping"), &()), nothing);
        assert_eq!(
            ask(&tabs(), "/", (ACCESSIBLE, "GetRole"), &()),
            Answer::Unknown
        );
    }

    #[test]
    fn a_hidden_panel_has_no_window() {
        let (hidden, seen) = (page(Vec::new()), tabs());
        assert_eq!(
            ask(&hidden, ROOT, (ACCESSIBLE, "GetChildren"), &()),
            said(Vec::<Place>::new())
        );
        let role = |page: &Page| ask(page, WINDOW, (ACCESSIBLE, "GetRole"), &());
        assert_eq!(role(&hidden), Answer::Unknown);
        assert_eq!(role(&seen), said(23u32));
        assert_eq!(heard(&hidden, &seen)[0], "root ChildrenChanged add 0 0");
        assert_eq!(heard(&seen, &hidden)[0], "root ChildrenChanged remove 0 0");
    }

    #[test]
    fn typing_is_told_letter_by_letter() {
        let before = page(vec![field("on two", (2, 2))]);
        let after = page(vec![field("one two", (3, 3))]);
        assert_eq!(
            heard(&before, &after),
            ["5 TextChanged insert 2 1", "5 TextCaretMoved  3 0"]
        );
        let selected = page(vec![field("one two", (0, 3))]);
        assert_eq!(heard(&after, &selected), ["5 TextSelectionChanged  0 0"]);
    }
}
