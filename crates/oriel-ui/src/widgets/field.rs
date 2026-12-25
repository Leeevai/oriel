//! Fields for text.

use super::{Draft, Marked, marked::Boxes};
use crate::{
    Editor, Event, Id, Key, Modifiers, Motion, Pointer, Response, Ui,
    spoken::{Kind, Wish},
};
use oriel_core::marks;
use oriel_draw::{Align, Icon, Paragraph, Point, Rect, Shape, TextStyle};
use std::hash::Hash;

/// How long the cursor is shown, and then hidden, in seconds.
const BLINK: f64 = 0.55;
/// How far the cursor can stand out at both ends of a line.
const BESIDE: f32 = 2.0;

/// How a text field looks.
#[derive(Clone, Copy, Debug)]
pub struct Field<'a> {
    /// Shown while there is no text.
    pub hint: &'a str,
    /// The keys that lead there, shown at the right while there is no text and no cursor.
    pub keys: &'a str,
    /// Drawn at the left.
    pub icon: Option<Icon>,
    /// Whether the text can have several lines.
    pub lines: bool,
    /// Whether these can begin with marks for headings, lists and boxes to tick.
    pub marks: bool,
    /// Whether the text can only be read and copied.
    pub fixed: bool,
    /// Whether it is on something that is drawn already, and only the text is shown.
    pub bare: bool,
    /// Whether the text means nothing yet.
    pub unclear: bool,
    /// Size of the text.
    pub size: f32,
    /// How much of its right end is for something else.
    pub end: f32,
}

impl Default for Field<'_> {
    fn default() -> Self {
        Self {
            hint: "",
            keys: "",
            icon: None,
            lines: false,
            marks: false,
            fixed: false,
            bare: false,
            unclear: false,
            size: 12.5,
            end: 0.0,
        }
    }
}

/// What was done with a text field.
#[derive(Clone, Debug, Default)]
pub struct Edited {
    /// The new text, if it was changed.
    pub text: Option<String>,
    /// Whether the Enter key was pressed in a field with one line.
    pub entered: bool,
}

/// The text field that has the cursor.
pub(crate) struct Editing {
    pub(crate) id: Id,
    editor: Editor,
    /// What is being composed at the cursor.
    composing: String,
    /// How far a single line is moved to the left.
    scrolled: f32,
    /// Where the cursor wants to be when it moves up and down.
    column: Option<f32>,
    /// When something last happened. The cursor starts blinking from then.
    touched: f64,
    /// The text as it was last laid out.
    laid_out: Option<Marked>,
    /// Whether the cursor came by itself, and nothing was typed since.
    pub(crate) quiet: bool,
    /// The text, where what is kept is not the text itself.
    pub(crate) draft: Option<Draft>,
}

impl Editing {
    fn new(id: Id, text: &str, now: f64) -> Self {
        Self {
            id,
            editor: Editor::at_end(text),
            composing: String::new(),
            scrolled: 0.0,
            column: None,
            touched: now,
            laid_out: None,
            quiet: false,
            draft: None,
        }
    }

    /// The text with what is being composed in it.
    fn shown(&self, text: &str) -> String {
        let (before, after) = text.split_at(self.editor.cursor());
        [before, &self.composing, after].concat()
    }

    /// Lays out the text, or takes it from the last time.
    fn lay_out(
        &mut self,
        ui: &mut Ui,
        text: &str,
        marks: bool,
        style: &TextStyle,
        width: Option<f32>,
    ) -> Marked {
        let shown = self.shown(text);
        let cursor = Some(self.editor.cursor() + self.composing.len());
        let known = self.laid_out.take();
        Marked::new(ui, known, &shown, marks, cursor, style, width)
    }

    /// Where the cursor is drawn in the laid out text.
    fn cursor(&self, paragraph: &Paragraph) -> Rect {
        paragraph.cursor(self.editor.cursor() + self.composing.len())
    }
}

