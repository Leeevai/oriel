//! Text with marks for headings, lists and boxes to tick, as it is shown.

use crate::{Id, Pointer, Ui, spoken::Kind as What};
use oriel_core::marks::{self, Kind, Part};
use oriel_draw::{Icon, IconStyle, Paragraph, Point, Rect, TextStyle};
use std::{borrow::Cow, ops::Range};

/// Text that was laid out, with what its parts are.
pub(crate) struct Marked {
    key: Id,
    pub paragraph: Paragraph,
    parts: Vec<Part>,
    /// The rows that each part covers, where that matters.
    places: Vec<Vec<Rect>>,
}

/// What was done with the boxes in a text.
#[derive(Default)]
pub(crate) struct Boxes {
    /// Where the box is that was clicked.
    pub ticked: Option<Range<usize>>,
    /// Whether the button went down on one.
    pub pressed: bool,
}

impl Marked {
    /// Lays out `text`, or takes what is `known` if it is the same. With `marks`,
    /// they are read, except for one that has the cursor in it.
    pub fn new(
        ui: &mut Ui,
        known: Option<Self>,
        text: &str,
        marks: bool,
        cursor: Option<usize>,
        style: &TextStyle,
        width: Option<f32>,
    ) -> Self {
        let mut parts = if marks {
            marks::parts(text)
        } else {
            Vec::new()
        };
        parts.retain(|part| match part.kind {
            Kind::Bullet | Kind::Box { .. } => {
                cursor.is_none_or(|at| at <= part.range.start || at >= part.range.end)
            }
            _ => true,
        });
        let text = with_equal_boxes(text, &parts);
        let scale = ui.canvas.scale();
        let numbers = [style.size, width.unwrap_or(-1.0), scale].map(f32::to_bits);
        let fonts = ui.canvas.fonts().version();
        let key = Id::new((&text, marks, numbers, fonts));
        let known = known.filter(|known| known.key == key);
        if let Some(known) = known.filter(|known| known.parts == parts) {
            return known;
        }
        let headings = parts.iter().filter(|part| part.kind == Kind::Heading);
        let bold: Vec<_> = headings.map(|part| part.range.clone()).collect();
        let signs = if marks {
            marks::signs(&text)
        } else {
            Vec::new()
        };
        let fonts = ui.canvas.fonts();
        let paragraph = Paragraph::new(fonts, &text, &bold, &signs, style, width, scale);
        let place = |part: &Part| match part.kind {
            Kind::Sign | Kind::Heading => Vec::new(),
            _ => paragraph.marks(part.range.clone()),
        };
        Self {
            key,
            places: parts.iter().map(place).collect(),
            paragraph,
            parts,
        }
    }

    /// Draws the text, with room where signs and boxes go.
    pub fn draw(&self, ui: &mut Ui, origin: Point) {
        let look = ui.look;
        ui.canvas.paragraph(origin, &self.paragraph, |offset| {
            let after = self
                .parts
                .partition_point(|part| part.range.start <= offset);
            let part = after.checked_sub(1).map(|at| &self.parts[at]);
            let kind = part
                .filter(|part| part.range.contains(&offset))
                .map(|part| part.kind);
            match kind {
                Some(Kind::Sign) => Some(look.faint),
                Some(Kind::Bullet | Kind::Box { .. }) => None,
                Some(Kind::Done) => Some(look.dim),
                Some(Kind::Heading) | None => Some(look.text),
            }
        });
    }

    /// Draws the signs and boxes in front of the items of lists. `size` is that of
    /// the text.
    pub fn boxes(&self, ui: &mut Ui, id: Id, text: &str, origin: Point, size: f32) -> Boxes {
        let mut boxes = Boxes::default();
        let mut names: Vec<&str> = Vec::new();
        let mut placed = self.parts.iter().zip(&self.places).peekable();
        while let Some((part, rows)) = placed.next() {
            let Kind::Box { ticked } = part.kind else {
                if let (Kind::Bullet, Some(row)) = (part.kind, rows.first()) {
                    draw_bullet(ui, row.shifted(origin.x, origin.y), size);
                }
                continue;
            };
            // What it says tells a box from the others, also when lines move.
            let name = text[part.range.end..].lines().next().unwrap_or_default();
            let same = names.iter().filter(|known| **known == name).count();
            names.push(name);
            let Some(row) = rows.first() else {
                continue;
            };
            let row = row.shifted(origin.x, origin.y);
            let done = placed
                .next_if(|(part, _)| part.kind == Kind::Done)
                .map_or(&[][..], |(_, rows)| rows.as_slice());
            let done = done.iter().map(|row| row.shifted(origin.x, origin.y));
            let done: Vec<Rect> = done.collect();
            let whole = done.iter().fold(row, |whole, row| whole.union(*row));
            if !ui.sees(whole) {
                continue;
            }
            let id = id.part((name, same));
            let response = draw_box(ui, id, row, &done, ticked, size, whole);
            ui.about(id, |part| {
                (part.kind, part.on) = (What::Box, Some(ticked));
                part.name = name.trim().into();
            });
            boxes.pressed |= response.pressed.is_some();
            if response.clicked {
                boxes.ticked = Some(part.range.clone());
            }
        }
        boxes
    }
}

/// The text with nothing in its boxes, so that ticking one moves nothing.
fn with_equal_boxes<'a>(text: &'a str, parts: &[Part]) -> Cow<'a, str> {
    let mut text = Cow::Borrowed(text);
    for part in parts {
        if part.kind == (Kind::Box { ticked: true })
            && let Some((at, sign)) = marks::tick(&text, part.range.clone())
        {
            text.to_mut().replace_range(at..at + 1, sign);
        }
    }
    text
}

fn draw_bullet(ui: &mut Ui, row: Rect, size: f32) {
    let center = Point::new(row.x + size * 0.24, row.center().y);
    let color = ui.look.dim;
    ui.canvas.circle(center, size * 0.17, color);
}

/// Draws a box in the room for its mark, and a line through what was `done`.
fn draw_box(
    ui: &mut Ui,
    id: Id,
    row: Rect,
    done: &[Rect],
    ticked: bool,
    size: f32,
    whole: Rect,
) -> crate::Response {
    let look = ui.look;
    let side = (size * 1.25).round();
    let left = row.right() - size * 0.32 - side;
    let place = Rect::new(left, row.center().y - side / 2.0, side, side);
    let target = place.inset_xy(-4.0, -1.0);
    let mut response = ui.interact(id, target);
    ui.focusable(id, target, &mut response);
    ui.point_with(&response, Pointer::Hand);
    let on = ui.ease_bool(id.part("ticked"), ticked, whole.inset(-4.0));
    let lit = ui.ease_bool(id.part("lit"), response.hovered, place);
    if on < 1.0 {
        let color = look.dim.mix(look.text, lit);
        ui.faded(1.0 - on, |ui| {
            ui.canvas
                .icon(place, Icon::Square, IconStyle::Outlined, color);
        });
    }
    if on > 0.0 {
        let grown = place.inset(side * 0.22 * (1.0 - on));
        ui.faded(on, |ui| {
            ui.canvas
                .icon(grown, Icon::CheckSquare, IconStyle::Filled, look.accent);
        });
    }
    for row in done {
        let line = Rect::new(row.x, row.center().y, row.w * on, 1.0);
        ui.canvas.rect(line, look.dim);
    }
    ui.focus_ring(&response, place.inset(1.0), 3.0);
    response
}
