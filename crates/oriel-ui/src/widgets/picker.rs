//! Picking a colour by eye.

use crate::{
    Event, Id, Key, Pointer, Response, Ui,
    spoken::{Kind, Number},
};
use oriel_draw::{Color, Icon, Paint, Picture, Pixmap, Point, Rect, Shape};

/// Distance between the parts.
const GAP: f32 = 10.0;
/// Space around all of them, enough for the rings at their edges.
const SIDE: f32 = 12.0;
const ABOVE: f32 = 4.0;
const BELOW: f32 = 12.0;
/// How high the area with the shades can be.
const FIELD: (f32, f32) = (48.0, 92.0);
/// With less than this for the shades, there is one line of colours to begin with.
const ENOUGH: f32 = 72.0;
/// Height of the bar with the hues.
const BAR: f32 = 12.0;
/// Radius of the ring that shows what is picked.
const RING: f32 = 8.0;
/// Size of a colour to begin with, and the least distance from one to the next.
const DOT: f32 = 18.0;
const PITCH: f32 = 26.0;

/// Height of the line with the code, which is right above a picker.
const CODE: f32 = 35.0;
/// How far the lines of a list are at least from what is above and below them.
const MARGIN: f32 = 5.0;

/// A colour to begin with, and where it comes from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Start {
    pub color: Color,
    pub name: &'static str,
}

/// How a picker makes use of its place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Plan {
    /// Height of the area with the shades.
    field: f32,
    /// How many colours to begin with are side by side, and in how many lines.
    across: usize,
    lines: usize,
}

impl Plan {
    /// Fits a picker with some colours to begin with into a place, as far as possible.
    pub fn new(width: f32, room: f32, starts: usize) -> Self {
        let across = (((width - DOT) / PITCH) as usize + 1).max(1);
        let field = |lines: usize| {
            let dots = PITCH * lines as f32 - (PITCH - DOT);
            room - ABOVE - GAP - BAR - GAP - dots - BELOW
        };
        let lines = match starts.div_ceil(across) {
            0 | 1 => 1,
            _ if field(2) < ENOUGH => 1,
            _ => 2,
        };
        Self {
            field: field(lines).clamp(FIELD.0, FIELD.1).round(),
            across,
            lines,
        }
    }

    pub fn height(&self) -> f32 {
        let dots = PITCH * self.lines as f32 - (PITCH - DOT);
        ABOVE + self.field + GAP + BAR + GAP + dots + BELOW
    }
}

/// The picker of a colour, from when it opens until it is closed and out of sight.
#[derive(Default)]
pub(crate) struct Picker {
    open: bool,
    /// How much of it there is, from 0 to 1.
    there: f32,
    /// Where that begins which should be seen with it, from the top of its row.
    from: f32,
    /// Whether all of it was in sight once.
    seen: bool,
    /// Whether the keyboard acts on something in it.
    keyed: bool,
    plan: Plan,
    /// Hue in degrees, then saturation and brightness. The colour itself does not say
    /// which hue a grey has, or how strong black is.
    shade: [f32; 3],
    /// The colour that this stands for.
    color: Color,
    /// The one from before, until that has changed.
    before: Option<Color>,
    /// All shades of a hue as they were drawn last, with that hue at its strongest.
    drawn: Option<(Color, Picture)>,
    pub(crate) frame: u32,
}

impl Picker {
    /// Takes in which colour it is now.
    fn follow(&mut self, color: Color) {
        if self.color == color {
            self.before = None;
        } else if self.before != Some(color) {
            self.go_to(color);
        }
    }

    fn go_to(&mut self, color: Color) {
        let [hue, saturation, brightness] = color.to_hsv();
        let shade = &mut self.shade;
        if saturation > 0.0 {
            shade[0] = hue;
        }
        if brightness > 0.0 {
            shade[1] = saturation;
        }
        shade[2] = brightness;
        (self.color, self.before) = (color, None);
    }

    /// What should be seen of a row, or also of the one above it.
    fn with_line(&self, row: Rect) -> Rect {
        Rect::new(row.x, row.y + self.from, row.w, row.h - self.from)
    }

