//! A field that says how it reads what is typed, before anything comes of it.

use crate::{
    Id, Ui,
    widgets::{Field, Tone},
};
use oriel_draw::{Align, Icon, Rect};
use std::hash::Hash;

const GAP: f32 = 8.0;
/// From this width on, a field has room for everything that it says.
const ROOMY: f32 = 380.0;
/// Below this width, a field is a button until somebody needs it.
const LEAST: f32 = 116.0;

/// A field at the right end of a row.
pub(crate) struct Entry<'a> {
    pub id: &'static str,
    pub icon: Icon,
    /// What can be typed. The first one that fits is shown.
    pub hints: &'a [&'a str],
    /// What it is for, where it is only a button.
    pub name: &'a str,
    /// What happens with what is typed.
    pub verb: (&'a str, Icon),
}

/// How a text was read, from the longest way to say so to the shortest. Otherwise, it is
/// what is missing.
pub(crate) type Reading = Result<Vec<String>, &'static str>;

/// How the row is shared.
pub(crate) struct Row {
    /// What is beside the field, and how much of it can be seen.
    beside: Rect,
    seen: Rect,
    field: Rect,
    /// Whether the field is only a button now.
    is_button: bool,
}

impl Row {
    /// Draws what is beside the field, as far as that does not cover it.
    pub fn beside(&self, ui: &mut Ui, content: impl FnOnce(&mut Ui, Rect)) {
        if self.seen.w >= self.beside.w {
            content(ui, self.beside);
        } else if self.seen.w > 0.0 {
            ui.clipped(self.seen, |ui| content(ui, self.beside));
        }
    }
}

/// What was done with the field.
pub(crate) struct Typed {
    /// The new text, if it was changed.
    pub text: Option<String>,
    /// Whether somebody wants what it says.
    pub done: bool,
}

/// The width that something gets beside a field in a row, if it needs `width`. Where that
/// leaves too little for a field, there is a button.
pub(crate) fn width_beside(ui: &Ui, row: Rect, width: f32) -> f32 {
    if row.w - width - GAP < LEAST * ui.look.type_scale {
        row.w - row.h - GAP
    } else {
        width
    }
}

/// How much higher lines are for larger text.
pub(crate) fn line_scale(ui: &Ui) -> f32 {
    ui.look.type_scale.max(1.0)
}

/// A button with a word, or with an icon where the word does not fit.
pub(crate) fn word_button(
    ui: &mut Ui,
    id: impl Hash,
    area: Rect,
    (label, icon): (&str, Icon),
    tone: Tone,
) -> bool {
    if ui.button_width(label) - 16.0 <= area.w {
        return ui.button(id, area, label, tone);
    }
    let clicked = ui.named(label, "", |ui| ui.button(id, area, "", tone));
    let color = match tone {
        Tone::Accent => ui.look.on_accent,
        _ => ui.look.text,
    };
    let place = area.centered(15.0, 15.0);
    ui.canvas.icon(place, icon, ui.look.icons, color);
    clicked
}

impl Entry<'_> {
    /// Shares a row with something that needs a width. A small field grows over that
    /// while somebody types.
    pub fn share(&self, ui: &mut Ui, row: Rect, width: f32, text: &str) -> Row {
        let usual = row.w - width_beside(ui, row, width) - GAP;
        let is_small = usual <= row.h;
        let is_editing = ui.is_editing(self.id);
        let is_needed = is_editing && (is_small || !text.is_empty());
        let is_open = is_needed && usual < ROOMY * ui.look.type_scale;
        let open = ui.ease_bool(Id::new(self.id).part("open"), is_open, row);
        let (mut rest, mut beside) = (row, row);
        let field = rest.cut_right(usual + (row.w - usual) * open);
        rest.w = (rest.w - GAP).max(0.0);
        beside.w = row.w - usual - GAP;
        Row {
            beside,
            seen: rest,
            field,
            is_button: is_small && open == 0.0 && !is_open,
        }
    }

    /// Shows the field with its text, and what that was read as.
    pub fn show(&self, ui: &mut Ui, row: &Row, text: &str, reading: Option<Reading>) -> Typed {
        if row.field.w < LEAST * ui.look.type_scale && !row.is_button {
            // Nothing in it fits before it is open.
            return ui.clipped(row.field, |ui| self.show_whole(ui, row, text, reading));
        }
        self.show_whole(ui, row, text, reading)
    }

    fn show_whole(&self, ui: &mut Ui, row: &Row, text: &str, reading: Option<Reading>) -> Typed {
        let area = row.field;
        if row.is_button {
            ui.canvas.rounded(area, 9.0, ui.look.fill);
            let button = ui.icon_button((self.id, "open"), area, self.icon, 14.0, true);
            ui.tip(&button, area, self.name);
            if button.clicked {
                ui.edit(self.id, text);
                ui.redraw_everything();
            }
            return Typed {
                text: None,
                done: false,
            };
        }
        let look = ui.look;
        let usual = Field::default();
        let style = look.text(usual.size).lines(1);
        let mut inner = area.inset_xy(3.0, 3.0);
        let whole = inner.w;
        let button = match &reading {
            Some(Ok(_)) => {
                // What is typed needs the room more than a word.
                let width = ui.button_width(self.verb.0);
                let fits = width <= inner.w * 0.25;
                Some(inner.cut_right(if fits { width } else { 28.0 }))
            }
            _ => None,
        };
        // The icon and the edges need the rest.
        let room = (inner.w - 38.0).max(0.0);
        let hint = ui.fitting(self.hints, &style, room);
        let said = match &reading {
            Some(Ok(words)) => words.iter().map(String::as_str).collect(),
            Some(Err(missing)) => vec![*missing],
            None => vec![],
        };
        let small = look.dim(10.5).digits().align(Align::Right);
        let typed = ui.canvas.measure(text, &style, f32::MAX).w + 4.0;
        let most = room - typed.min(room * 0.45);
        let said = ui.fitting(&said, &small, most);
        let said_width = ui.canvas.measure(said, &small, f32::MAX).w.ceil();
        let place = inner.cut_right(said_width.min(most) + 7.0);
        let field = Field {
            hint,
            icon: Some(self.icon),
            end: if reading.is_some() {
                whole - inner.w
            } else {
                0.0
            },
            ..usual
        };
        let edited = ui.named(self.name, "", |ui| ui.field(self.id, area, text, field));
        if edited.text.is_some() {
            ui.redraw_everything();
        }
        let place = Rect {
            w: place.w - 7.0,
            ..place
        };
        ui.text(place, said, &small);
        let clicked = button.is_some_and(|place| {
            let id = Id::new(self.id).part("done");
            word_button(ui, id, place, self.verb, Tone::Accent)
        });
        Typed {
            text: edited.text,
            done: edited.entered || clicked,
        }
    }
}
