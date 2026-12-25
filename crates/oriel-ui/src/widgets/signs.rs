//! Draws text with marks, and what stands for its signs.

use super::marked::{Line, Marked};
use crate::{Id, Pointer, Ui, spoken::Kind as What};
use oriel_core::marks::{self, Block, Kind, Part};
use oriel_draw::{Color, Icon, IconStyle, Point, Radii, Rect, Shape};
use std::ops::Range;

/// How round the corners are behind code.
const ROUND: f32 = 4.0;

/// What was done with the boxes in a text.
#[derive(Default)]
pub(crate) struct Boxes {
    /// Where the box is that was clicked.
    pub ticked: Option<Range<usize>>,
    /// Whether the button went down on one.
    pub pressed: bool,
}

impl Marked {
    /// Whether the cursor is in a sign, so that it is shown as it was typed. For a line
    /// across the page, it may also be at the ends.
    fn is_typed(&self, line: &Line, part: &Part) -> bool {
        let Some(at) = self.cursor.and_then(|at| at.checked_sub(line.range.start)) else {
            return false;
        };
        let (start, end) = (part.range.start, part.range.end);
        at > start && at < end || part.kind == Kind::Rule && (start..=end).contains(&at)
    }

    /// Draws what is behind the text.
    pub fn ground(&self, ui: &mut Ui, origin: Point) {
        let color = ui.look.fill;
        for block in self.code() {
            let radii = Radii {
                top_left: if block.opens { ROUND } else { 0.0 },
                top_right: if block.opens { ROUND } else { 0.0 },
                bottom_left: if block.closes { ROUND } else { 0.0 },
                bottom_right: if block.closes { ROUND } else { 0.0 },
            };
            let area = block.area.shifted(origin.x, origin.y);
            ui.canvas.fill(Shape::Rounded(area, radii), color);
        }
        for (line, known) in self.laid_out() {
            for row in &known.code {
                let row = row.shifted(origin.x, origin.y + line.top);
                let row = row.inset_xy(0.0, row.h * 0.06);
                ui.canvas.rounded(row, ROUND.min(row.h / 3.0), color);
            }
        }
    }

    /// The lines of code that follow each other, as far as they are laid out.
    fn code(&self) -> Vec<Code> {
        let width = self.style.and_then(|style| style.width).unwrap_or_default();
        let mut blocks: Vec<Code> = Vec::new();
        for (line, _) in self.laid_out() {
            if line.block == Block::Text {
                continue;
            }
            let area = Rect::new(0.0, line.top, width, line.height);
            let opens = line.block == Block::Open;
            let closes = line.block == Block::Close || line.range.end == self.text.len();
            match blocks.last_mut() {
                Some(last) if !opens && !last.closes && last.area.bottom() == area.y => {
                    last.area = last.area.union(area);
                    last.closes = closes;
                }
                _ => blocks.push(Code {
                    area,
                    opens,
                    closes,
                }),
            }
        }
        blocks
    }

    /// Draws the text, with room where other things are shown for signs.
    pub fn draw(&self, ui: &mut Ui, origin: Point) {
        let look = ui.look;
        let link = self.link_color(ui, origin);
        for (line, known) in self.laid_out() {
            let at = Point::new(origin.x, origin.y + line.top);
            let read = &known.read;
            let words = if read.done || read.quoted {
                look.dim
            } else {
                look.text
            };
            let color = |part: &Part| match part.kind {
                Kind::Sign => Some(look.faint),
                Kind::Words(own) if own.link && !read.done => Some(link),
                Kind::Words(own) if own.struck => Some(look.dim),
                Kind::Words(_) => Some(words),
                Kind::Number => Some(look.dim),
                _ => self.is_typed(line, part).then_some(look.dim),
            };
            let from = Point::new(at.x + known.left, at.y);
            ui.canvas.paragraph(from, &known.paragraph, |offset| {
                let after = read
                    .parts
                    .partition_point(|part| part.range.start <= offset);
                let part = after.checked_sub(1).map(|at| &read.parts[at]);
                let part = part.filter(|part| part.range.contains(&offset));
                part.map_or(Some(words), color)
            });
            for row in &known.struck {
                let row = row.shifted(at.x, at.y);
                let line = Rect::new(row.x, row.center().y, row.w, 1.0);
                ui.canvas.rect(line, look.dim);
            }
        }
    }

