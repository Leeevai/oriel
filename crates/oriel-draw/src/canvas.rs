//! Drawing into a [`Pixmap`].

use crate::{
    Cache, Color, Fonts, Icon, IconStyle, Paint, Paragraph, Path, Picture, Pixmap, Point, PxRect,
    Radii, Rect, Shape, Size, TextStyle,
    paint::{Mapping, Shader, Zoomed},
    pixel,
    shape::{Corner, Shadow, Silhouette},
    text::{Ink, Spot},
};
use std::{mem::take, ops::Range, rc::Rc};
use zeno::Transform;

/// How much of a run of pixels is covered.
#[derive(Clone, Copy)]
enum Cover<'c> {
    /// All of so many pixels.
    Full(usize),
    /// One byte for every pixel.
    Mask(&'c [u8]),
}

impl Cover<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Full(len) => *len,
            Self::Mask(mask) => mask.len(),
        }
    }

    fn part(self, range: Range<usize>) -> Self {
        match self {
            Self::Full(_) => Self::Full(range.len()),
            Self::Mask(mask) => Self::Mask(&mask[range]),
        }
    }
}

/// Where and how strongly a canvas draws. See [`Canvas::save`].
#[derive(Clone, Copy, Debug)]
pub struct State {
    clip: PxRect,
    shift: Point,
    opacity: f32,
    fade: Option<Fade>,
    /// The row of pixels above which everything is as it is, and the one from which on
    /// nothing is left.
    ends: Option<(i32, i32)>,
    /// Whether shapes may start and end between pixels.
    exact: bool,
}

/// What was drawn before something else was [set apart](Canvas::set_apart).
pub struct Apart {
    target: Pixmap,
    state: State,
    /// Where the corner of the new pixels would be.
    corner: Point,
}

/// Distances from the edges of an area over which drawing fades out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(missing_docs)]
pub struct Edges {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

/// Edges at which drawing fades out, with lengths in pixels.
#[derive(Clone, Copy, Debug)]
struct Fade {
    area: PxRect,
    across: (i32, i32),
    down: (i32, i32),
}

impl Fade {
    /// How visible a pixel between `from` and `to` is when the ends fade out
    /// over the two lengths.
    fn at(at: i32, from: i32, to: i32, (start, end): (i32, i32)) -> u32 {
        let share = |distance: i32, length: i32| {
            if distance >= length {
                255
            } else {
                (distance.max(0) * 255 / length) as u32
            }
        };
        share(at - from + 1, start).min(share(to - at, end))
    }

    /// How visible row `y` is.
    fn row(&self, y: i32) -> u32 {
        Self::at(y, self.area.y0, self.area.y1, self.down)
    }

    fn column(&self, x: i32) -> u32 {
        Self::at(x, self.area.x0, self.area.x1, self.across)
    }

    /// Whether it changes anything between two columns of a row. Most of a list is
    /// far from its edges.
    fn touches(&self, y: i32, from: i32, to: i32) -> bool {
        self.row(y).min(self.column(from)).min(self.column(to - 1)) < 255
    }
}

/// Draws into a [`Pixmap`] with positions and sizes in logical units.
pub struct Canvas<'a> {
    target: &'a mut Pixmap,
    cache: &'a mut Cache,
    scale: f32,
    smooth: f32,
    state: State,
}

impl<'a> Canvas<'a> {
    /// Starts drawing. `scale` is the number of device pixels in a logical
    /// unit. Only pixels inside `area` are cleared and drawn, so a small change
    /// costs little even in a large picture.
    pub fn new(target: &'a mut Pixmap, cache: &'a mut Cache, scale: f32, area: PxRect) -> Self {
        let clip = area.intersect(target.bounds());
        target.clear(clip);
        let state = State {
            clip,
            shift: Point::default(),
            opacity: 1.0,
            fade: None,
            ends: None,
            exact: false,
        };
        Self {
            target,
            cache,
            scale,
            smooth: 0.0,
            state,
        }
    }

    /// Device pixels in a logical unit.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// The fonts that text is drawn with.
    pub fn fonts(&mut self) -> &mut Fonts {
        &mut self.cache.fonts
    }

    /// Sets how gradually corners bend, from 0 for circles to 1.
    pub fn set_corner_smoothing(&mut self, smooth: f32) {
        self.smooth = smooth.clamp(0.0, 1.0);
    }

    /// The current [`clip`](Self::clip), [`shift`](Self::shift) and
    /// [`fade`](Self::fade), to go back to with [`restore`](Self::restore).
    pub fn save(&self) -> State {
        self.state
    }

    /// Goes back to an earlier state.
    pub fn restore(&mut self, state: State) {
        self.state = state;
    }

    /// Leaves out everything outside `area` from now on.
    pub fn clip(&mut self, area: Rect) {
        self.state.clip = self.state.clip.intersect(self.pixels(area));
    }

    /// Moves everything drawn from now on.
    pub fn shift(&mut self, dx: f32, dy: f32) {
        self.state.shift.x += dx;
        self.state.shift.y += dy;
    }

    /// Makes everything drawn from now on more transparent.
    pub fn fade(&mut self, opacity: f32) {
        self.state.opacity *= opacity.clamp(0.0, 1.0);
    }

    /// Draws shapes exactly where they are from now on, instead of at the nearest
    /// pixels. Movements are smoother that way, but edges may look soft.
    pub fn set_exact(&mut self, exact: bool) {
        self.state.exact = exact;
    }

    /// A rectangle whose edges are at the nearest pixels.
    pub fn snapped(&self, area: Rect) -> Rect {
        self.units(self.pixels(area))
    }

    /// The rectangle that covers some pixels.
    fn units(&self, at: PxRect) -> Rect {
        let shift = self.state.shift;
        let unit = |pixels: i32| pixels as f32 / self.scale;
        Rect::new(
            unit(at.x0) - shift.x,
            unit(at.y0) - shift.y,
            unit(at.width() as i32),
            unit(at.height() as i32),
        )
    }

    /// Whether anything drawn in `area` could be seen.
    pub fn shows(&self, area: Rect) -> bool {
        self.state.opacity > 0.0 && !self.pixels(area).intersect(self.state.clip).is_empty()
    }

    /// Fades out everything near the edges of `area` from now on.
    pub fn fade_edges(&mut self, area: Rect, edges: Edges) {
        let length = |distance: f32| (distance * self.scale).round() as i32;
        self.state.fade = Some(Fade {
            area: self.pixels(area),
            across: (length(edges.left), length(edges.right)),
            down: (length(edges.top), length(edges.bottom)),
        });
    }

    /// Fades out everything over the last `length` above `bottom` from now on.
    pub fn end_at(&mut self, bottom: f32, length: f32) {
        let row = |y: f32| ((y + self.state.shift.y) * self.scale).round() as i32;
        self.state.ends = Some((row(bottom - length), row(bottom)));
    }

