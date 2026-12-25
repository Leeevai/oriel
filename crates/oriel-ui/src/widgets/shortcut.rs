//! The keys for something, which are changed by pressing others.

use crate::{Event, Id, Key, Modifiers, Pointer, Ui, spoken::Kind};
use oriel_core::keys::Chord;
use oriel_draw::{Align, Icon, Rect, Shape};
use std::hash::Hash;

/// Height of a key.
const CAP: f32 = 20.0;
const GAP: f32 = 3.0;
/// Width of the place for the mark of keys that are taken.
const MARK: f32 = 18.0;

/// The widget that waits for keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Recording {
    id: Id,
    /// Whether a key was pressed that needs another one with it.
    alone: bool,
}

/// Turns the widths of names into those of keys that have them, side by side in a place
/// of some width. Where it is narrow, the keys are closer around their names, and then
/// the names get smaller. Returns by how much.
fn widen(names: &mut [f32], place: f32) -> f32 {
    let count = names.len() as f32;
    let place = place - GAP * (count - 1.0);
    let wanted = names.iter().sum::<f32>();
    let scale = ((place - 4.0 * count) / wanted).clamp(0.7, 1.0);
    let around = ((place - scale * wanted) / count).clamp(4.0, 10.0);
    for name in names {
        *name = (*name * scale + around).max(CAP);
    }
    scale
}

impl Ui<'_> {
    /// Shows keys, with a mark if they are `taken` by something else. After a click it
    /// takes the next ones that are pressed, and returns them as the settings keep them,
    /// or an empty text for none.
    pub fn shortcut(
        &mut self,
        id: impl Hash,
        area: Rect,
        keys: &str,
        taken: bool,
    ) -> Option<String> {
        let id = Id::new(id);
        let mut response = self.interact(id, area);
        let recording = self.memory.recording.filter(|recording| recording.id == id);
        let pressed = recording.and_then(|recording| {
            self.tended = true;
            self.record(recording, area, response.pressed.is_some())
        });
        self.focusable(id, area, &mut response);
        self.about(id, |part| part.kind = Kind::Keys);
        self.point_with(&response, Pointer::Hand);
        if response.clicked {
            let start = recording.is_none();
            self.memory.recording = start.then_some(Recording { id, alone: false });
            self.memory.editing = None;
            self.redraw(area);
        }

        let look = self.look;
        let radius = (area.h / 2.0).min(9.0);
        let lit = self.ease_bool(id, response.hovered || recording.is_some(), area);
        let chord = Chord::parse(keys).filter(|_| recording.is_none());
        if let Some(chord) = &chord {
            self.about(id, |part| part.value = chord.words());
        }
        // Keys stand on their own until the pointer comes.
        let fill = look.fill.faded(if chord.is_some() { lit } else { 1.0 });
        self.canvas
            .rounded(area, radius, fill.mix(look.fill_strong, lit * 0.6));
        self.focus_ring(&response, area, radius);
        if let Some(chord) = chord {
            let mut place = area.inset_xy((area.h - CAP) / 2.0, 0.0);
            let room = if taken { MARK } else { 0.0 };
            place.cut_left(room);
            let rest = self.silent(|ui| ui.caps(place, &chord));
            if taken {
                // Beside the keys, however many there are.
                let beside = Rect::new(rest.right() - room, rest.y, room, rest.h);
                let mark = beside.centered(14.0, 14.0);
                self.canvas
                    .icon(mark, Icon::Warning, look.icons, look.warning);
                self.tip(&response, area, "Something else has these keys already");
            }
            return pressed;
        }
        let text = match recording {
            None => {
                self.about(id, |part| part.value = "None".into());
                "Record"
            }
            Some(Recording { alone: false, .. }) => "Press the keys",
            Some(_) if cfg!(target_os = "macos") => "Hold ⌘, ⌥ or ⌃ too",
            Some(_) => "Hold Ctrl or Alt too",
        };
        if recording.is_some() {
            let shape = Shape::Rounded(area, radius.into());
            self.canvas.outline(shape, 1.0, look.accent.faded(0.8));
        }
        self.text(area, text, &look.dim(12.0).align(Align::Center));
        pressed
    }

    /// Draws the keys of a chord at the right end of `area`, and returns what is left
    /// of it.
    pub fn caps(&mut self, mut area: Rect, chord: &Chord) -> Rect {
        let look = self.look;
        let style = |size| look.text(size).weight(550).align(Align::Center);
        let (caps, usual) = (chord.caps(), style(11.5));
        let mut widths = caps
            .iter()
            .map(|cap| self.canvas.measure(cap, &usual, f32::MAX).w.ceil())
            .collect::<Vec<f32>>();
        let style = style(11.5 * widen(&mut widths, area.w));
        for (cap, width) in caps.into_iter().zip(widths).rev() {
            let place = area.cut_right(width);
            let place = place.centered(place.w, CAP);
            self.canvas.rounded(place, 5.5, look.fill_strong);
            self.text(place, cap, &style);
            area.cut_right(GAP);
        }
        area
    }

    /// Takes what is pressed while keys are recorded.
    fn record(&mut self, recording: Recording, area: Rect, on_it: bool) -> Option<String> {
        let mut result = None;
        let next = match &self.event {
            Some(Event::Key { key, held }) => {
                let plain = *held == Modifiers::default();
                match key {
                    Key::Escape if plain => None,
                    Key::Backspace | Key::Delete if plain => {
                        result = Some(String::new());
                        None
                    }
                    key => {
                        let chord = chord(*key, *held).filter(Chord::works_everywhere);
                        result = chord.map(|chord| chord.to_string());
                        let more = Recording {
                            alone: true,
                            ..recording
                        };
                        result.is_none().then_some(more)
                    }
                }
            }
            Some(Event::Typed(_)) => Some(Recording {
                alone: true,
                ..recording
            }),
            // A click somewhere else ends it, and does what it does there.
            Some(Event::Pressed { .. }) if !on_it => {
                self.memory.recording = None;
                self.redraw(area);
                return None;
            }
            _ => return None,
        };
        self.event = None;
        self.memory.recording = next;
        self.redraw(area);
        result
    }
}