    /// The accent colour, as it can be read where the text is.
    fn link_color(&self, ui: &Ui, origin: Point) -> Color {
        let mut links = self.laid_out().filter(|(_, known)| !known.links.is_empty());
        let Some((first, _)) = links.next() else {
            return ui.look.accent;
        };
        let last = links.last().map_or(first, |(line, _)| line);
        let width = self.style.and_then(|style| style.width).unwrap_or_default();
        let height = last.top + last.height - first.top;
        let area = Rect::new(origin.x, origin.y + first.top, width, height);
        ui.legible(ui.look.accent, area, ui.look.card)
    }

    /// Draws what is shown for signs: those of lists and quotes, boxes, and lines across
    /// the page.
    pub fn signs(&self, ui: &mut Ui, id: Id, origin: Point) -> Boxes {
        let mut boxes = Boxes::default();
        let Some(style) = self.style else {
            return boxes;
        };
        let size = style.text.size;
        for (line, known) in self.laid_out() {
            let (x, y) = (origin.x, origin.y + line.top);
            for (part, row) in &known.signs {
                if self.is_typed(line, part) {
                    continue;
                }
                let row = row.shifted(x, y);
                match part.kind {
                    Kind::Bullet => draw_bullet(ui, row, size),
                    Kind::Quote => {
                        let left = row.x + size * 0.1;
                        let bar = Rect::new(left, y, (size * 0.18).round(), line.height);
                        ui.canvas.rect(bar, ui.look.faint);
                    }
                    Kind::Rule => {
                        let width = style.width.unwrap_or(row.w) - (row.x - x);
                        let line = Rect::new(row.x, row.center().y, width, 1.0);
                        ui.canvas.rect(line, ui.look.faint);
                    }
                    Kind::Box { ticked } => {
                        let done = known.done.iter().map(|row| row.shifted(x, y));
                        let done: Vec<Rect> = done.collect();
                        let whole = done.iter().fold(row, |whole, row| whole.union(*row));
                        if !ui.sees(whole) {
                            continue;
                        }
                        let id = id.part(("box", line.key));
                        let response = draw_box(ui, id, row, &done, ticked, size, whole);
                        ui.about(id, |about| {
                            (about.kind, about.on) = (What::Box, Some(ticked));
                            about.name = marks::plain(&self.text[line.range.clone()], Block::Text);
                        });
                        boxes.pressed |= response.pressed.is_some();
                        if response.clicked {
                            let start = line.range.start;
                            boxes.ticked = Some(start + part.range.start..start + part.range.end);
                        }
                    }
                    _ => {}
                }
            }
        }
        boxes
    }
}