    /// Draws what is in `area` on pixels of its own from now on, until it is
    /// [put back](Self::put_back). It looks as it would in its place.
    pub fn set_apart(&mut self, area: Rect) -> Apart {
        // From there, places are as far between two pixels as they were before, on
        // screens with parts of pixels in a unit, too.
        const EVEN: f32 = 20.0;
        let shift = self.state.shift;
        let even = |at: f32| (at / EVEN).floor() * EVEN;
        let corner = Point::new(even(area.x + shift.x), even(area.y + shift.y));
        // Something may be rounded to the pixel after the last one.
        let length = |end: f32| (end * self.scale).ceil().max(0.0) as usize + 1;
        self.cache.sets_apart = true;
        let mut pixels = take(&mut self.cache.apart);
        pixels.reset(
            length(area.right() + shift.x - corner.x),
            length(area.bottom() + shift.y - corner.y),
        );
        let state = State {
            clip: pixels.bounds(),
            shift: Point::new(shift.x - corner.x, shift.y - corner.y),
            opacity: 1.0,
            fade: None,
            ends: None,
            exact: self.state.exact,
        };
        Apart {
            target: std::mem::replace(self.target, pixels),
            state: std::mem::replace(&mut self.state, state),
            corner,
        }
    }

    /// Puts back what was set apart, `size` times as large and more transparent. What was
    /// drawn at `from` is at `to` then.
    pub fn put_back(&mut self, apart: Apart, from: Point, to: Point, size: f32, opacity: f32) {
        let Apart {
            target,
            state,
            corner,
        } = apart;
        let source = std::mem::replace(self.target, target);
        self.state = state;
        // Where the corner is now, in pixels.
        let shift = self.state.shift;
        let place = |corner: f32, from: f32, to: f32, shift: f32| {
            (to + shift + (corner - from - shift) * size) * self.scale
        };
        let zoomed = Zoomed::new(
            source,
            place(corner.x, from.x, to.x, shift.x),
            place(corner.y, from.y, to.y, shift.y),
            size,
        );
        let area = zoomed.area().intersect(self.state.clip);
        let rows = (area.y0..area.y1).filter(|y| !zoomed.is_empty(*y));
        let rows: Vec<i32> = rows.collect();
        let shader = Shader::Zoomed(zoomed);
        self.fade(opacity);
        for y in rows {
            self.blend(area.x0, y, Cover::Full(area.width()), &shader);
        }
        self.state = state;
        if let Shader::Zoomed(zoomed) = shader {
            self.cache.apart = zoomed.into_pixels();
        }
    }

    /// The device pixels of a rectangle. Its size stays the same wherever it is,
    /// so moving things do not flicker, and nothing gets too thin to see.
    pub fn pixels(&self, area: Rect) -> PxRect {
        let length = |length: f32| match (length * self.scale).round() as i32 {
            0 if length > 0.0 => 1,
            pixels => pixels.max(0),
        };
        let x = ((area.x + self.state.shift.x) * self.scale).round() as i32;
        let y = ((area.y + self.state.shift.y) * self.scale).round() as i32;
        PxRect::new(x, y, x + length(area.w), y + length(area.h))
    }

    /// Fills a rectangle.
    pub fn rect(&mut self, area: Rect, paint: impl Into<Paint>) {
        let shader = self.shader(paint);
        let area = self.pixels(area);
        for y in area.y0..area.y1 {
            self.blend(area.x0, y, Cover::Full(area.width()), &shader);
        }
    }

    /// Fills a rectangle with rounded corners.
    pub fn rounded(&mut self, area: Rect, radii: impl Into<Radii>, paint: impl Into<Paint>) {
        self.fill(Shape::Rounded(area, radii.into()), paint);
    }

    /// Fills a circle.
    pub fn circle(&mut self, center: Point, radius: f32, paint: impl Into<Paint>) {
        let area = Rect::new(
            center.x - radius,
            center.y - radius,
            2.0 * radius,
            2.0 * radius,
        );
        self.rounded(area, radius, paint);
    }

    /// Fills a shape.
    pub fn fill(&mut self, shape: Shape, paint: impl Into<Paint>) {
        let shader = self.shader(paint);
        let silhouette = self.silhouette(shape, 0);
        self.fill_silhouette(&silhouette, &shader);
    }

    /// Draws a line of `width` along the inside of a shape's edge.
    pub fn outline(&mut self, shape: Shape, width: f32, paint: impl Into<Paint>) {
        let shader = self.shader(paint);
        let width = ((width * self.scale).round() as i32).max(1);
        let outer = self.silhouette(shape, 0);
        let inner = self.silhouette(shape, width);
        let (bounds, hole) = (outer.bounds(), inner.bounds());
        let rows = bounds.intersect(self.state.clip);
        let mut cover = take(&mut self.cache.cover);
        let mut cut = take(&mut self.cache.cut);
        cover.resize(bounds.width(), 0);
        cut.resize(hole.width(), 0);
        for y in rows.y0..rows.y1 {
            outer.row(y, &mut cover);
            let empty = inner.row(y, &mut cut);
            // Positions inside the hole, as positions in `cover`.
            let place = |i: usize| (hole.x0 - bounds.x0 + i as i32).clamp(0, cover.len() as i32);
            let (from, to) = (place(empty.start) as usize, place(empty.end) as usize);
            for i in (0..empty.start).chain(empty.end..cut.len()) {
                let at = hole.x0 - bounds.x0 + i as i32;
                if let Some(c) = usize::try_from(at).ok().and_then(|at| cover.get_mut(at)) {
                    *c = c.saturating_sub(cut[i]);
                }
            }
            self.blend(bounds.x0, y, Cover::Mask(&cover[..from]), &shader);
            self.blend(bounds.x0 + to as i32, y, Cover::Mask(&cover[to..]), &shader);
        }
        self.cache.cover = cover;
        self.cache.cut = cut;
    }