/// The keys as the settings know them.
fn chord(key: Key, held: Modifiers) -> Option<Chord> {
    let key = match key {
        Key::Character(' ') => "Space".into(),
        Key::Character(letter) => letter.to_string(),
        Key::Function(number) => format!("F{number}"),
        // The others have the same names.
        key => format!("{key:?}"),
    };
    Some(Chord {
        control: held.control,
        alt: held.alt,
        shift: held.shift,
        command: held.command,
        ..Chord::parse(&key)?
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Bench;

    const AREA: Rect = Rect::new(0.0, 0.0, 160.0, 25.0);
    const NONE: Modifiers = Modifiers {
        shift: false,
        control: false,
        alt: false,
        command: false,
    };

    fn press(bench: &mut Bench, key: Key, held: Modifiers) -> Option<String> {
        bench.send(Event::Key { key, held }, |ui| {
            ui.shortcut("keys", AREA, "F5", false)
        })
    }

    /// A widget that was clicked.
    fn recording() -> Bench {
        let mut bench = Bench::new(200, 25);
        let start = bench.click(80.0, 12.0, |ui| ui.shortcut("keys", AREA, "F5", false));
        assert_eq!(start, None);
        assert!(bench.memory.recording.is_some());
        bench
    }

    #[test]
    fn the_keys_that_are_pressed_are_taken() {
        let held = Modifiers {
            alt: true,
            shift: true,
            ..NONE
        };
        for (key, held, expected) in [
            (Key::Character('k'), held, "Alt+Shift+K"),
            (Key::Character(' '), held, "Alt+Shift+Space"),
            (Key::Left, held, "Alt+Shift+Left"),
            (Key::PageDown, held, "Alt+Shift+PageDown"),
            (Key::Function(6), NONE, "F6"),
            (Key::Backspace, NONE, ""),
        ] {
            let mut bench = recording();
            let taken = press(&mut bench, key, held);
            assert_eq!(taken.as_deref(), Some(expected));
            assert_eq!(bench.memory.recording, None);
        }
    }

    #[test]
    fn long_names_of_keys_fit_where_there_is_little_room() {
        let fit = |place| {
            let mut keys = [20.0, 26.0, 35.0];
            let scale = widen(&mut keys, place);
            (keys, scale)
        };
        assert_eq!(fit(155.0), ([30.0, 36.0, 45.0], 1.0));
        assert_eq!(fit(108.0), ([27.0, 33.0, 42.0], 1.0));
        // On a narrow panel, their names get smaller, too.
        let (keys, scale) = fit(88.0);
        assert!(scale > 0.8 && scale < 0.9, "{scale}");
        let all = keys.iter().sum::<f32>() + 2.0 * GAP;
        assert!((all - 88.0).abs() < 0.01, "{all}");
        // No key is narrower than it is high.
        let mut sign = [8.0];
        widen(&mut sign, 155.0);
        assert_eq!(sign, [CAP]);
    }

    #[test]
    fn keys_that_something_else_has_are_marked() {
        let mut bench = Bench::new(200, 25);
        let mut lit = |taken| {
            bench.target.clear(bench.target.bounds());
            bench.paint(|ui| ui.shortcut("keys", AREA, "F5", taken));
            // Left of the only key there is.
            let row = &bench.target.row(14)[100..130];
            row.iter().filter(|pixel| **pixel >> 24 > 100).count()
        };
        assert_eq!(lit(false), 0);
        assert!(lit(true) > 4);
    }

    #[test]
    fn the_mark_has_a_place_beside_many_keys() {
        let mut bench = Bench::new(160, 25);
        let all = "Cmd+Ctrl+Alt+Shift+Space";
        bench.paint(|ui| ui.shortcut("keys", AREA, all, true));
        let lit = |row| {
            bench.target.row(row)[..20]
                .iter()
                .any(|pixel| pixel >> 24 > 0)
        };
        assert!(lit(14), "it is at the left end");
        assert!(!lit(4), "and no key is below it");
    }

    #[test]
    fn a_key_that_types_needs_another_one_with_it() {
        let mut bench = recording();
        assert_eq!(press(&mut bench, Key::Character('k'), NONE), None);
        assert!(bench.memory.recording.unwrap().alone);
        let held = Modifiers {
            control: true,
            ..NONE
        };
        assert!(press(&mut bench, Key::Character('k'), held).is_some());
    }

    #[test]
    fn escape_and_a_click_somewhere_else_keep_the_old_keys() {
        let mut bench = recording();
        assert_eq!(press(&mut bench, Key::Escape, NONE), None);
        assert_eq!(bench.memory.recording, None);

        let mut bench = recording();
        let page = |ui: &mut Ui| ui.shortcut("keys", AREA, "F5", false);
        assert_eq!(bench.click(180.0, 12.0, page), None);
        assert_eq!(bench.memory.recording, None);
    }

    #[test]
    fn enter_can_be_recorded_after_starting_with_it() {
        let mut bench = Bench::new(200, 25);
        let page = |ui: &mut Ui| ui.shortcut("keys", AREA, "F5", false);
        let tab = Event::Key {
            key: Key::Tab,
            held: NONE,
        };
        bench.send(tab, page);
        press(&mut bench, Key::Enter, NONE);
        assert!(bench.memory.recording.is_some());
        let held = Modifiers {
            control: true,
            ..NONE
        };
        let taken = press(&mut bench, Key::Enter, held).unwrap();
        assert!(taken.ends_with("+Enter"), "{taken}");
    }

    #[test]
    fn a_click_ends_it_when_it_was_scrolled_away() {
        let mut bench = recording();
        bench.click(80.0, 12.0, |_| ());
        assert_eq!(bench.memory.recording, None);
    }
}