/// Lines of code that follow each other.
struct Code {
    area: Rect,
    /// Whether they begin and end there, and do not go on out of sight.
    opens: bool,
    closes: bool,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, bench::Bench, widgets::Field};

    const AREA: Rect = Rect::new(0.0, 0.0, 200.0, 100.0);
    fn field() -> Field<'static> {
        Field {
            lines: true,
            marks: true,
            bare: true,
            size: 12.0,
            ..Field::default()
        }
    }

    /// What a text looks like, with its cursor somewhere.
    fn paint(text: &str, cursor: Option<usize>, field: Field) -> Bench {
        let mut bench = Bench::new(200, 100);
        bench.look.pace = 0.0;
        if let Some(at) = cursor {
            bench.send(Event::Left, |ui| ui.edit_at("text", at));
        }
        bench.paint(|ui| ui.field("text", AREA, text, field));
        bench
    }

    /// How much is painted at a place.
    fn ink(bench: &Bench, x: usize, y: usize) -> u32 {
        bench.target.row(y)[x] >> 24
    }

    /// Where the rows of a text are.
    fn rows(bench: &Bench) -> Vec<Rect> {
        let marked = bench.memory.marked.values().next().unwrap();
        let row = |line: &Line| Rect::new(10.0, 8.0 + line.top, 180.0, line.height);
        marked.laid_out().map(|(line, _)| row(line)).collect()
    }

    #[test]
    fn a_quote_has_a_bar_along_all_of_its_rows() {
        let text = "> so many words that they need another row\n> and\nlast";
        let bench = paint(text, None, field());
        let rows = rows(&bench);
        assert!(rows[0].h > 1.5 * rows[1].h);
        for y in rows[0].y as usize + 1..rows[1].bottom() as usize - 1 {
            assert!(ink(&bench, 12, y) > 40, "at {y}");
        }
        assert_eq!(ink(&bench, 12, rows[2].bottom() as usize - 1), 0);
        // Its sign is there again while the cursor is in it.
        let bench = paint(text, Some(1), field());
        assert_eq!(ink(&bench, 12, rows[0].bottom() as usize - 1), 0);
    }

    #[test]
    fn a_line_goes_across_until_the_cursor_is_in_it() {
        let text = "a\n---\nb";
        let across = |cursor, field| {
            let bench = paint(text, cursor, field);
            let row = rows(&bench)[1];
            let middle = row.center().y as usize;
            (middle - 1..=middle + 1).any(|y| ink(&bench, 150, y) > 40)
        };
        assert!(across(None, field()));
        assert!(across(Some(1), field()) && across(Some(6), field()));
        assert!(![2, 4, 5].into_iter().any(|at| across(Some(at), field())));
        let plain = Field {
            marks: false,
            ..field()
        };
        assert!(!across(None, plain));
    }

    #[test]
    fn boxes_are_read_out_without_marks() {
        // The last one is out of sight.
        let text = ["> - [x] get **milk**", &"\n".repeat(20), "- [ ] `cp` it"].concat();
        let spoken = Bench::new(200, 100).describe(|ui| {
            ui.field("text", AREA, &text, field());
        });
        let boxes = spoken.parts.iter().filter(|part| part.kind == What::Box);
        let boxes: Vec<_> = boxes.map(|part| (&*part.name, part.on)).collect();
        assert_eq!(boxes, [("get milk", Some(true)), ("cp it", Some(false))]);
    }

    #[test]
    fn code_has_something_behind_it() {
        let bench = paint("```\na\n```\n`b` c", None, field());
        let rows = rows(&bench);
        for row in &rows[..3] {
            assert!(ink(&bench, 185, row.center().y as usize) > 0);
        }
        let last = rows[3].center().y as usize;
        assert_eq!(ink(&bench, 185, last), 0);
        assert!(ink(&bench, 11, last) > 0, "{:?}", rows[3]);
        // Nothing seems to end where only the area does.
        let marked = bench.memory.marked.values().next().unwrap();
        let ends = marked.code().into_iter();
        let ends: Vec<_> = ends.map(|code| (code.opens, code.closes)).collect();
        assert_eq!(ends, [(true, true)]);
    }

    #[test]
    fn every_place_is_found_again() {
        let text = "# A *b*\n> - **c** d\n```\n  e\n```\n[f](https://g.h) `i` ~~j~~";
        let mut bench = paint(text, None, field());
        bench.paint(|ui| {
            let (_, mut marked) = ui.memory.marked.drain().next().unwrap();
            for (at, _) in text.char_indices().chain([(text.len(), ' ')]) {
                let cursor = marked.cursor(ui.canvas.fonts(), at);
                let point = Point::new(cursor.x + 0.1, cursor.center().y);
                assert_eq!(marked.offset_at(ui.canvas.fonts(), point), at, "{cursor:?}");
            }
        });
    }
}