    /// Draws a soft shadow around a shape. It reaches `blur` away and leaves
    /// out what the shape itself covers.
    pub fn shadow(&mut self, shape: Shape, blur: f32, color: Color) {
        let silhouette = self.silhouette(shape, 0);
        if color.a == 0 || silhouette.hides(self.state.clip) {
            return;
        }
        let shader = self.shader(color);
        let blur = blur * self.scale;
        let mut body = silhouette.body;
        if matches!(shape, Shape::Notch { .. }) {
            // The notch goes on above the screen, so its top has no shadow.
            body.y0 -= 2 * blur.ceil() as i32;
        }
        let shadow = Shadow::new(body, shape.radius() * self.scale, blur);
        let (bounds, solid) = (shadow.bounds(), silhouette.bounds());
        let rows = bounds.intersect(self.state.clip);
        let mut cover = take(&mut self.cache.cover);
        let mut cut = take(&mut self.cache.cut);
        cover.resize(bounds.width(), 0);
        cut.resize(solid.width(), 0);
        for y in rows.y0..rows.y1 {
            shadow.row(y, &mut cover);
            let hidden = silhouette.row(y, &mut cut);
            let column = |i: usize| solid.x0 - bounds.x0 + i as i32;
            for i in (0..hidden.start).chain(hidden.end..cut.len()) {
                let covered = u32::from(255 - cut[i]);
                if let Some(c) = usize::try_from(column(i))
                    .ok()
                    .and_then(|x| cover.get_mut(x))
                {
                    *c = (u32::from(*c) * covered / 255) as u8;
                }
            }
            // Nothing is drawn where the shape hides all of it.
            let place = |i: usize| column(i).clamp(0, cover.len() as i32) as usize;
            let (from, to) = if hidden.is_empty() {
                (cover.len(), cover.len())
            } else {
                (place(hidden.start), place(hidden.end))
            };
            self.blend(bounds.x0, y, Cover::Mask(&cover[..from]), &shader);
            self.blend(bounds.x0 + to as i32, y, Cover::Mask(&cover[to..]), &shader);
        }
        self.cache.cover = cover;
        self.cache.cut = cut;
    }

    /// Makes what was drawn inside a shape transparent again, so that only
    /// `opacity` of it is left.
    pub fn see_through(&mut self, shape: Shape, opacity: f32) {
        let silhouette = self.silhouette(shape, 0);
        let bounds = silhouette.bounds();
        let area = bounds.intersect(self.state.clip);
        if area.is_empty() {
            return;
        }
        let lost = ((1.0 - opacity.clamp(0.0, 1.0)) * 255.0).round() as u32;
        let mut cover = take(&mut self.cache.cover);
        cover.resize(bounds.width(), 0);
        let columns = (area.x0 - bounds.x0) as usize..(area.x1 - bounds.x0) as usize;
        for y in area.y0..area.y1 {
            let full = silhouette.row(y, &mut cover);
            let row = &mut self.target.row_mut(y as usize)[area.x0 as usize..area.x1 as usize];
            for (pixel, i) in row.iter_mut().zip(columns.clone()) {
                let inside = if full.contains(&i) {
                    255
                } else {
                    u32::from(cover[i])
                };
                *pixel = pixel::scale(*pixel, 255 - lost * inside / 255);
            }
        }
        self.cache.cover = cover;
    }

    /// Fills the inside of a path.
    pub fn fill_path(&mut self, path: &Path, paint: impl Into<Paint>) {
        self.draw_path(paint, |mapping, clip, mask| path.cover(mapping, clip, mask));
    }

    /// Fills what is inside both a path and a shape.
    pub fn fill_path_within(&mut self, path: &Path, shape: Shape, paint: impl Into<Paint>) {
        let shader = self.shader(paint);
        let silhouette = self.silhouette(shape, 0);
        let bounds = silhouette.bounds();
        let clip = self.state.clip.intersect(bounds);
        let mut mask = take(&mut self.cache.mask);
        let mut cover = take(&mut self.cache.cover);
        cover.resize(bounds.width(), 0);
        let area = path.cover(self.mapping(), clip, &mut mask);
        let rows = mask.chunks_exact_mut(area.width().max(1));
        for (row, y) in rows.zip(area.y0..area.y1) {
            let full = silhouette.row(y, &mut cover);
            for (part, at) in row.iter_mut().zip((area.x0 - bounds.x0) as usize..) {
                if !full.contains(&at) {
                    *part = (u32::from(*part) * u32::from(cover[at]) / 255) as u8;
                }
            }
            self.blend(area.x0, y, Cover::Mask(row), &shader);
        }
        self.cache.mask = mask;
        self.cache.cover = cover;
    }

    /// Draws along a path with a round pen that is `width` wide.
    pub fn stroke_path(&mut self, path: &Path, width: f32, paint: impl Into<Paint>) {
        let width = width * self.scale;
        self.draw_path(paint, |mapping, clip, mask| {
            path.trace(width, mapping, clip, mask)
        });
    }

    /// Draws a picture that fills `area`, cutting off what does not fit.
    pub fn picture(&mut self, area: Rect, radii: impl Into<Radii>, picture: &Picture) {
        if !self.shows(area) || picture.is_empty() {
            return;
        }
        let silhouette = self.silhouette(Shape::Rounded(area, radii.into()), 0);
        let body = silhouette.body;
        let (width, height) = (body.width(), body.height());
        // Whatever is this faint has only begun to appear, so there is a next frame. On a
        // page full of pictures, some wait for that.
        if self.state.opacity < 0.2 && self.cache.is_busy(picture, width, height) {
            return;
        }
        let scaled = self.cache.scaled(picture, width, height);
        self.fill_silhouette(&silhouette, &Shader::Copy(scaled, body.x0, body.y0));
    }

    /// Draws a picture that changes its size with every frame. That is quicker
    /// than [`picture`](Self::picture), and a little less sharp.
    pub fn growing_picture(&mut self, area: Rect, radii: impl Into<Radii>, picture: &Picture) {
        if !self.shows(area) || picture.is_empty() {
            return;
        }
        let silhouette = self.silhouette(Shape::Rounded(area, radii.into()), 0);
        let body = silhouette.bounds();
        // Something at most twice as large is kept for many sizes.
        let (width, height) = (body.width(), body.height());
        let larger = width.max(height).next_power_of_two().max(16);
        let side = |length: usize| (length * larger).div_ceil(width.max(height)).max(1);
        let picture = self.cache.scaled(picture, side(width), side(height));
        let area = self.units(body);
        let shader = self.shader(Paint::Stretch { picture, area });
        self.fill_silhouette(&silhouette, &shader);
    }

    /// Draws the middle of a picture as it is, pixel by pixel. That is for a film,
    /// whose pictures come in the right size. One that is too small is scaled.
    pub fn film(&mut self, area: Rect, radii: impl Into<Radii>, picture: &Picture) {
        if !self.shows(area) {
            return;
        }
        let radii = radii.into();
        let silhouette = self.silhouette(Shape::Rounded(area, radii), 0);
        let body = silhouette.bounds();
        let pixels = picture.pixels();
        let over = |has: usize, needs: usize| Some(has.checked_sub(needs)? as i32 / 2);
        let across = over(pixels.width(), body.width());
        let down = over(pixels.height(), body.height());
        let (Some(across), Some(down)) = (across, down) else {
            return self.picture(area, radii, picture);
        };
        let shader = Shader::Copy(picture.clone(), body.x0 - across, body.y0 - down);
        self.fill_silhouette(&silhouette, &shader);
    }