    /// The hue at its strongest.
    fn pure(&self) -> Color {
        Color::from_hsv(self.shade[0], 1.0, 1.0)
    }

    /// All shades of the hue, in a picture of some size.
    fn shades(&mut self, width: usize, height: usize) -> Picture {
        let pure = self.pure();
        let known = self.drawn.take().filter(|(hue, picture)| {
            let pixels = picture.pixels();
            *hue == pure && (pixels.width(), pixels.height()) == (width, height)
        });
        let picture = known.map_or_else(|| shades(pure, width, height), |(_, picture)| picture);
        self.drawn = Some((pure, picture.clone()));
        picture
    }
}

/// Every saturation of a colour from the left to the right, and every brightness from the
/// bottom to the top.
fn shades(pure: Color, width: usize, height: usize) -> Picture {
    let share = |at: usize, length: usize| at as f32 / length.saturating_sub(1).max(1) as f32;
    // There are 8 more bits for every part than a pixel has.
    let part = |channel: u8, strong: f32| {
        let missing = strong * (255.0 - f32::from(channel));
        ((255.0 - missing) * 256.0).round() as u32
    };
    let brightest: Vec<[u32; 3]> = (0..width)
        .map(|x| [pure.r, pure.g, pure.b].map(|channel| part(channel, share(x, width))))
        .collect();
    let mut pixels = Vec::with_capacity(width * height);
    for y in 0..height {
        let bright = (256.0 * (1.0 - share(y, height))).round() as u32;
        pixels.extend(brightest.iter().map(|parts| {
            let [r, g, b] = parts.map(|part| (part * bright + 0x8000) >> 16);
            0xFF00_0000 | r << 16 | g << 8 | b
        }));
    }
    Picture::new(Pixmap::from_pixels(width, height, pixels))
}