impl Ui<'_> {
    /// Whether a field has the cursor.
    pub fn is_editing(&self, id: impl Hash) -> bool {
        let id = Id::new(id);
        self.memory
            .editing
            .as_ref()
            .is_some_and(|editing| editing.id == id)
    }

    /// Whether something is typed that can go into a text. The space bar does not, while
    /// it presses the button that the Tab key went to.
    pub(crate) fn writes(&self) -> bool {
        let presses = self.memory.tabbed().is_some();
        match &self.event {
            Some(Event::Typed(text)) => !(presses && text == " "),
            Some(Event::Pasted(_)) => true,
            Some(Event::Composing(text)) => !text.is_empty(),
            _ => false,
        }
    }

    /// Whether letters are typed that nothing waits for. A page with a search field puts
    /// the cursor there.
    pub(crate) fn searches(&self) -> bool {
        let waits = self.memory.editing.is_some() || self.memory.recording.is_some();
        let blank = matches!(&self.event, Some(Event::Typed(text)) if text.trim().is_empty());
        self.writes() && !waits && !blank
    }

    /// Puts the cursor into a field, at the end of its text.
    pub fn edit(&mut self, id: impl Hash, text: &str) {
        self.memory.editing = Some(Editing {
            quiet: true,
            ..Editing::new(Id::new(id), text, self.now())
        });
    }

    /// The same with all of the text selected, so that typing begins with another.
    pub fn edit_all(&mut self, id: impl Hash, text: &str) {
        self.edit(id, text);
        if let Some(editing) = &mut self.memory.editing {
            editing.editor.select(0..text.len());
        }
    }

    /// A field for text. The text itself is kept by whoever calls this.
    pub fn field(&mut self, id: impl Hash, area: Rect, text: &str, field: Field) -> Edited {
        let id = Id::new(id);
        let mut response = self.interact(id, area);
        self.reachable(id, area, &mut response);
        self.point_with(&response, Pointer::Text);
        let wish = self.wished(id, |wish| match wish {
            Wish::Press | Wish::Write(_) | Wish::Select(..) => Some(wish.clone()),
            _ => None,
        });
        if wish.is_some() {
            self.memory.focus = Some(id);
        }
        let wanted =
            response.pressed.is_some() || wish.is_some() || response.focused && !self.is_painting();
        let has_cursor = self
            .memory
            .editing
            .as_ref()
            .is_some_and(|editing| editing.id == id);
        if wanted && !has_cursor {
            self.memory.editing = Some(Editing::new(id, text, self.now()));
            self.redraw(area);
        }
        let editing = self.memory.editing.take_if(|editing| editing.id == id);
        self.tended |= editing.is_some();
        self.about(id, |part| {
            part.kind = Kind::Field {
                lines: field.lines,
                fixed: field.fixed,
            };
            (part.name, part.value) = (field.hint.into(), text.into());
            part.selected = editing.as_ref().map(|editing| editing.editor.ends());
        });

        let look = self.look;
        let radius = (area.h / 2.0).min(9.0);
        if !field.bare {
            let lit = self.ease_bool(id, response.hovered || editing.is_some(), area);
            let color = if field.lines {
                look.card
            } else {
                look.fill.mix(look.fill_strong, lit * 0.6)
            };
            self.canvas.rounded(area, radius, color);
        }
        if editing.is_some() && !field.fixed && !field.bare {
            let shape = Shape::Rounded(area, radius.into());
            let color = if field.unclear {
                look.warning
            } else {
                look.accent
            };
            self.canvas.outline(shape, 1.0, color.faded(0.8));
        }
        let mut inside = area.inset_xy(10.0, if field.lines { 8.0 } else { 0.0 });
        inside.w = (inside.w - field.end).max(0.0);
        if let Some(icon) = field.icon {
            let place = inside.cut_left(15.0).centered(14.0, 14.0);
            self.canvas.icon(place, icon, look.icons, look.dim);
            inside.cut_left(6.0);
        }
        let style = look.text(field.size).lines(if field.lines { 0 } else { 1 });
        let empty = text.is_empty();
        let empty = empty
            && editing
                .as_ref()
                .is_none_or(|editing| editing.composing.is_empty());
        if empty {
            let hint = TextStyle {
                color: look.faint,
                ..style.lines(1)
            };
            let line = Rect {
                h: style.size * style.leading,
                ..inside
            };
            self.text(if field.lines { line } else { inside }, field.hint, &hint);
            if !field.keys.is_empty() && editing.is_none() {
                let keys = TextStyle {
                    size: 0.9 * hint.size,
                    ..hint.align(Align::Right)
                };
                let mut width = |text, style| self.canvas.measure(text, style, inside.w).w;
                if width(field.hint, &hint) + 8.0 + width(field.keys, &keys) <= inside.w {
                    self.text(inside, field.keys, &keys);
                }
            }
        }

        let Some(mut editing) = editing else {
            if field.lines {
                return self.show_lines(id.part("lines"), inside, text, field.marks, &style);
            }
            self.text(inside, text, &style);
            return Edited::default();
        };
        if let Some(Wish::Select(from, to)) = wish {
            editing.editor = Editor::selecting(from, to);
        }
        editing.editor.fit(text);
        if let Some(Wish::Write(new)) = wish.filter(|_| !field.fixed) {
            // As if somebody had selected everything and pasted that.
            editing.editor.select(0..text.len());
            self.event = Some(Event::Pasted(new));
        }
        let (edited, on_box) = if field.lines {
            self.edit_lines(
                &mut editing,
                id.part("lines"),
                inside,
                text,
                &field,
                &response,
            )
        } else {
            let edited = self.edit_line(&mut editing, inside, text, &field, &response);
            (edited, false)
        };
        // Escape leaves the field, and so does a click somewhere else.
        let escape = matches!(
            self.event,
            Some(Event::Key {
                key: Key::Escape,
                ..
            })
        );
        let click = matches!(self.event, Some(Event::Pressed { .. }));
        if escape || click && response.pressed.is_none() && !on_box {
            if escape {
                self.event = None;
                self.memory.focus = None;
            }
            self.redraw(area);
        } else {
            self.memory.editing = Some(editing);
        }
        edited
    }

    fn edit_line(
        &mut self,
        editing: &mut Editing,
        area: Rect,
        text: &str,
        field: &Field,
        response: &Response,
    ) -> Edited {
        let style = self.look.text(field.size).lines(1);
        let laid_out = editing.lay_out(self, text, false, &style, None);
        let paragraph = &laid_out.paragraph;
        // Keep the cursor in sight.
        let cursor = editing.cursor(paragraph);
        let furthest = (paragraph.size().w - area.w + 2.0).max(0.0);
        let least = cursor.x - area.w + 2.0;
        editing.scrolled = editing
            .scrolled
            .max(least)
            .min(cursor.x)
            .clamp(0.0, furthest);
        let origin = Point::new(
            area.x - editing.scrolled,
            area.y + (area.h - cursor.h) / 2.0,
        );

        self.point_at_text(editing, paragraph, text, origin, response);
        let edited = self.change_text(editing, paragraph, text, field, area);
        // The cursor needs a bit of room at both ends.
        self.clipped(area.inset_xy(-BESIDE, 0.0), |ui| {
            ui.draw_text(editing, &laid_out, origin, !field.fixed);
        });
        editing.laid_out = Some(laid_out);
        edited
    }

    /// Shows text with several lines while it does not have the cursor. Its boxes
    /// can be ticked all the same.
    fn show_lines(
        &mut self,
        id: Id,
        area: Rect,
        text: &str,
        marks: bool,
        style: &TextStyle,
    ) -> Edited {
        let known = self.memory.marked.take();
        let marked = Marked::new(self, known, text, marks, None, style, Some(area.w));
        let height = marked.paragraph.size().h;
        let boxes = self.scroll(id, area, height, |ui, whole| {
            let origin = Point::new(whole.x, whole.y);
            marked.draw(ui, origin);
            marked.boxes(ui, id, text, origin, style.size)
        });
        self.memory.marked = Some(marked);
        Edited {
            text: change_box(&mut Editor::default(), text, boxes),
            entered: false,
        }
    }

    /// Returns also whether the button went down on a box.
    fn edit_lines(
        &mut self,
        editing: &mut Editing,
        id: Id,
        area: Rect,
        text: &str,
        field: &Field,
        response: &Response,
    ) -> (Edited, bool) {
        let (marks, style) = (field.marks, self.look.text(field.size).lines(0));
        let laid_out = editing.lay_out(self, text, marks, &style, Some(area.w));
        let paragraph = &laid_out.paragraph;
        // The text that was laid out, before anything changes it.
        let shown = editing.shown(text);
        let before = editing.editor.cursor();
        let wide = area.inset_xy(-BESIDE, 0.0);
        let (mut edited, boxes) = self.scroll(id, wide, paragraph.size().h, |ui, whole| {
            let origin = Point::new(whole.x + BESIDE, whole.y);
            ui.point_at_text(editing, paragraph, text, origin, response);
            let edited = ui.change_text(editing, paragraph, text, field, area);
            ui.draw_text(editing, &laid_out, origin, !field.fixed);
            (edited, laid_out.boxes(ui, id, &shown, origin, style.size))
        });
        editing.laid_out = Some(laid_out);
        if edited.text.is_some() || editing.editor.cursor() != before {
            let text = edited.text.as_deref().unwrap_or(text);
            let laid_out = editing.lay_out(self, text, marks, &style, Some(area.w));
            let cursor = editing.cursor(&laid_out.paragraph);
            self.scroll_to(id, wide, cursor.y, cursor.bottom());
            editing.laid_out = Some(laid_out);
        }
        let on_box = boxes.pressed;
        if editing.composing.is_empty() {
            let changed = change_box(&mut editing.editor, text, boxes);
            edited.text = edited.text.or(changed);
        }
        (edited, on_box)
    }

    /// Places the cursor and selects text with the pointer.
    fn point_at_text(
        &mut self,
        editing: &mut Editing,
        paragraph: &Paragraph,
        text: &str,
        origin: Point,
        response: &Response,
    ) {
        let Some(at) = response.drag else {
            return;
        };
        let at = paragraph
            .offset_at(Point::new(at.x - origin.x, at.y - origin.y))
            .min(text.len());
        match (&self.event, response.pressed) {
            (Some(Event::Pressed { held, .. }), Some(1)) => editing.editor.place(at, held.shift),
            (Some(Event::Pressed { .. }), Some(2)) => editing.editor.select_word(text, at),
            (Some(Event::Pressed { .. }), Some(_)) => editing.editor.select_line(text, at),
            (Some(Event::Moved(_)), _) => editing.editor.place(at, true),
            _ => return,
        }
        editing.column = None;
        editing.touched = self.now();
    }

    /// Changes the text and moves the cursor with the keyboard.
    fn change_text(
        &mut self,
        editing: &mut Editing,
        paragraph: &Paragraph,
        text: &str,
        field: &Field,
        area: Rect,
    ) -> Edited {
        let (lines, marks) = (field.lines, field.marks);
        let mut edited = Edited::default();
        let changes = |event: &mut Event| match event {
            Event::Typed(_) | Event::Pasted(_) | Event::Composing(_) => true,
            Event::Key { key, held } => match key {
                Key::Enter | Key::Backspace | Key::Delete => true,
                Key::Character(letter) => held.shortcut() && !matches!(letter, 'a' | 'c'),
                _ => false,
            },
            _ => false,
        };
        // What would change a text that is only there to read is left for others, and so
        // is what opens a menu.
        let others = self.asks_for_menu();
        let ours = |event: &mut Event| !others && (!field.fixed || !changes(event));
        let Some(event) = self.event.take_if(ours) else {
            return edited;
        };
        let mut changed = text.to_owned();
        let used = match &event {
            Event::Typed(new) | Event::Pasted(new) => {
                let new = new.replace("\r\n", "\n");
                let new = if lines {
                    new
                } else {
                    new.replace(char::is_control, " ")
                };
                editing.editor.insert(&mut changed, &new);
                editing.composing.clear();
                editing.column = None;
                true
            }
            Event::Composing(new) => {
                editing.composing.clone_from(new);
                true
            }
            Event::Key {
                key: Key::Enter,
                held,
            } => {
                if marks && !held.shift {
                    editing.editor.new_line(&mut changed);
                } else if lines {
                    editing.editor.insert(&mut changed, "\n");
                } else {
                    edited.entered = true;
                }
                true
            }
            Event::Key {
                key: Key::Backspace,
                ..
            } if marks && editing.editor.delete_mark(&mut changed) => true,
            Event::Key {
                key: Key::Character(letter),
                held,
            } if held.shortcut() => {
                self.text_shortcut(&mut editing.editor, &mut changed, *letter, held.shift)
            }
            Event::Key { key, held } => {
                move_cursor(editing, paragraph, &mut changed, lines, *key, *held)
            }
            _ => false,
        };
        if used {
            editing.touched = self.now();
            self.redraw(area.inset(-10.0));
            edited.text = (changed != text).then_some(changed);
            editing.quiet &= edited.text.is_none();
        } else {
            self.event = Some(event);
        }
        edited
    }

    fn text_shortcut(
        &mut self,
        editor: &mut Editor,
        text: &mut String,
        letter: char,
        shift: bool,
    ) -> bool {
        let selected = &text[editor.selection()];
        match letter {
            'a' => editor.select(0..text.len()),
            'c' if !selected.is_empty() => self.memory.copied = Some(selected.to_owned()),
            'x' if !selected.is_empty() => {
                self.memory.copied = Some(selected.to_owned());
                editor.insert(text, "");
            }
            'v' => self.memory.wants_paste = true,
            'z' if shift => _ = editor.redo(text),
            'z' => _ = editor.undo(text),
            'y' => _ = editor.redo(text),
            _ => return false,
        }
        true
    }

    fn draw_text(&mut self, editing: &Editing, laid_out: &Marked, origin: Point, cursor: bool) {
        if !self.is_painting() {
            return;
        }
        let paragraph = &laid_out.paragraph;
        let look = self.look;
        let selection = editing.editor.selection();
        for mark in paragraph.marks(selection) {
            self.canvas
                .rect(mark.shifted(origin.x, origin.y), look.accent.faded(0.38));
        }
        let start = editing.editor.cursor();
        for mark in paragraph.marks(start..start + editing.composing.len()) {
            let line = Rect {
                y: mark.bottom() - 1.0,
                h: 1.0,
                ..mark
            };
            self.canvas
                .rect(line.shifted(origin.x, origin.y), look.text);
        }
        laid_out.draw(self, origin);
        if !cursor {
            return;
        }
        let cursor = editing.cursor(paragraph).shifted(origin.x, origin.y);
        // Before the letter behind it, and not on top of that.
        let place = Rect {
            x: cursor.x - 1.0,
            w: 1.5,
            ..cursor
        };
        let place = place.inset_xy(0.0, 1.0);
        let blinks = ((self.now() - editing.touched) / BLINK) as u64;
        if blinks.is_multiple_of(2) {
            self.canvas.rect(place, look.accent);
        }
        self.redraw_at(editing.touched + (blinks + 1) as f64 * BLINK, place);
    }
}