    /// Draws an icon as large as fits in the middle of `area`.
    pub fn icon(&mut self, area: Rect, icon: Icon, style: IconStyle, color: Color) {
        let side = area.w.min(area.h);
        let place = area.centered(side, side);
        if !self.shows(place) {
            return;
        }
        let shader = self.shader(color);
        let place = self.pixels(place);
        let stencil = self.cache.icon(icon, style, place.width());
        for (row, y) in stencil.rows().zip(place.y0 + stencil.top..) {
            self.blend(place.x0 + stencil.left, y, Cover::Mask(row), &shader);
        }
    }

    /// Draws text and returns the area it covers. A single line sits in the
    /// middle of `area`, several lines start at its top.
    pub fn text(&mut self, area: Rect, text: &str, style: &TextStyle) -> Rect {
        let layout = self.cache.fonts.layout(text, style, area.w, self.scale);
        let share = style.align.share();
        let (width, height) = (layout.width / self.scale, layout.height / self.scale);
        let top = if style.lines == 1 {
            area.y + (area.h - height) / 2.0
        } else {
            area.y
        };
        let place = Rect::new(area.x + (area.w - width) * share, top, width, height);
        if self.shows(place) {
            for line in &layout.lines {
                let left = area.x + (area.w - line.width / self.scale) * share;
                self.spots(Point::new(left, top), &line.spots, style.color);
            }
        }
        place
    }

    /// The size of `text` when it may be at most `width` wide.
    pub fn measure(&mut self, text: &str, style: &TextStyle, width: f32) -> Size {
        self.cache.fonts.measure(text, style, width, self.scale)
    }

    /// Draws text that was laid out for editing, starting at `origin`. `color` says
    /// which one the character at an offset has, or that it is left out.
    pub fn paragraph(
        &mut self,
        origin: Point,
        paragraph: &Paragraph,
        color: impl Fn(usize) -> Option<Color>,
    ) {
        for row in paragraph.rows() {
            // Some letters reach out a little.
            let area = row.area.shifted(origin.x, origin.y).inset(-3.0);
            if !self.shows(area) {
                continue;
            }
            let mut alike: (Vec<Spot>, Option<Color>) = (Vec::new(), None);
            for (offset, spot) in row.spots() {
                let color = color(offset);
                if color != alike.1 {
                    self.alike(origin, &alike);
                    alike = (Vec::new(), color);
                }
                alike.0.push(spot);
            }
            self.alike(origin, &alike);
        }
    }

    /// Draws glyphs that have the same colour.
    fn alike(&mut self, origin: Point, (spots, color): &(Vec<Spot>, Option<Color>)) {
        if let Some(color) = color {
            self.spots(origin, spots, *color);
        }
    }

    /// Draws glyphs of text whose layout starts at `origin`.
    fn spots(&mut self, origin: Point, spots: &[Spot], color: Color) {
        let shader = self.shader(color);
        let shift = self.state.shift;
        let left = (origin.x + shift.x) * self.scale;
        let top = (origin.y + shift.y) * self.scale;
        for spot in spots {
            let (key, x, y) = spot.place(left, top);
            let Some(glyph) = self.cache.fonts.glyph(key) else {
                continue;
            };
            let (x, y) = (x + glyph.left, y - glyph.top);
            match &glyph.ink {
                Ink::Mask(cover) => {
                    for (row, y) in cover.chunks_exact(glyph.width).zip(y..) {
                        self.blend(x, y, Cover::Mask(row), &shader);
                    }
                }
                Ink::Color(pixels) => {
                    let shader = Shader::Copy(pixels.clone(), x, y);
                    for y in y..y + pixels.pixels().height() as i32 {
                        self.blend(x, y, Cover::Full(glyph.width), &shader);
                    }
                }
            }
        }
    }

    /// Draws what `cover` writes to a mask, which gets the pixels that it returns.
    fn draw_path(
        &mut self,
        paint: impl Into<Paint>,
        cover: impl FnOnce(Transform, PxRect, &mut Vec<u8>) -> PxRect,
    ) {
        let shader = self.shader(paint);
        let mut mask = take(&mut self.cache.mask);
        let area = cover(self.mapping(), self.state.clip, &mut mask);
        for (row, y) in mask.chunks_exact(area.width().max(1)).zip(area.y0..area.y1) {
            self.blend(area.x0, y, Cover::Mask(row), &shader);
        }
        self.cache.mask = mask;
    }

    /// Where the points of a path are, in device pixels.
    fn mapping(&self) -> Transform {
        let (scale, shift) = (self.scale, self.state.shift);
        Transform::scale(scale, scale).then_translate(shift.x * scale, shift.y * scale)
    }

    fn shader(&self, paint: impl Into<Paint>) -> Shader {
        Shader::new(
            paint.into(),
            Mapping {
                scale: self.scale,
                shift: self.state.shift,
            },
            self.state.clip.x0..self.state.clip.x1,
        )
    }

    /// A corner of `radius` pixels that reaches no further than `limit`.
    fn corner(&mut self, radius: f32, limit: f32) -> Rc<Corner> {
        let radius = radius.min(limit).max(0.0);
        self.cache
            .corner(radius, Corner::smooth_within(radius, self.smooth, limit))
    }

    /// The pixels of a rectangle, and how far its left, top, right and bottom
    /// edges are past them in parts of 256.
    fn edges(&self, area: Rect) -> (PxRect, [u8; 4]) {
        let aligned = self.pixels(area);
        if !self.state.exact || aligned.width() < 2 || aligned.height() < 2 {
            return (aligned, [0; 4]);
        }
        let shift = self.state.shift;
        let edges = [area.x, area.y, area.right(), area.bottom()];
        let shifts = [shift.x, shift.y, shift.x, shift.y];
        let at: [f32; 4] = std::array::from_fn(|i| (edges[i] + shifts[i]) * self.scale);
        let [x0, y0, x1, y1] = at.map(|at| at.floor() as i32);
        let past = at.map(|at| ((at - at.floor()) * 256.0) as u8);
        (PxRect::new(x0, y0, x1, y1), past)
    }

    /// The pixels of a shape whose edges are moved `inset` pixels inwards.
    fn silhouette(&mut self, shape: Shape, inset: i32) -> Silhouette {
        let thinner = inset as f32;
        match shape {
            Shape::Rounded(area, radii) => {
                let (outer, past) = self.edges(area);
                let limit = outer.width().min(outer.height()) as f32 / 2.0;
                let corners = radii.list().map(|radius| {
                    let radius = (radius * self.scale).min(limit) - thinner;
                    self.corner(radius, limit - thinner)
                });
                Silhouette {
                    body: outer.grown(-inset),
                    past,
                    corners,
                    flare: self.corner(0.0, 0.0),
                }
            }
            Shape::Notch {
                body,
                flare,
                radius,
            } => {
                let (outer, past) = self.edges(body);
                let height = outer.height() as f32;
                let limit = height.min(outer.width() as f32 / 2.0);
                let square = self.corner(0.0, 0.0);
                let round = (radius * self.scale).min(limit) - thinner;
                let round = self.corner(round, limit - thinner);
                let flare = (flare * self.scale).min(height) + thinner;
                Silhouette {
                    // The top edge belongs to the screen, so it moves away instead.
                    body: PxRect {
                        y0: outer.y0 - inset,
                        ..outer.grown(-inset)
                    },
                    past,
                    corners: [square.clone(), square, round.clone(), round],
                    flare: self.corner(flare, height + thinner),
                }
            }
        }
    }