impl Ui<'_> {
    /// How much room the picker of a colour takes up below its line. It grows and shrinks
    /// when that is clicked, and is forgotten as soon as nobody asks for this.
    pub(crate) fn picker_height(&mut self, id: Id) -> f32 {
        let frame = self.memory.frame;
        let Some(picker) = self.memory.pickers.get_mut(&id) else {
            return 0.0;
        };
        picker.frame = frame;
        let (open, height) = (picker.open, picker.plan.height());
        let area = self.sight();
        let there = self.ease_from(id.part("open"), 0.0, f32::from(open), 0.2, area);
        if !open && there == 0.0 && self.is_painting() {
            self.memory.pickers.remove(&id);
        } else if let Some(picker) = self.memory.pickers.get_mut(&id) {
            picker.there = there;
        }
        height * there
    }

    /// What should not fade in a list while the picker in one of its rows is open, and how
    /// much that counts.
    pub(crate) fn around_picker(&self, id: Id, row: Rect) -> Option<(Rect, f32)> {
        let picker = self.memory.pickers.get(&id)?;
        let area = picker.with_line(row).inset_xy(0.0, MARGIN);
        Some((area, picker.there))
    }

    /// Closes the picker that is open when Escape is pressed.
    pub(crate) fn leave_picker(&mut self) {
        let Some(Event::Key {
            key: Key::Escape, ..
        }) = self.event
        else {
            return;
        };
        let mut pickers = self.memory.pickers.iter_mut();
        if let Some((id, picker)) = pickers.find(|(_, picker)| picker.open) {
            picker.open = false;
            if picker.keyed {
                self.memory.focus = Some(id.part("swatch"));
            }
            self.event = None;
        }
    }

    /// Shows a colour. A click opens its picker and closes any other, or closes it.
    pub(crate) fn swatch(&mut self, id: Id, area: Rect, color: Color) {
        let look = self.look;
        let open = self.memory.pickers.get(&id);
        let mut open = open.is_some_and(|picker| picker.open);
        let picker = id;
        let id = id.part("swatch");
        let mut response = self.interact(id, area);
        self.focusable(id, area, &mut response);
        self.point_with(&response, Pointer::Hand);
        if response.clicked {
            self.turn_picker(picker, open);
            open = !open;
        }
        let lit = self.ease_bool(id, response.hovered || open, area);
        let turned = self.ease_bool(id.part("turned"), open, area);
        let body = area.inset(if response.held { 0.5 } else { 0.0 });
        let radius = 7.0;
        self.canvas.rounded(body, radius, color);
        let edge = look.line.mix(look.text.faded(0.6), lit);
        let shape = Shape::Rounded(body, radius.into());
        self.canvas.outline(shape, 1.0, edge);
        for (icon, there) in [(Icon::CaretDown, 1.0 - turned), (Icon::CaretUp, turned)] {
            let color = color.readable().faded(there * (0.6 + 0.3 * lit));
            let arrow = body.centered(10.0, 10.0);
            self.canvas.icon(arrow, icon, look.icons, color);
        }
        self.focus_ring(&response, area, radius);
        self.on_or_off(&response, open);
        self.label(&response, "Pick a colour");
        if !open {
            self.tip(&response, area, "Pick a colour");
        }
    }

    /// Opens a picker, or closes it if it is `open`.
    fn turn_picker(&mut self, id: Id, open: bool) {
        for picker in self.memory.pickers.values_mut() {
            picker.open = false;
        }
        if !open {
            let picker = self.memory.pickers.entry(id).or_default();
            (picker.open, picker.seen) = (true, false);
            picker.frame = self.memory.frame;
        }
        self.redraw(self.sight());
    }

    /// Picks a colour in a row, so far below its top: its saturation and brightness on an
    /// area, its hue on a bar, or one of a few to begin with. Returns it when it is another
    /// one. There is nothing unless the swatch was clicked.
    pub(crate) fn picker(
        &mut self,
        id: Id,
        row: Rect,
        above: f32,
        color: Color,
        starts: impl FnOnce() -> Vec<Start>,
    ) -> Option<Color> {
        let mut picker = self.memory.pickers.remove(&id)?;
        let mut next = None;
        // While it closes, there is only something to look at.
        if picker.open || self.is_painting() {
            let starts = starts();
            let mut area = row.inset_xy(SIDE, 0.0);
            area.cut_top(above);
            let sight = self.sight().h;
            let below = |kept: f32| Plan::new(area.w, sight - kept, starts.len());
            // Where there is little room, only the line with the code stays in sight.
            let is_tight = above + below(above).height() > sight;
            let kept = if is_tight { above.min(CODE) } else { above };
            let plan = below(kept);
            // The line above it may be about this colour.
            let fits = 2.0 * above + plan.height() <= sight;
            picker.from = if fits { -above } else { above - kept };
            if picker.plan != plan {
                picker.plan = plan;
                self.redraw(self.sight());
            }
            let there = (area.h / plan.height()).min(1.0);
            let ((), keyed) = self.with_keys(|ui| {
                let picker = &mut picker;
                ui.group(id.part("picker"), Kind::Group, "Colour", area, |ui| {
                    ui.clipped(row, |ui| {
                        ui.faded(there, |ui| next = ui.pick(id, area, picker, color, &starts));
                    });
                });
            });
            if !self.is_painting() {
                picker.keyed = keyed;
            } else if picker.open && !picker.seen {
                picker.seen = there >= 1.0;
                let mut shown = picker.with_line(row);
                shown.h = shown.h.min(sight);
                self.memory.arrival = Some(shown);
            }
        }
        self.memory.pickers.insert(id, picker);
        next
    }

    fn pick(
        &mut self,
        id: Id,
        area: Rect,
        picker: &mut Picker,
        color: Color,
        starts: &[Start],
    ) -> Option<Color> {
        picker.follow(color);
        let plan = picker.plan;
        let place = |y: f32, h: f32| Rect::new(area.x, area.y + y, area.w, h);
        let field = place(ABOVE, plan.field);
        let bar = place(ABOVE + plan.field + GAP, BAR);
        let dots = place(ABOVE + plan.field + GAP + BAR + GAP, 0.0);
        let mut next = None;
        if self.pick_shade(id.part("shade"), field, picker)
            | self.pick_hue(id.part("hue"), bar, picker)
        {
            let [hue, saturation, brightness] = picker.shade;
            next = Some(Color::from_hsv(hue, saturation, brightness));
        }
        if let Some(start) = self.pick_start(id, dots, plan, color, starts) {
            picker.go_to(start);
            next = Some(start);
        }
        let next = next?;
        (picker.color, picker.before) = (next, Some(color).filter(|color| *color != next));
        // Another hue of a grey is the same colour, but its shades are others.
        self.redraw(area);
        picker.before.map(|_| next)
    }

    /// The area with all shades of a hue. Returns whether another one was picked.
    fn pick_shade(&mut self, id: Id, area: Rect, picker: &mut Picker) -> bool {
        let mut response = self.interact(id, area);
        self.focusable(id, area, &mut response);
        self.point_with(&response, Pointer::Hand);
        self.label(&response, "Saturation");
        let more = id.part("brightness");
        self.describe(more, Kind::Slider, area);
        self.about(more, |part| part.name = "Brightness".into());
        let [_, saturation, brightness] = &mut picker.shade;
        let mut moved = false;
        for (id, share) in [(id, &mut *saturation), (more, &mut *brightness)] {
            if let Some(to) = self.slides(id, Number::percent(*share)) {
                *share = to / 100.0;
                moved = true;
            }
        }
        if let Some((x, y)) = self.pulled(id, area, &response) {
            (*saturation, *brightness) = (x, 1.0 - y);
            moved = true;
        }
        let arrows = [Key::Left, Key::Right, Key::Up, Key::Down];
        if let Some((x, y)) = self.arrow(&response, &arrows) {
            *saturation = (*saturation + x / 100.0).clamp(0.0, 1.0);
            *brightness = (*brightness - y / 100.0).clamp(0.0, 1.0);
            moved = true;
        }
        let at = Point::new(
            area.x + *saturation * area.w,
            area.bottom() - *brightness * area.h,
        );
        if self.is_painting() {
            let radius = 8.0;
            let size = self.canvas.pixels(area);
            let picture = picker.shades(size.width(), size.height());
            self.canvas.film(area, radius, &picture);
            let shape = Shape::Rounded(area, radius.into());
            self.canvas.outline(shape, 1.0, self.look.line);
            self.focus_ring(&response, area, radius);
            self.handle(at, picker.color);
        }
        moved
    }

    /// The bar with all hues. Returns whether another one was picked.
    fn pick_hue(&mut self, id: Id, area: Rect, picker: &mut Picker) -> bool {
        // It is easier to hit than it looks.
        let place = area.inset_xy(0.0, -GAP / 2.0);
        let mut response = self.interact(id, place);
        self.focusable(id, place, &mut response);
        self.point_with(&response, Pointer::Hand);
        let radius = area.h / 2.0;
        let line = area.inset_xy(radius, 0.0);
        self.label(&response, "Hue");
        let hue = &mut picker.shade[0];
        let degrees = Number {
            now: hue.round(),
            least: 0.0,
            most: 360.0,
            step: 1.0,
        };
        let mut moved = false;
        if let Some(to) = self.slides(id, degrees) {
            *hue = to;
            moved = true;
        }
        if let Some((x, _)) = self.pulled(id, line, &response) {
            *hue = 360.0 * x;
            moved = true;
        }
        if let Some((x, _)) = self.arrow(&response, &[Key::Left, Key::Right]) {
            *hue = (hue.round() + x).clamp(0.0, 360.0);
            moved = true;
        }
        let at = Point::new(line.x + line.w * *hue / 360.0, area.center().y);
        if self.is_painting() {
            let hues: [Color; 7] =
                std::array::from_fn(|step| Color::from_hsv(60.0 * step as f32, 1.0, 1.0));
            let paint = Paint::horizontal(line, &hues);
            self.canvas.rounded(area, radius, paint);
            self.focus_ring(&response, area, radius);
            self.handle(at, picker.pure());
        }
        moved
    }

    /// Colours to begin with. Returns the one that was clicked.
    fn pick_start(
        &mut self,
        id: Id,
        area: Rect,
        plan: Plan,
        color: Color,
        starts: &[Start],
    ) -> Option<Color> {
        let look = self.look;
        // The last one of a full line is right below the end of the bar.
        let pitch = (area.w - DOT) / (plan.across.max(2) - 1) as f32;
        let mut picked = None;
        for (index, start) in starts.iter().take(plan.across * plan.lines).enumerate() {
            let (line, column) = (index / plan.across, index % plan.across);
            let place = Rect::new(
                area.x + column as f32 * pitch,
                area.y + line as f32 * PITCH,
                DOT,
                DOT,
            );
            let id = id.part(("start", index));
            let around = place.inset((DOT - PITCH) / 2.0);
            let mut response = self.interact(id, around);
            self.focusable(id, around, &mut response);
            self.point_with(&response, Pointer::Hand);
            let lit = self.ease_bool(id, response.hovered, around);
            let chosen = self.ease_bool(id.part("chosen"), start.color == color, around);
            let body = place.inset(if response.held { 0.5 } else { -lit });
            let radius = body.h / 2.0;
            self.exactly(|ui| ui.canvas.rounded(body, radius, start.color));
            let shape = Shape::Rounded(body, radius.into());
            self.canvas.outline(shape, 1.0, look.line);
            if chosen > 0.0 {
                let frame = place.inset(-3.0);
                let shape = Shape::Rounded(frame, (frame.h / 2.0).into());
                self.canvas.outline(shape, 1.5, look.text.faded(chosen));
            }
            self.focus_ring(&response, place, DOT / 2.0);
            self.on_or_off(&response, start.color == color);
            self.tip(&response, place, start.name);
            if response.clicked {
                picked = Some(start.color);
            }
        }
        picked
    }

    /// Where the pointer pulls something on an area to, from 0 to 1 across and down. It
    /// can go on beyond the edges.
    fn pulled(&mut self, id: Id, area: Rect, response: &Response) -> Option<(f32, f32)> {
        if response.pressed.is_some() {
            self.memory.grip = Some((id, area));
        }
        let moves = matches!(self.event, Some(Event::Pressed { .. } | Event::Moved(_)));
        let at = response.drag.filter(|_| moves)?;
        // What is picked may change the panel, and the area would run away.
        let grip = self.memory.grip.filter(|(gripped, _)| *gripped == id);
        let area = grip.map_or(area, |(_, grip)| grip);
        let share = |at: f32, from: f32, length: f32| ((at - from) / length).clamp(0.0, 1.0);
        Some((share(at.x, area.x, area.w), share(at.y, area.y, area.h)))
    }

    /// How far one of some arrow keys goes, to the right and down: one step, or ten with
    /// Shift.
    fn arrow(&mut self, response: &Response, keys: &[Key]) -> Option<(f32, f32)> {
        let Some(Event::Key { key, held }) = self.event else {
            return None;
        };
        if !response.focused || !keys.contains(&key) {
            return None;
        }
        self.event = None;
        let far = if held.shift { 10.0 } else { 1.0 };
        Some(match key {
            Key::Left => (-far, 0.0),
            Key::Right => (far, 0.0),
            Key::Up => (0.0, -far),
            _ => (0.0, far),
        })
    }

    /// Shows what is picked.
    fn handle(&mut self, at: Point, color: Color) {
        let body = Rect::new(at.x - RING, at.y - RING, 2.0 * RING, 2.0 * RING);
        self.exactly(|ui| {
            let shape = Shape::Rounded(body, RING.into());
            ui.canvas.shadow(shape, 3.0, Color::BLACK.faded(0.45));
            ui.canvas.circle(at, RING, Color::WHITE);
            ui.canvas.circle(at, RING - 2.0, color);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Button, Modifiers, bench::Bench, spoken::Wish};

    const LINE: f32 = 30.0;
    const WIDTH: f32 = 224.0;
    /// Everything between the edges of the parts.
    const INNER: f32 = WIDTH - 2.0 * SIDE;
    const RED: Color = Color::rgb(255, 0, 0);
    const GREY: Color = Color::rgb(128, 128, 128);

    fn id_of(index: usize) -> Id {
        Id::new(index)
    }

    /// Two colours, one below the other, with their pickers.
    struct Desk {
        bench: Bench,
        colors: [Color; 2],
    }

    impl Desk {
        fn new(color: Color) -> Self {
            let mut desk = Self {
                bench: Bench::new(WIDTH as usize, 600),
                colors: [color, Color::WHITE],
            };
            desk.paint();
            desk
        }

        fn page(ui: &mut Ui, colors: &mut [Color; 2]) {
            let mut y = 0.0;
            for (index, color) in colors.iter_mut().enumerate() {
                let id = id_of(index);
                let height = LINE + ui.picker_height(id);
                let row = Rect::new(0.0, y, WIDTH, height);
                ui.swatch(id, Rect::new(190.0, y + 4.0, 26.0, 22.0), *color);
                let starts = || {
                    let start = |color, name| Start { color, name };
                    vec![start(RED, "Red"), start(GREY, "Grey")]
                };
                if let Some(next) = ui.picker(id, row, LINE, *color, starts) {
                    *color = next;
                }
                y += height;
            }
        }

        fn send(&mut self, event: Event) {
            let Self { bench, colors } = self;
            let mut page = |ui: &mut Ui| {
                ui.leave_picker();
                Self::page(ui, colors);
            };
            bench.send(event, &mut page);
            bench.settle(&mut page);
            self.paint();
        }

        fn paint(&mut self) {
            let Self { bench, colors } = self;
            bench.paint(|ui| Self::page(ui, colors));
        }

        /// Waits until nothing moves.
        fn rest(&mut self) {
            for _ in 0..40 {
                self.bench.now += 0.02;
                self.paint();
            }
        }

        fn move_to(&mut self, x: f32, y: f32) {
            self.send(Event::Moved(Point::new(x, y)));
        }

        fn press(&mut self, x: f32, y: f32) {
            self.move_to(x, y);
            let (button, held) = (Button::Primary, Modifiers::default());
            let clicks = 1;
            self.send(Event::Pressed {
                button,
                clicks,
                held,
            });
        }

        fn click(&mut self, x: f32, y: f32) {
            self.press(x, y);
            self.send(Event::Released(Button::Primary));
        }

        /// Clicks on one of the swatches, wherever it is.
        fn turn(&mut self, index: usize) {
            let y = if index == 0 {
                0.0
            } else {
                self.height(0) + LINE
            };
            self.click(200.0, y + 15.0);
        }

        fn key(&mut self, key: Key, shift: bool) {
            let held = Modifiers {
                shift,
                ..Modifiers::default()
            };
            self.send(Event::Key { key, held });
        }

        /// How much of a picker there is right now.
        fn height(&mut self, index: usize) -> f32 {
            let heights = |ui: &mut Ui| [0, 1].map(|index| ui.picker_height(id_of(index)));
            self.bench.paint(heights)[index]
        }

        fn plan(&self) -> Plan {
            self.bench.memory.pickers[&id_of(0)].plan
        }

        /// The middle of the bar with the hues.
        fn bar(&self) -> f32 {
            LINE + ABOVE + self.plan().field + GAP + BAR / 2.0
        }
    }

    /// With the first picker open.
    fn open(color: Color) -> Desk {
        let mut desk = Desk::new(color);
        desk.turn(0);
        desk.rest();
        desk
    }

    #[test]
    fn the_corners_have_the_colours_they_stand_for() {
        let picture = shades(Color::rgb(10, 200, 30), 40, 20);
        let at = |x: usize, y: usize| picture.pixels().row(y)[x];
        assert_eq!((at(0, 0), at(39, 0)), (0xFFFF_FFFF, 0xFF0A_C81E));
        assert_eq!((at(0, 19), at(39, 19)), (0xFF00_0000, 0xFF00_0000));
    }

    #[test]
    fn a_colour_follows_the_pointer_beyond_the_edges() {
        let mut desk = open(RED);
        let top = LINE + ABOVE;
        desk.press(SIDE + INNER / 2.0, top + desk.plan().field / 2.0);
        assert_eq!(desk.colors[0], Color::rgb(128, 64, 64));
        desk.move_to(900.0, -50.0);
        assert_eq!(desk.colors[0], RED);
        desk.move_to(-90.0, -50.0);
        assert_eq!(desk.colors[0], Color::WHITE);
        desk.move_to(100.0, 900.0);
        assert_eq!(desk.colors[0], Color::BLACK);
        desk.send(Event::Released(Button::Primary));
        desk.move_to(SIDE + INNER, top);
        assert_eq!(desk.colors[0], Color::BLACK, "nobody pulls");
    }

    #[test]
    fn the_line_with_the_code_does_not_fade() {
        let mut desk = open(RED);
        let mut clear = |above: f32, sight: f32| {
            let row = Rect::new(0.0, 100.0, WIDTH, above + 140.0);
            desk.bench.paint(|ui| {
                ui.clipped(Rect::new(0.0, 0.0, WIDTH, sight), |ui| {
                    ui.picker_height(id_of(0));
                    ui.picker(id_of(0), row, above, RED, Vec::new);
                    ui.around_picker(id_of(0), row).expect("it is open").0
                })
            })
        };
        assert_eq!(clear(70.0, 400.0).y, 30.0 + MARGIN, "also the line above");
        assert_eq!(clear(70.0, 220.0).y, 100.0 + MARGIN);
        let tight = clear(70.0, 160.0);
        assert_eq!(tight.y, 170.0 - CODE + MARGIN);
        assert_eq!(tight.bottom(), 310.0 - MARGIN);
    }

    #[test]
    fn grey_and_black_do_not_forget_their_hue() {
        let blue = Color::rgb(0, 0, 255);
        let mut desk = open(blue);
        let (top, bottom) = (LINE + ABOVE, LINE + ABOVE + desk.plan().field);
        desk.press(SIDE, top + 10.0);
        let grey = desk.colors[0];
        assert!(grey.r == grey.g && grey.g == grey.b);
        desk.move_to(SIDE + INNER, bottom);
        assert_eq!(desk.colors[0], Color::BLACK);
        desk.move_to(SIDE + INNER, top);
        assert_eq!(desk.colors[0], blue);
        // Another hue of a grey is the same grey, but not the same shades.
        desk.move_to(SIDE, top + 10.0);
        desk.send(Event::Released(Button::Primary));
        let bar = desk.bar();
        desk.click(SIDE + BAR / 2.0 + (INNER - BAR) / 3.0, bar);
        assert_eq!(desk.colors[0], grey);
        desk.click(SIDE + INNER - 0.01, top);
        assert_eq!(desk.colors[0], Color::rgb(0, 255, 0));
    }

    #[test]
    fn the_arrow_keys_go_by_one_and_with_shift_by_ten() {
        let mut desk = open(RED);
        // The swatch, and then the shades.
        for _ in 0..2 {
            desk.key(Key::Tab, false);
        }
        desk.key(Key::Left, true);
        assert_eq!(desk.colors[0], Color::from_hsv(0.0, 0.9, 1.0));
        desk.key(Key::Right, false);
        desk.key(Key::Down, true);
        assert_eq!(desk.colors[0], Color::from_hsv(0.0, 0.91, 0.9));
        desk.key(Key::Up, true);
        desk.key(Key::Tab, false);
        for _ in 0..12 {
            desk.key(Key::Right, true);
        }
        desk.key(Key::Left, false);
        assert_eq!(desk.colors[0], Color::from_hsv(119.0, 0.91, 1.0));
    }

    #[test]
    fn a_click_on_a_colour_to_begin_with_takes_it() {
        let mut desk = open(RED);
        let y = desk.bar() + BAR / 2.0 + GAP + DOT / 2.0;
        let across = desk.plan().across;
        let pitch = (INNER - DOT) / (across - 1) as f32;
        desk.click(SIDE + DOT / 2.0 + pitch, y);
        assert_eq!(desk.colors[0], GREY);
    }

    #[test]
    fn it_opens_and_closes_smoothly_and_can_be_interrupted() {
        let mut desk = Desk::new(RED);
        desk.turn(0);
        let mut last = 0.0;
        for _ in 0..5 {
            desk.bench.now += 0.02;
            desk.paint();
            let height = desk.height(0);
            assert!(height > last && height < desk.plan().height());
            last = height;
        }
        desk.turn(0);
        assert!(
            desk.height(0) >= last * 0.9,
            "it turns back from where it is"
        );
        desk.rest();
        assert!(desk.bench.memory.pickers.is_empty(), "nothing is kept");
        desk.turn(0);
        desk.rest();
        assert!(desk.bench.memory.wakes.is_empty(), "it has arrived");
        assert_eq!(desk.height(0), desk.plan().height());
    }

    #[test]
    fn it_is_there_at_once_where_nothing_moves() {
        let mut desk = Desk::new(RED);
        desk.bench.look.pace = 0.0;
        desk.turn(0);
        desk.paint();
        assert_eq!(desk.height(0), desk.plan().height());
    }

    #[test]
    fn only_one_is_open_and_escape_closes_it() {
        let mut desk = open(RED);
        desk.turn(1);
        desk.rest();
        assert_eq!(desk.height(0), 0.0);
        assert!(desk.height(1) > 0.0);
        desk.key(Key::Escape, false);
        desk.rest();
        assert_eq!(desk.height(1), 0.0);
        let left = desk.bench.send(
            Event::Key {
                key: Key::Escape,
                held: Modifiers::default(),
            },
            |ui| {
                ui.leave_picker();
                ui.event.is_some()
            },
        );
        assert!(left, "the next one is for others");
    }

    #[test]
    fn the_keyboard_goes_back_to_the_swatch() {
        let mut desk = Desk::new(RED);
        desk.key(Key::Tab, false);
        desk.key(Key::Enter, false);
        desk.rest();
        assert!(desk.height(0) > 0.0, "it opens without a pointer");
        desk.key(Key::Tab, false);
        desk.key(Key::Escape, false);
        let swatch = id_of(0).part("swatch");
        assert_eq!(desk.bench.memory.focus, Some(swatch));
    }

    #[test]
    fn the_shades_are_drawn_once_for_each_hue() {
        let mut desk = open(RED);
        let mut drawn = || {
            desk.paint();
            let picker = &desk.bench.memory.pickers[&id_of(0)];
            let (_, picture) = picker.drawn.as_ref().expect("it was painted");
            std::ptr::from_ref(picture.pixels())
        };
        assert_eq!(drawn(), drawn());
    }

    #[test]
    fn it_fits_wherever_there_is_room() {
        for width in [250.0, 330.0, 700.0] {
            for room in [114.0, 130.0, 160.0, 220.0, 500.0] {
                let plan = Plan::new(width, room, 20);
                assert!(plan.height() <= room, "{width} by {room}: {plan:?}");
                assert!(plan.across * plan.lines >= 9, "{width} by {room}: {plan:?}");
            }
        }
        assert_eq!(Plan::new(330.0, 500.0, 3).lines, 1);
    }

    #[test]
    fn a_screen_reader_can_use_it() {
        let mut desk = open(RED);
        let mut colors = desk.colors;
        let spoken = desk.bench.describe(|ui| Desk::page(ui, &mut colors));
        let find = |name: &str| {
            let part = spoken.parts.iter().find(|part| part.name == name);
            part.unwrap_or_else(|| panic!("no {name} in\n{spoken}"))
        };
        assert_eq!(find("Hue").number.map(|number| number.most), Some(360.0));
        assert_eq!(find("Red").on, Some(true));
        let (saturation, brightness) = (find("Saturation").id, find("Brightness").id);
        desk.send(Event::Wished(saturation, Wish::Set(0.0)));
        desk.send(Event::Wished(brightness, Wish::Step(-20.0)));
        assert_eq!(desk.colors[0], Color::from_hsv(0.0, 0.0, 0.8));
    }
}
