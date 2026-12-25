//! Draws text with marks, and what stands for its signs.

use super::marked::{Line, Marked};
use crate::{Id, Pointer, Ui, spoken::Kind as What};
use oriel_core::marks::{Kind, Part};
use oriel_draw::{Icon, IconStyle, Point, Rect};
use std::ops::Range;

/// What was done with the boxes in a text.
#[derive(Default)]
pub(crate) struct Boxes {
    /// Where the box is that was clicked.
    pub ticked: Option<Range<usize>>,
    /// Whether the button went down on one.
    pub pressed: bool,
}

impl Marked {
    /// Whether the cursor is in a sign, so that it is shown as it was typed.
    fn has_cursor(&self, line: &Line, part: &Part) -> bool {
        let start = line.range.start;
        self.cursor
            .is_some_and(|at| at > start + part.range.start && at < start + part.range.end)
    }

    /// Draws the text, with room where signs and boxes go.
    pub fn draw(&self, ui: &mut Ui, origin: Point) {
        let look = ui.look;
        for (line, known) in self.laid_out() {
            let at = Point::new(origin.x, origin.y + line.top);
            ui.canvas.paragraph(at, &known.paragraph, |offset| {
                let after = known
                    .parts
                    .partition_point(|part| part.range.start <= offset);
                let part = after.checked_sub(1).map(|at| &known.parts[at]);
                let part = part.filter(|part| part.range.contains(&offset));
                match part.map(|part| part.kind) {
                    Some(Kind::Sign) => Some(look.faint),
                    Some(Kind::Bullet | Kind::Box { .. }) => part
                        .filter(|part| self.has_cursor(line, part))
                        .map(|_| look.text),
                    Some(Kind::Done) => Some(look.dim),
                    Some(Kind::Heading) | None => Some(look.text),
                }
            });
        }
    }

    /// Draws the signs and boxes in front of the items of lists.
    pub fn boxes(&self, ui: &mut Ui, id: Id, origin: Point) -> Boxes {
        let mut boxes = Boxes::default();
        let size = self.style.map_or(0.0, |style| style.text.size);
        for (line, known) in self.laid_out() {
            let mut placed = known.parts.iter().zip(&known.places);
            let Some((part, row)) = placed
                .next()
                .and_then(|(part, rows)| Some((part, rows.first()?)))
                .filter(|(part, _)| !self.has_cursor(line, part))
            else {
                continue;
            };
            let place = |row: &Rect| row.shifted(origin.x, origin.y + line.top);
            let row = place(row);
            let Kind::Box { ticked } = part.kind else {
                if part.kind == Kind::Bullet {
                    draw_bullet(ui, row, size);
                }
                continue;
            };
            let done = placed.next().map_or(&[][..], |(_, rows)| rows.as_slice());
            let done: Vec<Rect> = done.iter().map(place).collect();
            let whole = done.iter().fold(row, |whole, row| whole.union(*row));
            if !ui.sees(whole) {
                continue;
            }
            let id = id.part(("box", line.key));
            let response = draw_box(ui, id, row, &done, ticked, size, whole);
            ui.about(id, |about| {
                (about.kind, about.on) = (What::Box, Some(ticked));
                about.name = self.text[line.range.clone()][part.range.end..]
                    .trim()
                    .into();
            });
            boxes.pressed |= response.pressed.is_some();
            if response.clicked {
                let start = line.range.start;
                boxes.ticked = Some(start + part.range.start..start + part.range.end);
            }
        }
        boxes
    }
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