    fn fill_silhouette(&mut self, shape: &Silhouette, shader: &Shader) {
        let bounds = shape.bounds();
        let rows = bounds.intersect(self.state.clip);
        let mut cover = take(&mut self.cache.cover);
        cover.resize(bounds.width(), 0);
        for y in rows.y0..rows.y1 {
            let full = shape.row(y, &mut cover);
            let x = |i: usize| bounds.x0 + i as i32;
            self.blend(x(0), y, Cover::Mask(&cover[..full.start]), shader);
            self.blend(x(full.start), y, Cover::Full(full.len()), shader);
            self.blend(x(full.end), y, Cover::Mask(&cover[full.end..]), shader);
        }
        self.cache.cover = cover;
    }

    /// Every pixel goes through here. `cover` starts at `x`.
    fn blend(&mut self, x: i32, y: i32, cover: Cover, shader: &Shader) {
        let State {
            clip,
            opacity,
            fade,
            ends,
            ..
        } = self.state;
        let from = x.max(clip.x0);
        let to = (x + cover.len() as i32).min(clip.x1);
        if from >= to || !(clip.y0..clip.y1).contains(&y) {
            return;
        }
        let left = match ends {
            Some((_, end)) if y >= end => return,
            Some((start, end)) if y >= start => (end - y) as f32 / (end - start + 1) as f32,
            _ => 1.0,
        };
        let opacity = (opacity * left * 255.0).round() as u32;
        let cover = cover.part((from - x) as usize..(to - x) as usize);
        let target = &mut self.target.row_mut(y as usize)[from as usize..to as usize];
        let mut faded = take(&mut self.cache.faded);
        let cover = match fade.filter(|fade| fade.touches(y, from, to)) {
            Some(fade) => {
                let row = fade.row(y);
                faded.clear();
                faded.extend((from..to).enumerate().map(|(i, x)| {
                    let cover = match cover {
                        Cover::Full(_) => 255,
                        Cover::Mask(mask) => u32::from(mask[i]),
                    };
                    (cover * row / 255 * fade.column(x) / 255) as u8
                }));
                Cover::Mask(&faded)
            }
            None => cover,
        };
        if let Shader::Solid(pixel) = shader {
            blend_solid(target, pixel::scale(*pixel, opacity), cover);
        } else if opacity == 255 && shader.is_opaque() && matches!(cover, Cover::Full(_)) {
            shader.row(from, y, target);
        } else {
            let row = &mut self.cache.row;
            row.resize(target.len(), 0);
            shader.row(from, y, row);
            blend_row(target, row, opacity, cover);
        }
        self.cache.faded = faded;
    }
}

fn blend_solid(target: &mut [u32], pixel: u32, cover: Cover) {
    match cover {
        Cover::Full(_) if pixel >> 24 == 255 => target.fill(pixel),
        Cover::Full(_) => target
            .iter_mut()
            .for_each(|below| *below = pixel::over(*below, pixel)),
        Cover::Mask(mask) => {
            // Without looking for pixels that stay the same, many are done at once.
            for (below, &cover) in target.iter_mut().zip(mask) {
                *below = pixel::over(*below, pixel::scale(pixel, u32::from(cover)));
            }
        }
    }
}