/// Ticks the box that was clicked, or takes that back. Returns the new text.
fn change_box(editor: &mut Editor, text: &str, boxes: Boxes) -> Option<String> {
    let (at, sign) = marks::tick(text, boxes.ticked?)?;
    let mut changed = text.to_owned();
    editor.change(&mut changed, at, sign);
    Some(changed)
}

/// Handles the keys that move the cursor and delete. Returns whether `key` is one.
fn move_cursor(
    editing: &mut Editing,
    paragraph: &Paragraph,
    text: &mut String,
    lines: bool,
    key: Key,
    held: Modifiers,
) -> bool {
    let editor = &mut editing.editor;
    let to_end = cfg!(target_os = "macos") && held.command;
    let column = editing.column.take();
    let motion = match key {
        Key::Left | Key::Backspace if to_end => Motion::LineStart,
        Key::Left | Key::Backspace if held.words() => Motion::WordLeft,
        Key::Left | Key::Backspace => Motion::Left,
        Key::Right | Key::Delete if to_end => Motion::LineEnd,
        Key::Right | Key::Delete if held.words() => Motion::WordRight,
        Key::Right | Key::Delete => Motion::Right,
        Key::Home if held.control => Motion::Start,
        Key::End if held.control => Motion::End,
        Key::Home => Motion::LineStart,
        Key::End => Motion::LineEnd,
        Key::Up if to_end => Motion::Start,
        Key::Down if to_end => Motion::End,
        Key::Up | Key::Down if lines => {
            let cursor = paragraph.cursor(editor.cursor());
            let x = column.unwrap_or(cursor.x);
            let y = cursor.center().y + if key == Key::Up { -cursor.h } else { cursor.h };
            let to = if y < 0.0 {
                0
            } else if y > paragraph.size().h {
                text.len()
            } else {
                paragraph.offset_at(Point::new(x, y))
            };
            editor.place(to, held.shift);
            editing.column = Some(x);
            return true;
        }
        _ => return false,
    };
    if matches!(key, Key::Backspace | Key::Delete) {
        editor.delete(text, motion);
    } else {
        editor.go(text, motion, held.shift);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::Bench;

    const AREA: Rect = Rect::new(0.0, 0.0, 200.0, 60.0);

    /// Sends events to a field and returns its text in the end.
    fn after(lines: bool, start: &str, events: Vec<Event>) -> (String, Bench) {
        let mut bench = Bench::new(200, 60);
        let mut text = start.to_owned();
        let field = Field {
            lines,
            marks: lines,
            ..Field::default()
        };
        bench.click(190.0, 50.0, |ui| ui.field("text", AREA, start, field));
        for event in events {
            let edited = bench.send(event, |ui| ui.field("text", AREA, &text, field));
            text = edited.text.unwrap_or(text);
            bench.paint(|ui| ui.field("text", AREA, &text, field));
        }
        (text, bench)
    }

    fn key(key: Key) -> Event {
        Event::Key {
            key,
            held: Modifiers::default(),
        }
    }

    fn shortcut(letter: char) -> Event {
        let mac = cfg!(target_os = "macos");
        let held = Modifiers {
            command: mac,
            control: !mac,
            ..Modifiers::default()
        };
        Event::Key {
            key: Key::Character(letter),
            held,
        }
    }

    #[test]
    fn a_fixed_text_can_only_be_read_and_copied() {
        let field = Field {
            lines: true,
            fixed: true,
            ..Field::default()
        };
        let mut bench = Bench::new(200, 60);
        let show = |bench: &mut Bench, event: Event| {
            bench.send(event, |ui| {
                let edited = ui.field("text", AREA, "good day", field);
                (edited.text, ui.event.is_some())
            })
        };
        bench.click(190.0, 50.0, |ui| ui.field("text", AREA, "good day", field));
        for event in [
            Event::Typed("x".into()),
            Event::Pasted("x".into()),
            key(Key::Backspace),
            key(Key::Enter),
            shortcut('x'),
            shortcut('v'),
        ] {
            assert_eq!(show(&mut bench, event), (None, true), "others can have it");
        }
        assert_eq!(show(&mut bench, shortcut('a')), (None, false));
        assert_eq!(show(&mut bench, shortcut('c')), (None, false));
        assert_eq!(bench.memory.copied.as_deref(), Some("good day"));
    }

    #[test]
    fn the_keys_for_a_field_are_there_until_it_is_used() {
        let field = Field {
            hint: "Search",
            keys: "Ctrl+F",
            bare: true,
            ..Field::default()
        };
        let mut bench = Bench::new(200, 60);
        let mut seen = |text: &str, width: f32, cursor: bool| {
            let area = Rect { w: width, ..AREA };
            bench.memory.editing = None;
            bench.target.reset(200, 60);
            bench.paint(|ui| {
                if cursor {
                    ui.edit("text", text);
                }
                ui.field("text", area, text, field);
            });
            let right = width as usize - 40..width as usize;
            (0..60).any(|y| bench.target.row(y)[right.clone()].iter().any(|p| *p != 0))
        };
        assert!(seen("", 200.0, false));
        assert!(!seen("a", 200.0, false), "there is a text");
        assert!(!seen("", 200.0, true), "somebody writes");
        assert!(!seen("", 100.0, false), "there is no room");
    }

    #[test]
    fn boxes_are_ticked_with_a_click() {
        let field = Field {
            lines: true,
            marks: true,
            ..Field::default()
        };
        let mut bench = Bench::new(200, 60);
        let text = "# Two\n- [ ] one";
        let show = |text: &'static str| move |ui: &mut Ui| ui.field("text", AREA, text, field).text;
        let (x, y) = (27.0, 35.0);
        let ticked = bench.click(x, y, show(text));
        assert_eq!(ticked.as_deref(), Some("# Two\n- [x] one"));
        assert!(bench.memory.editing.is_none(), "the cursor stays away");
        // With the cursor in the text, it stays there.
        bench.click(120.0, y, show("# Two\n- [x] one"));
        let before = bench.memory.editing.as_ref().unwrap().editor.cursor();
        let back = bench.click(x, y, show("# Two\n- [x] one"));
        assert_eq!(back.as_deref(), Some(text));
        let editing = bench.memory.editing.as_ref().unwrap();
        assert_eq!(editing.editor.cursor(), before);
        // Elsewhere, there are no boxes.
        let plain = Field {
            marks: false,
            ..field
        };
        let mut bench = Bench::new(200, 60);
        let clicked = bench.click(x, y, |ui| ui.field("text", AREA, text, plain).text);
        assert_eq!(clicked, None);
        assert!(bench.memory.editing.is_some());
    }

    #[test]
    fn typing_goes_where_the_cursor_is() {
        let typed = |text: &str| Event::Typed(text.into());
        let events = vec![
            key(Key::Left),
            typed("X"),
            key(Key::Home),
            typed("Y"),
            key(Key::Backspace),
        ];
        assert_eq!(after(false, "ab", events).0, "aXb");
        assert_eq!(
            after(false, "ab", vec![Event::Pasted("1\n2".into())]).0,
            "ab1 2"
        );
        assert_eq!(
            after(true, "ab", vec![Event::Pasted("1\r\n2".into())]).0,
            "ab1\n2"
        );
        assert_eq!(
            after(true, "ab", vec![key(Key::Enter), typed("c")]).0,
            "ab\nc"
        );
        assert_eq!(
            after(true, "- [x] a", vec![key(Key::Enter), typed("b")]).0,
            "- [x] a\n- [ ] b"
        );
    }

    #[test]
    fn the_cursor_moves_between_lines() {
        let events = vec![key(Key::Up), Event::Typed("X".into())];
        assert_eq!(after(true, "one\ntwo", events).0, "oneX\ntwo");
        let events = vec![key(Key::Up), key(Key::Up), Event::Typed("X".into())];
        assert_eq!(after(true, "one\ntwo", events).0, "Xone\ntwo");
    }

    #[test]
    fn shortcuts_copy_cut_paste_and_undo() {
        let (text, bench) = after(false, "all of it", vec![shortcut('a'), shortcut('x')]);
        assert_eq!(
            (text.as_str(), bench.memory.copied.as_deref()),
            ("", Some("all of it"))
        );
        assert!(after(false, "a", vec![shortcut('v')]).1.memory.wants_paste);
        let events = vec![shortcut('a'), Event::Typed("b".into()), shortcut('z')];
        assert_eq!(after(false, "a", events).0, "a");
    }

    #[test]
    fn enter_and_escape_are_told_apart() {
        let mut bench = Bench::new(200, 60);
        let page = |ui: &mut Ui| ui.field("text", AREA, "hello", Field::default());
        assert!(
            !bench.send(key(Key::Enter), page).entered,
            "it has no cursor yet"
        );
        bench.click(20.0, 30.0, page);
        assert!(bench.send(key(Key::Enter), page).entered);
        bench.send(key(Key::Escape), page);
        assert!(bench.memory.editing.is_none());
    }

    #[test]
    fn a_field_has_every_key_for_itself() {
        let mut bench = Bench::new(200, 60);
        let mut text = String::new();
        let mut send = |event: Event| {
            let (pressed, edited) = bench.send(event, |ui| {
                let button = Rect::new(0.0, 0.0, 200.0, 20.0);
                let pressed = ui.button("button", button, "Press", crate::widgets::Tone::Plain);
                if ui.writes() && !ui.is_editing("text") {
                    ui.edit("text", &text);
                }
                let area = Rect::new(0.0, 20.0, 200.0, 40.0);
                (pressed, ui.field("text", area, &text, Field::default()))
            });
            text = edited.text.unwrap_or(std::mem::take(&mut text));
            (pressed, edited.entered, text.clone())
        };
        let typed = |text: &str| Event::Typed(text.into());
        send(key(Key::Tab));
        assert_eq!(send(typed(" ")), (true, false, String::new()), "the button");
        // Letters are not for a button, and what comes after them is not either.
        for letter in ["a", " ", "b"] {
            assert!(!send(typed(letter)).0);
        }
        assert_eq!(send(key(Key::Enter)), (false, true, "a b".into()));
        // The Tab key goes on from there.
        send(key(Key::Tab));
        assert!(send(key(Key::Enter)).0, "it is the button again");
        send(key(Key::Tab));
        send(typed(" "));
        assert_eq!(send(key(Key::Enter)), (false, true, "a b ".into()));
    }

    #[test]
    fn the_cursor_stays_in_sight() {
        let long = "a text that is far too long for the field that it is in, and goes on";
        let (_, bench) = after(false, long, vec![key(Key::End)]);
        assert!(bench.memory.editing.as_ref().unwrap().scrolled > 100.0);
        let (_, bench) = after(false, long, vec![key(Key::End), key(Key::Home)]);
        assert_eq!(bench.memory.editing.as_ref().unwrap().scrolled, 0.0);
    }

    #[test]
    fn composed_text_is_shown_but_not_part_of_the_text() {
        let (text, bench) = after(false, "ab", vec![Event::Composing("ni".into())]);
        assert_eq!(text, "ab");
        assert_eq!(bench.memory.editing.as_ref().unwrap().shown("ab"), "abni");
        let events = vec![Event::Composing("ni".into()), Event::Typed("你".into())];
        let (text, bench) = after(false, "ab", events);
        assert_eq!(text, "ab你");
        assert_eq!(bench.memory.editing.as_ref().unwrap().shown(&text), "ab你");
    }
}