fn blend_row(target: &mut [u32], row: &[u32], opacity: u32, cover: Cover) {
    match cover {
        Cover::Full(_) => {
            for (below, &pixel) in target.iter_mut().zip(row) {
                *below = pixel::over(*below, pixel::scale(pixel, opacity));
            }
        }
        Cover::Mask(mask) => {
            for ((below, &pixel), &cover) in target.iter_mut().zip(row).zip(mask) {
                let pixel = pixel::scale(pixel::scale(pixel, opacity), u32::from(cover));
                *below = pixel::over(*below, pixel);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = Color::rgb(255, 0, 0);

    /// Draws on a transparent canvas of 20 by 20 pixels.
    fn draw(scale: f32, draw: impl FnOnce(&mut Canvas)) -> Pixmap {
        let mut target = Pixmap::new(20, 20);
        let area = target.bounds();
        draw(&mut Canvas::new(
            &mut target,
            &mut Cache::new(),
            scale,
            area,
        ));
        target
    }

    /// The smallest rectangle around everything that was drawn.
    fn drawn(map: &Pixmap) -> PxRect {
        let mut area = PxRect::default();
        for y in 0..map.height() {
            for (x, _) in map
                .row(y)
                .iter()
                .enumerate()
                .filter(|(_, pixel)| **pixel != 0)
            {
                let (x, y) = (x as i32, y as i32);
                area = area.union(PxRect::new(x, y, x + 1, y + 1));
            }
        }
        area
    }

    #[test]
    fn a_path_can_be_kept_inside_a_shape() {
        let map = draw(1.0, |canvas| {
            let mut path = Path::new();
            path.move_to(Point::new(-5.0, 10.0))
                .line_to(Point::new(40.0, 10.0))
                .line_to(Point::new(40.0, 40.0))
                .line_to(Point::new(-5.0, 40.0))
                .close();
            let shape = Shape::Rounded(Rect::new(2.0, 2.0, 16.0, 16.0), 6.0.into());
            canvas.fill_path_within(&path, shape, RED);
        });
        assert_eq!(drawn(&map), PxRect::new(2, 10, 18, 18));
        let alpha = |x: usize, y: usize| map.row(y)[x] >> 24;
        assert_eq!((alpha(2, 10), alpha(10, 17)), (255, 255));
        assert_eq!(alpha(2, 17), 0, "the corner is round");
        assert!((1..255).contains(&alpha(3, 16)) || (1..255).contains(&alpha(4, 17)));
    }

    #[test]
    fn characters_can_have_their_own_colours() {
        let style = TextStyle::new(10.0, Color::WHITE);
        let show = |color: fn(usize) -> Option<Color>| {
            draw(1.0, |canvas| {
                let paragraph = Paragraph::new(canvas.fonts(), "II", &[], &[], &style, None, 1.0);
                canvas.paragraph(Point::new(2.0, 2.0), &paragraph, color);
            })
        };
        let both = show(|_| Some(RED));
        let second = show(|offset| (offset == 1).then_some(RED));
        let (both, second) = (drawn(&both), drawn(&second));
        assert!(second.x0 > both.x0 && second.x1 == both.x1);
        assert_eq!((second.y0, second.y1), (both.y0, both.y1));
        assert!(drawn(&show(|_| None)).is_empty());
    }

    #[test]
    fn what_was_set_apart_comes_back_as_it_was() {
        let area = Rect::new(3.0, 4.0, 5.0, 3.0);
        for scale in [1.0, 1.25, 1.5] {
            let there = draw(scale, |canvas| {
                canvas.shift(0.5, 1.0);
                canvas.rounded(area, 1.0, RED);
            });
            let back = draw(scale, |canvas| {
                canvas.shift(0.5, 1.0);
                let apart = canvas.set_apart(area);
                canvas.rounded(area, 1.0, RED);
                let corner = Point::new(area.x, area.y);
                canvas.put_back(apart, corner, corner, 1.0, 1.0);
            });
            assert!(back == there, "{scale}");
        }
    }

    #[test]
    fn what_was_set_apart_can_come_back_larger() {
        let map = draw(1.0, |canvas| {
            let area = Rect::new(3.0, 4.0, 5.0, 3.0);
            let apart = canvas.set_apart(area);
            canvas.rect(area, RED);
            canvas.rect(Rect::new(15.0, 4.0, 2.0, 2.0), RED);
            canvas.fade(0.5);
            let (from, to) = (Point::new(3.0, 4.0), Point::new(6.0, 7.0));
            canvas.put_back(apart, from, to, 2.0, 1.0);
        });
        assert_eq!(map.row(10)[10], 0xFFFF_0000);
        let area = drawn(&map);
        assert!((5..=6).contains(&area.x0) && (16..=17).contains(&area.x1));
        assert!((6..=7).contains(&area.y0) && (13..=14).contains(&area.y1));
    }

    #[test]
    fn the_end_of_an_area_can_fade_out() {
        let map = draw(1.0, |canvas| {
            canvas.end_at(12.0, 4.0);
            canvas.rect(Rect::new(0.0, 0.0, 20.0, 20.0), RED);
        });
        let alpha = |y: usize| map.row(y)[3] >> 24;
        assert_eq!((alpha(7), alpha(12)), (255, 0));
        assert!(alpha(7) >= alpha(8) && alpha(8) > alpha(10) && alpha(11) > 0);
    }

    #[test]
    fn units_become_pixels() {
        let map = draw(2.0, |canvas| {
            canvas.rect(Rect::new(1.0, 2.0, 3.0, 4.0), RED)
        });
        assert_eq!(drawn(&map), PxRect::new(2, 4, 8, 12));
        assert_eq!(map.row(4)[2], 0xFFFF_0000);
    }

    #[test]
    fn thin_lines_stay_visible() {
        let map = draw(1.0, |canvas| {
            canvas.rect(Rect::new(0.0, 3.0, 20.0, 0.1), RED)
        });
        assert_eq!(drawn(&map), PxRect::new(0, 3, 20, 4));
    }

    #[test]
    fn exact_shapes_end_between_pixels() {
        let bar = Rect::new(2.0, 3.0, 5.25, 4.0);
        let map = draw(1.0, |canvas| {
            canvas.set_exact(true);
            canvas.rounded(bar, 0.0, RED);
        });
        assert_eq!(drawn(&map), PxRect::new(2, 3, 8, 7));
        assert_eq!(map.row(4)[6], 0xFFFF_0000);
        assert_eq!(map.row(4)[7] >> 24, 63);
        let map = draw(1.0, |canvas| {
            let snapped = canvas.snapped(bar);
            assert_eq!(snapped, Rect::new(2.0, 3.0, 5.0, 4.0));
            canvas.rounded(bar, 0.0, RED);
        });
        assert_eq!(drawn(&map), PxRect::new(2, 3, 7, 7));
    }

    #[test]
    fn a_growing_picture_looks_like_one_that_stays() {
        let colors = [0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF, 0xFFFF_FFFF];
        let pixels = (0..64 * 64).map(|i| colors[i / 32 % 2 + 2 * (i / 64 / 32)]);
        let picture = Picture::new(Pixmap::from_pixels(64, 64, pixels.collect()));
        let area = Rect::new(2.0, 2.0, 12.0, 12.0);
        let still = draw(1.0, |canvas| canvas.picture(area, 3.0, &picture));
        let grows = draw(1.0, |canvas| canvas.growing_picture(area, 3.0, &picture));
        assert_eq!(drawn(&still), drawn(&grows));
        for (x, y) in [(4, 4), (11, 4), (4, 11), (11, 11)] {
            assert_eq!(still.row(y)[x], grows.row(y)[x], "at {x}, {y}");
        }
    }

    #[test]
    fn nothing_is_drawn_outside() {
        let map = draw(1.0, |canvas| {
            canvas.rect(Rect::new(-50.0, -50.0, 500.0, 500.0), RED)
        });
        assert!(map.pixels().iter().all(|&pixel| pixel == 0xFFFF_0000));
        let map = draw(1.0, |canvas| {
            canvas.rounded(Rect::new(30.0, 0.0, 9.0, 9.0), 4.0, RED)
        });
        assert!(drawn(&map).is_empty());
    }

    #[test]
    fn only_the_requested_area_is_cleared_and_drawn() {
        let mut target = Pixmap::from_pixels(20, 20, vec![0xFF00_00FF; 400]);
        let area = PxRect::new(5, 5, 10, 10);
        Canvas::new(&mut target, &mut Cache::new(), 1.0, area).rounded(
            Rect::new(0.0, 0.0, 20.0, 20.0),
            3.0,
            Color::rgba(255, 0, 0, 128),
        );
        assert_eq!(target.row(4)[5], 0xFF00_00FF);
        assert_eq!(target.row(5)[5], 0x8080_0000);
        assert_eq!(target.row(9)[10], 0xFF00_00FF);
    }

    #[test]
    fn corners_are_rounded() {
        let map = draw(1.0, |canvas| {
            canvas.rounded(Rect::new(0.0, 0.0, 20.0, 20.0), Radii::top(8.0), RED);
        });
        assert_eq!((map.row(0)[0], map.row(0)[19]), (0, 0));
        assert_eq!(
            (map.row(19)[0], map.row(19)[19]),
            (0xFFFF_0000, 0xFFFF_0000)
        );
    }

    #[test]
    fn what_was_saved_comes_back() {
        let map = draw(1.0, |canvas| {
            let state = canvas.save();
            canvas.shift(10.0, 0.0);
            canvas.clip(Rect::new(0.0, 0.0, 2.0, 2.0));
            canvas.fade(0.5);
            assert!(canvas.shows(Rect::new(1.0, 1.0, 9.0, 9.0)));
            assert!(!canvas.shows(Rect::new(2.0, 2.0, 9.0, 9.0)));
            canvas.rect(Rect::new(0.0, 0.0, 9.0, 9.0), RED);
            canvas.restore(state);
            canvas.rect(Rect::new(0.0, 0.0, 1.0, 1.0), RED);
        });
        assert_eq!((map.row(0)[0], map.row(1)[1]), (0xFFFF_0000, 0));
        assert_eq!(
            (map.row(1)[10], map.row(1)[11], map.row(1)[12]),
            (0x8080_0000, 0x8080_0000, 0)
        );
        assert_eq!(map.row(2)[10], 0);
    }

    #[test]
    fn an_outline_is_hollow() {
        let shape = Shape::Rounded(Rect::new(2.0, 2.0, 16.0, 16.0), 5.0.into());
        let map = draw(1.0, |canvas| canvas.outline(shape, 2.0, RED));
        assert_eq!(drawn(&map), PxRect::new(2, 2, 18, 18));
        assert_eq!(
            [2, 3, 4, 10, 16, 17].map(|x| map.row(10)[x] >> 24),
            [255, 255, 0, 0, 255, 255]
        );
        assert_eq!(
            [2, 3, 4, 10].map(|y| map.row(y)[10] >> 24),
            [255, 255, 0, 0]
        );
    }

    #[test]
    fn circles_fill_their_square() {
        let map = draw(2.0, |canvas| canvas.circle(Point::new(5.0, 5.0), 4.0, RED));
        assert_eq!(drawn(&map), PxRect::new(2, 2, 18, 18));
        assert_eq!(map.row(2)[2], 0);
    }

    #[test]
    fn the_edge_of_the_screen_has_no_outline() {
        let shape = Shape::Notch {
            body: Rect::new(5.0, 0.0, 10.0, 12.0),
            flare: 4.0,
            radius: 4.0,
        };
        let map = draw(1.0, |canvas| canvas.outline(shape, 1.0, RED));
        assert_eq!(map.row(0)[10], 0, "nothing along the top");
        assert_eq!(map.row(6)[5] >> 24, 255, "the left side");
        assert_eq!(map.row(6)[14] >> 24, 255, "the right side");
        assert_eq!(map.row(11)[10] >> 24, 255, "the bottom");
        assert_eq!(map.row(6)[10], 0, "nothing inside");
        let mirrored = |row: &[u32]| row.iter().rev().copied().collect::<Vec<_>>();
        assert!((0..20).all(|y| mirrored(map.row(y)) == map.row(y)));
    }

    #[test]
    fn a_shadow_leaves_its_shape_out() {
        let shape = Shape::Rounded(Rect::new(6.0, 6.0, 8.0, 8.0), 2.0.into());
        let map = draw(1.0, |canvas| canvas.shadow(shape, 5.0, Color::BLACK));
        assert_eq!(map.row(10)[10], 0);
        let strength = |x: usize| map.row(10)[x] >> 24;
        assert!(
            strength(5) > strength(3) && strength(3) > strength(1),
            "fades out"
        );
        assert_eq!(strength(5), strength(14));
    }

    #[test]
    fn gradients_move_with_what_they_fill() {
        let area = Rect::new(0.0, 0.0, 10.0, 10.0);
        let paint = || Paint::horizontal(area, &[Color::BLACK, Color::WHITE]);
        let map = draw(1.0, |canvas| {
            canvas.rect(area, paint());
            canvas.shift(0.0, 10.0);
            canvas.rect(area, paint());
        });
        assert!(map.row(0)[..10].is_sorted() && map.row(0)[1] < map.row(0)[8]);
        let grey = |x: usize, y: usize| map.row(y)[x] & 0xFF;
        assert!((0..10).all(|x| grey(x, 2).abs_diff(grey(x, 12)) <= 2));
    }

    #[test]
    fn paths_land_where_rectangles_do() {
        let mut path = Path::new();
        path.move_to(Point::new(1.0, 1.0))
            .line_to(Point::new(4.0, 1.0))
            .line_to(Point::new(4.0, 6.0))
            .line_to(Point::new(1.0, 6.0))
            .close();
        let area = Rect::new(1.0, 1.0, 3.0, 5.0);
        let shifted = |fill: &dyn Fn(&mut Canvas)| {
            draw(2.0, |canvas| {
                canvas.shift(1.0, 0.5);
                fill(canvas);
            })
        };
        let filled = shifted(&|canvas| canvas.fill_path(&path, RED));
        assert_eq!(filled, shifted(&|canvas| canvas.rect(area, RED)));
    }

    #[test]
    fn strokes_have_round_ends() {
        let mut path = Path::new();
        path.move_to(Point::new(5.0, 10.0))
            .line_to(Point::new(15.0, 10.0));
        let map = draw(1.0, |canvas| canvas.stroke_path(&path, 4.0, RED));
        assert_eq!(drawn(&map), PxRect::new(3, 8, 17, 12));
        assert!(map.row(8)[3] >> 24 < 128 && map.row(8)[10] >> 24 == 255);
    }

    #[test]
    fn pictures_are_cropped_and_rounded() {
        let row = [[0xFFFF_0000; 20], [0xFF00_FF00; 20], [0xFF00_00FF; 20]].concat();
        let picture = Picture::new(Pixmap::from_pixels(60, 20, row.repeat(20)));
        let map = draw(1.0, |canvas| {
            canvas.picture(Rect::new(0.0, 0.0, 20.0, 20.0), 6.0, &picture);
        });
        assert_eq!(map.row(0)[0], 0);
        assert_eq!(map.row(10)[10], 0xFF00_FF00, "the middle of the picture");
        assert_eq!(drawn(&map), PxRect::new(0, 0, 20, 20));
    }

    #[test]
    fn a_film_is_not_scaled() {
        let pixels = (0..30 * 30).map(|at| 0xFF00_0000 + at).collect();
        let picture = Picture::new(Pixmap::from_pixels(30, 30, pixels));
        let area = Rect::new(0.0, 0.0, 20.0, 20.0);
        let map = draw(1.0, |canvas| canvas.film(area, 0.0, &picture));
        assert_eq!(map.row(0)[0], 0xFF00_0000 + 5 * 30 + 5, "its middle");
        assert_eq!(map.row(19)[19], 0xFF00_0000 + 24 * 30 + 24);
        let small = Picture::new(Pixmap::from_pixels(4, 4, vec![0xFFFF_0000; 16]));
        let map = draw(1.0, |canvas| canvas.film(area, 0.0, &small));
        assert_eq!(map.row(19)[19], 0xFFFF_0000, "it still fills the area");
    }

    #[test]
    fn pictures_that_are_no_longer_drawn_are_dropped() {
        let picture = Picture::new(Pixmap::from_pixels(1, 1, vec![0xFFFF_FFFF]));
        let mut cache = Cache::new();
        let first = cache.scaled(&picture, 5, 5);
        assert_eq!(first.id(), cache.scaled(&picture, 5, 5).id());
        for _ in 0..100 {
            cache.end_frame();
        }
        assert_ne!(first.id(), cache.scaled(&picture, 5, 5).id());
    }

    #[test]
    fn a_page_that_begins_to_appear_has_its_pictures_little_by_little() {
        let white = |_| Picture::new(Pixmap::from_pixels(2, 2, vec![0xFFFF_FFFF; 4]));
        let pictures: Vec<_> = (0..12).map(white).collect();
        let mut cache = Cache::new();
        let mut seen = |opacity: f32| {
            let mut target = Pixmap::new(20, 20);
            let area = target.bounds();
            let mut canvas = Canvas::new(&mut target, &mut cache, 1.0, area);
            canvas.fade(opacity);
            for (at, picture) in pictures.iter().enumerate() {
                canvas.picture(Rect::new(at as f32, 0.0, 1.0, 1.0), 0.0, picture);
            }
            cache.end_frame();
            target.row(0).iter().filter(|pixel| **pixel != 0).count()
        };
        let first = seen(0.05);
        assert!((1..12).contains(&first), "{first}");
        assert_eq!(seen(0.05), 2 * first, "those that are ready stay");
        assert_eq!(seen(0.3), 12, "none is missing once that could be noticed");
    }

    #[test]
    fn a_shape_can_be_made_see_through() {
        let target = draw(1.0, |canvas| {
            canvas.rect(Rect::new(0.0, 0.0, 20.0, 20.0), RED);
            let shape = Shape::Rounded(Rect::new(5.0, 5.0, 10.0, 10.0), 0.0.into());
            canvas.see_through(shape, 0.4);
        });
        assert_eq!(target.row(10)[2], 0xFFFF_0000);
        assert_eq!(target.row(10)[10] >> 24, 102);
    }

    #[test]
    fn text_stays_in_its_area() {
        let style = TextStyle::new(10.0, RED);
        let area = Rect::new(2.0, 2.0, 16.0, 16.0);
        let mut place = Rect::default();
        let map = draw(1.0, |canvas| place = canvas.text(area, "Hi", &style));
        let ink = drawn(&map);
        assert!(!ink.is_empty() && ink.x0 >= 2 && ink.y0 >= 2 && ink.x1 <= 18 && ink.y1 <= 18);
        assert_eq!((place.x, place.center().y), (2.0, 10.0));
        assert!((8.0..12.0).contains(&place.w), "{place:?}");
    }

    #[test]
    fn text_can_be_aligned() {
        let area = Rect::new(0.0, 0.0, 20.0, 20.0);
        let ink = |align| {
            let style = TextStyle::new(8.0, RED).align(align);
            drawn(&draw(1.0, |canvas| _ = canvas.text(area, "II", &style)))
        };
        let (left, center) = (ink(crate::Align::Left), ink(crate::Align::Center));
        let right = ink(crate::Align::Right);
        assert!(left.x0 <= 1 && left.x0 < center.x0 && center.x0 < right.x0 && right.x1 >= 19);
    }

    #[test]
    fn long_text_is_shortened() {
        let style = TextStyle::new(8.0, RED);
        let text = "Far too long for twenty units";
        draw(1.0, |canvas| {
            let place = canvas.text(Rect::new(0.0, 0.0, 60.0, 20.0), text, &style);
            assert!((40.0..=60.5).contains(&place.w), "{place:?}");
        });
    }

    #[test]
    fn text_wraps_onto_the_lines_it_may_use() {
        let height = |lines| {
            let style = TextStyle::new(8.0, RED).lines(lines);
            let area = Rect::new(0.0, 0.0, 60.0, 20.0);
            let mut place = Rect::default();
            let text = "Several words that need about four lines at this width";
            draw(1.0, |canvas| place = canvas.text(area, text, &style));
            place.h
        };
        assert_eq!((height(1), height(2), height(3)), (10.0, 20.0, 30.0));
        assert!(height(0) > height(3));
    }

    #[test]
    fn measuring_matches_drawing() {
        let style = TextStyle::new(9.0, RED).weight(600);
        draw(2.0, |canvas| {
            let place = canvas.text(Rect::new(0.0, 0.0, 200.0, 20.0), "Measured", &style);
            let size = canvas.measure("Measured", &style, 200.0);
            assert_eq!(size, place.size());
            assert!(canvas.measure("Measured twice", &style, 200.0).w > size.w);
            assert_eq!(canvas.measure("", &style, 200.0).w, 0.0);
        });
    }

    #[test]
    fn digits_can_be_equally_wide() {
        let style = TextStyle::new(12.0, RED).digits();
        draw(1.0, |canvas| {
            let mut width = |text: &str| canvas.measure(text, &style, 500.0).w;
            assert_eq!(width("1111"), width("8888"));
        });
    }

    #[test]
    fn edges_can_fade_out() {
        let area = Rect::new(0.0, 0.0, 20.0, 20.0);
        let map = draw(1.0, |canvas| {
            let edges = Edges {
                left: 5.0,
                right: 5.0,
                ..Edges::default()
            };
            canvas.fade_edges(area, edges);
            canvas.rect(area, RED);
        });
        let row: Vec<_> = map.row(0).iter().map(|pixel| pixel >> 24).collect();
        assert!(row[..5].is_sorted() && row[0] < 60, "{row:?}");
        assert!(row[4..16].iter().all(|&alpha| alpha == 255), "{row:?}");
        assert!(row.iter().eq(row.iter().rev()));
        assert_eq!(map.row(0), map.row(10));
    }

    #[test]
    fn far_from_edges_that_fade_nothing_is_different() {
        let area = Rect::new(0.0, 0.0, 20.0, 20.0);
        let paint = |edges: Edges| {
            draw(1.0, |canvas| {
                canvas.fade_edges(area, edges);
                canvas.rect(area, Color::rgb(20, 40, 60));
                canvas.rounded(area.inset(1.0), 6.0, RED.faded(0.4));
                canvas.rounded(
                    area.inset(2.0),
                    3.0,
                    Paint::horizontal(area, &[RED, Color::WHITE]),
                );
            })
        };
        let plain = paint(Edges::default());
        let faded = paint(Edges {
            top: 5.0,
            bottom: 5.0,
            ..Edges::default()
        });
        for y in 0..20 {
            let same = plain.row(y) == faded.row(y);
            assert_eq!(same, (4..16).contains(&y), "row {y}");
        }
    }

    #[test]
    fn icons_are_centered() {
        let map = draw(1.0, |canvas| {
            let area = Rect::new(0.0, 4.0, 20.0, 12.0);
            canvas.icon(area, Icon::Stop, IconStyle::Filled, RED);
        });
        let ink = drawn(&map);
        assert_eq!((ink.x0 + ink.x1, ink.y0 + ink.y1), (20, 20), "{ink:?}");
        assert!(ink.width() <= 12 && ink.width() >= 8);
    }
}
