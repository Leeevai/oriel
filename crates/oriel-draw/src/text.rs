//! Fonts, and turning text into lines of glyphs.

use crate::{Color, Picture, Pixmap, Point, Rect, Size, pixel};
use cosmic_text::{
    Align as Edge, Attrs, AttrsList, Buffer, CacheKey, CacheKeyFlags, Cursor, Ellipsize,
    EllipsizeHeightLimit, Family, FeatureTag, FontFeatures, FontSystem, LayoutGlyph, LayoutRun,
    Metrics, Shaping, SwashCache, SwashContent, SwashImage, Weight, Wrap, fontdb,
    skrifa::{FontRef, MetadataProvider as _, Tag},
};
use std::{
    borrow::Cow,
    cmp::Reverse,
    collections::HashMap,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    ops::{Range, RangeInclusive},
    rc::Rc,
    sync::Arc,
    thread::{self, JoinHandle},
};

/// Inter with Latin, Greek and Cyrillic letters, from regular to bold.
static INTER: &[u8] = include_bytes!("../assets/Inter.ttf");
const INTER_NAME: &str = "Inter Variable";

/// Layouts are dropped after this many frames in which they were not used.
const LAYOUT_FRAMES: u32 = 60;

/// Where text goes when its area is wider.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Align {
    /// At the left edge.
    #[default]
    Left,
    /// In the middle.
    Center,
    /// At the right edge.
    Right,
}

impl Align {
    /// How much of the free space is on the left.
    pub(crate) fn share(self) -> f32 {
        match self {
            Self::Left => 0.0,
            Self::Center => 0.5,
            Self::Right => 1.0,
        }
    }
}

/// How text looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    /// Height of the font in logical units.
    pub size: f32,
    /// Thickness, from 400 for regular to 700 for bold.
    pub weight: u16,
    /// Colour. Emoji keep their own.
    pub color: Color,
    /// Horizontal position.
    pub align: Align,
    /// Whether all digits are equally wide, so that changing numbers stay put.
    pub digits: bool,
    /// Height of a line, as a multiple of `size`.
    pub leading: f32,
    /// The most lines to show, or 0 for all of them.
    pub lines: usize,
}

impl TextStyle {
    /// One line of regular text.
    pub const fn new(size: f32, color: Color) -> Self {
        Self {
            size,
            weight: 400,
            color,
            align: Align::Left,
            digits: false,
            leading: 1.3,
            lines: 1,
        }
    }

    /// The same style with another thickness.
    pub const fn weight(self, weight: u16) -> Self {
        Self { weight, ..self }
    }

    /// The same style with another position.
    pub const fn align(self, align: Align) -> Self {
        Self { align, ..self }
    }

    /// The same style for numbers that change.
    pub const fn digits(self) -> Self {
        Self {
            digits: true,
            ..self
        }
    }

    /// The same style with at most this many lines, or 0 for all of them.
    pub const fn lines(self, lines: usize) -> Self {
        Self { lines, ..self }
    }
}

/// Text as positioned glyphs, in device pixels.
#[derive(Debug, Default)]
pub(crate) struct Layout {
    pub width: f32,
    pub height: f32,
    pub lines: Vec<Line>,
}

#[derive(Debug)]
pub(crate) struct Line {
    pub width: f32,
    pub spots: Vec<Spot>,
}

impl Line {
    fn new(run: &LayoutRun<'_>) -> Self {
        let spots = run
            .glyphs
            .iter()
            .map(|glyph| Spot::new(glyph, run.line_y))
            .collect();
        Self {
            width: run.line_w,
            spots,
        }
    }

    /// Removes the space that a shortened last line can begin with.
    fn trim_start(&mut self, run: &LayoutRun<'_>) {
        let blank = |glyph: &LayoutGlyph| run.text[glyph.start..glyph.end].trim().is_empty();
        let blanks = run.glyphs.iter().take_while(|glyph| blank(glyph)).count();
        if let Some(first) = run.glyphs.get(blanks).filter(|_| blanks > 0 && !run.rtl) {
            self.spots.drain(..blanks);
            self.spots.iter_mut().for_each(|spot| spot.x -= first.x);
            self.width -= first.x;
        }
    }
}

/// A glyph, placed relative to the top left corner of its layout.
#[derive(Debug)]
pub(crate) struct Spot {
    font: fontdb::ID,
    glyph: u16,
    size: f32,
    weight: Weight,
    flags: CacheKeyFlags,
    x: f32,
    baseline: f32,
    rise: f32,
}

impl Spot {
    fn new(glyph: &LayoutGlyph, baseline: f32) -> Self {
        Self {
            font: glyph.font_id,
            glyph: glyph.glyph_id,
            size: glyph.font_size,
            weight: glyph.font_weight,
            flags: glyph.cache_key_flags,
            x: glyph.x + glyph.x_offset * glyph.font_size,
            baseline,
            rise: glyph.y_offset * glyph.font_size - glyph.y,
        }
    }

    /// The glyph to draw and the pixel at which to draw it, for a layout that
    /// starts at `left`, `top`. Baselines are on whole pixels to look crisp.
    pub fn place(&self, left: f32, top: f32) -> (CacheKey, i32, i32) {
        let position = (
            left + self.x,
            (top + self.baseline).round() - self.rise.round(),
        );
        CacheKey::new(
            self.font,
            self.glyph,
            self.size,
            position,
            self.weight,
            self.flags,
        )
    }
}

/// A drawn glyph.
pub(crate) struct Glyph {
    /// Distance from the position to the left edge.
    pub left: i32,
    /// Distance from the baseline up to the top edge.
    pub top: i32,
    pub width: usize,
    pub ink: Ink,
}

pub(crate) enum Ink {
    /// Coverage, to be drawn in the colour of the text.
    Mask(Vec<u8>),
    /// A picture, such as an emoji.
    Color(Picture),
}

impl Glyph {
    fn new(image: SwashImage) -> Option<Self> {
        let place = image.placement;
        let (width, height) = (place.width as usize, place.height as usize);
        if width == 0 || height == 0 {
            return None;
        }
        let ink = match image.content {
            SwashContent::Mask => Ink::Mask(image.data),
            SwashContent::Color => {
                let (pixels, _) = image.data.as_chunks::<4>();
                let pack = |&[r, g, b, a]: &[u8; 4]| pixel::pack(Color::rgba(r, g, b, a));
                let pixels = pixels.iter().map(pack).collect();
                Ink::Color(Picture::new(Pixmap::from_pixels(width, height, pixels)))
            }
            // Only made on request, and Oriel does not ask for it.
            SwashContent::SubpixelMask => return None,
        };
        Some(Self {
            left: place.left,
            top: place.top,
            width,
            ink,
        })
    }
}

/// Fonts, drawn glyphs and laid out text.
pub struct Fonts {
    system: FontSystem,
    scaler: SwashCache,
    glyphs: HashMap<CacheKey, Option<Rc<Glyph>>>,
    layouts: HashMap<u64, Kept>,
    frame: u32,
    installed: Installed,
    family: Option<String>,
    /// The weights that the family comes in.
    weights: Vec<RangeInclusive<u16>>,
    /// Counts how often other fonts were to be used.
    version: u32,
}

struct Kept {
    layout: Rc<Layout>,
    used: u32,
}

/// The fonts of the system. Looking through all of them takes time and memory,
/// and most people never need more than Inter.
enum Installed {
    Unused,
    Loading(JoinHandle<fontdb::Database>),
    Ready,
}

fn database(with_installed: bool) -> fontdb::Database {
    let mut fonts = fontdb::Database::new();
    fonts.load_font_source(fontdb::Source::Binary(Arc::new(INTER)));
    if with_installed {
        fonts.load_system_fonts();
    }
    fonts.set_sans_serif_family(INTER_NAME);
    fonts
}

/// The weights that a family comes in. Some fonts have all of a range.
fn weights(fonts: &fontdb::Database, family: &str) -> Vec<RangeInclusive<u16>> {
    let faces = fonts.faces().filter(|face| {
        let is_it = face.families.iter().any(|(name, _)| name == family);
        is_it && face.style == fontdb::Style::Normal
    });
    let range = |face: &fontdb::FaceInfo| {
        let range = fonts.with_face_data(face.id, |data, index| {
            let axes = FontRef::from_index(data, index).ok()?.axes();
            let axis = axes.get_by_tag(Tag::new(b"wght"))?;
            Some(axis.min_value() as u16..=axis.max_value() as u16)
        });
        range.flatten().unwrap_or(face.weight.0..=face.weight.0)
    };
    faces.map(range).collect()
}

fn font_system(fonts: fontdb::Database) -> FontSystem {
    // The language decides which of the shared Chinese, Japanese and Korean
    // characters are drawn.
    let language = sys_locale::get_locale().unwrap_or_else(|| "en-US".into());
    FontSystem::new_with_locale_and_db(language, fonts)
}

impl Default for Fonts {
    fn default() -> Self {
        Self {
            system: font_system(database(false)),
            scaler: SwashCache::new(),
            glyphs: HashMap::new(),
            layouts: HashMap::new(),
            frame: 0,
            installed: Installed::Unused,
            family: None,
            weights: Vec::new(),
            version: 0,
        }
    }
}

impl Fonts {
    /// Draws text in the installed font family of that name, or in Inter.
    pub fn set_family(&mut self, name: Option<&str>) {
        let name = name.map(str::trim).filter(|name| !name.is_empty());
        if self.family.as_deref() != name {
            self.family = name.map(str::to_owned);
            if name.is_some() {
                self.load_installed();
            }
            self.change();
        }
    }

    /// Changes whenever text may look different from then on.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// Takes in that there are other fonts to use.
    fn change(&mut self) {
        let family = self.family.as_deref();
        self.weights = family.map_or(Vec::new(), |family| weights(self.system.db(), family));
        self.version = self.version.wrapping_add(1);
        self.layouts.clear();
    }

    /// The weight closest to `wanted` that the family comes in. For any other, it
    /// would not be used at all.
    fn weight(&self, wanted: u16) -> Weight {
        let closest = self.weights.iter().map(|range| {
            let weight = wanted.clamp(*range.start(), *range.end());
            (weight.abs_diff(wanted), Reverse(weight))
        });
        Weight(closest.min().map_or(wanted, |(_, Reverse(weight))| weight))
    }

    /// The names of all installed font families but Inter, which is always there.
    /// Empty while they are being [loaded](Self::is_loading).
    pub fn families(&mut self) -> Vec<String> {
        self.load_installed();
        if !matches!(self.installed, Installed::Ready) {
            return Vec::new();
        }
        let faces = self.system.db().faces();
        let mut names: Vec<_> = faces
            .filter_map(|face| face.families.first())
            .map(|(name, _)| name.clone())
            .collect();
        // Names that start with a dot are for the system's own use.
        names.retain(|name| !name.starts_with('.') && name != "Inter" && name != INTER_NAME);
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Whether installed fonts are still being loaded. Text may look different
    /// once they are, so draw again a little later.
    pub fn is_loading(&self) -> bool {
        matches!(self.installed, Installed::Loading(_))
    }

    /// Looks for the installed fonts, if nobody did yet. That happens on another
    /// thread.
    pub fn load_installed(&mut self) {
        if matches!(self.installed, Installed::Unused) {
            self.installed = Installed::Loading(thread::spawn(|| database(true)));
        }
    }

    fn finish_loading(&mut self) {
        match std::mem::replace(&mut self.installed, Installed::Unused) {
            Installed::Loading(loading) if loading.is_finished() => {
                if let Ok(fonts) = loading.join() {
                    self.system = font_system(fonts);
                    self.scaler = SwashCache::new();
                    self.trim();
                    self.change();
                }
                self.installed = Installed::Ready;
            }
            unchanged => self.installed = unchanged,
        }
    }

    /// Splits text into positioned glyphs. Text that does not fit in `width` is
    /// wrapped, or cut off with an ellipsis after its last line. `scale` is the
    /// number of device pixels in a logical unit.
    /// The size of `text` when it may be at most `width` wide. `scale` is the number
    /// of pixels for each unit.
    pub fn measure(&mut self, text: &str, style: &TextStyle, width: f32, scale: f32) -> Size {
        let layout = self.layout(text, style, width, scale);
        Size::new(layout.width / scale, layout.height / scale)
    }

    pub(crate) fn layout(
        &mut self,
        text: &str,
        style: &TextStyle,
        width: f32,
        scale: f32,
    ) -> Rc<Layout> {
        // Most text fits, and shaped without a limit it does not depend on it.
        let whole = self.kept(text, style, None, scale);
        let fits = whole.width <= width * scale + 0.5;
        if fits && (style.lines == 0 || whole.lines.len() <= style.lines) {
            return whole;
        }
        self.kept(text, style, Some((width * scale).round()), scale)
    }

    /// Lays out text unless that was done in one of the last frames.
    fn kept(
        &mut self,
        text: &str,
        style: &TextStyle,
        limit: Option<f32>,
        scale: f32,
    ) -> Rc<Layout> {
        let mut hasher = DefaultHasher::new();
        let numbers = [style.size, style.leading, scale, limit.unwrap_or(-1.0)];
        (
            text,
            numbers.map(f32::to_bits),
            style.weight,
            style.digits,
            style.lines,
        )
            .hash(&mut hasher);
        let key = hasher.finish();
        if let Some(kept) = self.layouts.get_mut(&key) {
            kept.used = self.frame;
            return kept.layout.clone();
        }
        let layout = Rc::new(self.lay_out(text, style, limit, scale));
        self.layouts.insert(
            key,
            Kept {
                layout: layout.clone(),
                used: self.frame,
            },
        );
        layout
    }

    /// Call this after every frame.
    pub(crate) fn end_frame(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        let frame = self.frame;
        self.layouts
            .retain(|_, kept| frame.wrapping_sub(kept.used) <= LAYOUT_FRAMES);
        self.finish_loading();
    }

    /// Drops all layouts and drawn glyphs.
    pub(crate) fn trim(&mut self) {
        self.layouts = HashMap::new();
        self.glyphs = HashMap::new();
    }

    fn lay_out(&mut self, text: &str, style: &TextStyle, limit: Option<f32>, scale: f32) -> Layout {
        let buffer = self.shape(text, &[], style, limit, scale);
        let mut layout = Layout::default();
        let most = if style.lines == 0 {
            usize::MAX
        } else {
            style.lines
        };
        let shown = if limit.is_some() { most } else { usize::MAX };
        for run in buffer.layout_runs().take(shown) {
            let mut line = Line::new(&run);
            if !layout.lines.is_empty() {
                line.trim_start(&run);
            }
            layout.width = layout.width.max(line.width);
            layout.height = run.line_top + run.line_height;
            layout.lines.push(line);
        }
        layout
    }

    /// Shapes text, with the parts in `bold` in that weight. A part is on one line.
    fn shape(
        &mut self,
        text: &str,
        bold: &[Range<usize>],
        style: &TextStyle,
        limit: Option<f32>,
        scale: f32,
    ) -> Buffer {
        let size = style.size * scale;
        let mut buffer = Buffer::new_empty(Metrics::new(size, (size * style.leading).round()));
        let last_line = EllipsizeHeightLimit::Lines(style.lines);
        match (limit, style.lines) {
            (None, _) => buffer.set_wrap(Wrap::None),
            (Some(_), 0) => buffer.set_wrap(Wrap::WordOrGlyph),
            (Some(_), lines) => {
                buffer.set_wrap(if lines == 1 {
                    Wrap::None
                } else {
                    Wrap::WordOrGlyph
                });
                buffer.set_ellipsize(Ellipsize::End(last_line));
            }
        }
        buffer.set_size(limit, None);
        let mut features = FontFeatures::new();
        if style.digits {
            // All equally wide, and all as high as capital letters.
            features.enable(FeatureTag::new(b"tnum"));
            features.enable(FeatureTag::new(b"lnum"));
        }
        let family = Family::Name(self.family.as_deref().unwrap_or(INTER_NAME));
        let attrs = Attrs::new()
            .family(family)
            .weight(self.weight(style.weight))
            .font_features(features);
        buffer.set_text(
            &tidy(text, style.lines),
            &attrs,
            Shaping::Advanced,
            Some(Edge::Left),
        );
        let heavy = attrs.clone().weight(self.weight(600));
        let starts = starts(&buffer);
        for part in bold {
            let index = starts.partition_point(|start| *start <= part.start);
            let Some(index) = index.checked_sub(1) else {
                continue;
            };
            let (line, start) = (&mut buffer.lines[index], starts[index]);
            let mut list = AttrsList::new(&attrs);
            list.add_span(part.start - start..part.end - start, &heavy);
            line.set_attrs_list(list);
        }
        buffer.shape_until_scroll(&mut self.system, false);
        let mut glyphs = buffer.layout_runs().flat_map(|run| run.glyphs);
        if glyphs.any(|glyph| glyph.glyph_id == 0) {
            // Another font may have the letters that Inter lacks.
            self.load_installed();
        }
        buffer
    }

    /// The picture of a glyph. Spaces have none.
    pub(crate) fn glyph(&mut self, key: CacheKey) -> Option<Rc<Glyph>> {
        if key.glyph_id == 0 && self.is_loading() {
            // Better nothing for a moment than a box that turns into a letter.
            return None;
        }
        if let Some(glyph) = self.glyphs.get(&key) {
            return glyph.clone();
        }
        if self.glyphs.len() > 4096 {
            self.glyphs.clear();
        }
        let image = self.scaler.get_image_uncached(&mut self.system, key);
        let glyph = image.and_then(Glyph::new).map(Rc::new);
        self.glyphs.insert(key, glyph.clone());
        glyph
    }
}

/// Text without what a few lines cannot show: line breaks when there is only
/// one, and the rest of a very long text.
fn tidy(text: &str, lines: usize) -> Cow<'_, str> {
    if lines == 0 {
        return text.into();
    }
    let end = text
        .char_indices()
        .nth(lines * 512)
        .map_or(text.len(), |(at, _)| at);
    let text = &text[..end];
    if lines == 1 && text.contains(char::is_control) {
        return text.replace(char::is_control, " ").into();
    }
    text.into()
}

/// Text laid out for editing: it knows where every character is.
///
/// Positions in the text are byte offsets, positions on the screen are in
/// logical units from its top left corner.
pub struct Paragraph {
    buffer: Buffer,
    /// Where each line of the buffer starts in the text.
    starts: Vec<usize>,
    scale: f32,
}

/// A row of a [`Paragraph`].
pub(crate) struct Row<'a> {
    /// The part of the paragraph that it covers.
    pub area: Rect,
    /// Where the line that it belongs to starts in the text.
    start: usize,
    run: LayoutRun<'a>,
}

impl Row<'_> {
    /// Every glyph, with the offset of the character that it is for.
    pub fn spots(&self) -> impl Iterator<Item = (usize, Spot)> {
        let glyphs = self.run.glyphs.iter();
        glyphs.map(|glyph| (self.start + glyph.start, Spot::new(glyph, self.run.line_y)))
    }
}

/// Where each line of a buffer starts in the text.
fn starts(buffer: &Buffer) -> Vec<usize> {
    let mut next = 0;
    let lines = buffer.lines.iter().map(|line| {
        let start = next;
        next += line.text().len() + line.ending().as_str().len();
        start
    });
    lines.collect()
}

impl Paragraph {
    /// Lays out `text`, wrapped at `width` if there is one. The parts in `bold`
    /// are, and must not go on over the end of a line.
    pub fn new(
        fonts: &mut Fonts,
        text: &str,
        bold: &[Range<usize>],
        style: &TextStyle,
        width: Option<f32>,
        scale: f32,
    ) -> Self {
        let limit = width.map(|width| width * scale);
        let buffer = fonts.shape(text, bold, &style.lines(0), limit, scale);
        Self {
            starts: starts(&buffer),
            buffer,
            scale,
        }
    }

    /// How wide and high the text is.
    pub fn size(&self) -> crate::Size {
        let (mut width, mut height) = (0.0_f32, 0.0);
        for run in self.buffer.layout_runs() {
            width = width.max(run.line_w);
            height = run.line_top + run.line_height;
        }
        crate::Size::new(width / self.scale, height / self.scale)
    }

    /// Where the cursor is drawn when it is before the character at `offset`.
    /// The rectangle has no width.
    pub fn cursor(&self, offset: usize) -> Rect {
        let cursor = self.to_cursor(offset);
        let mut place = Rect::new(0.0, 0.0, 0.0, self.buffer.metrics().line_height);
        for run in self.buffer.layout_runs() {
            if let Some(x) = run.cursor_position(&cursor) {
                place = Rect::new(x, run.line_top, 0.0, run.line_height);
            }
        }
        self.to_units(place)
    }

    /// The offset of the character boundary closest to `point`.
    pub fn offset_at(&self, point: Point) -> usize {
        let (x, y) = (point.x * self.scale, point.y * self.scale);
        let cursor = self.buffer.hit(x, y.max(0.0)).unwrap_or_default();
        self.starts
            .get(cursor.line)
            .map_or(0, |start| start + cursor.index)
    }

    /// The areas behind the characters in `range`.
    pub fn marks(&self, range: Range<usize>) -> Vec<Rect> {
        let (from, to) = (self.to_cursor(range.start), self.to_cursor(range.end));
        let row = |run: LayoutRun<'_>| {
            let inside = (from.line..=to.line).contains(&run.line_i) && !range.is_empty();
            let parts: Vec<_> = if inside {
                run.highlight(from, to).collect()
            } else {
                Vec::new()
            };
            let place = |(x, w)| self.to_units(Rect::new(x, run.line_top, w, run.line_height));
            parts.into_iter().map(place).collect::<Vec<_>>()
        };
        self.buffer.layout_runs().flat_map(row).collect()
    }

    /// Every row of the text.
    pub(crate) fn rows(&self) -> impl Iterator<Item = Row<'_>> {
        self.buffer.layout_runs().map(|run| Row {
            area: self.to_units(Rect::new(0.0, run.line_top, run.line_w, run.line_height)),
            start: self.starts[run.line_i],
            run,
        })
    }

    fn to_cursor(&self, offset: usize) -> Cursor {
        let line = self
            .starts
            .partition_point(|&start| start <= offset)
            .saturating_sub(1);
        let start = self.starts.get(line).map_or(0, |&start| start);
        let length = self
            .buffer
            .lines
            .get(line)
            .map_or(0, |line| line.text().len());
        Cursor::new(line, (offset - start).min(length))
    }

    fn to_units(&self, place: Rect) -> Rect {
        let units = |pixels: f32| pixels / self.scale;
        Rect::new(
            units(place.x),
            units(place.y),
            units(place.w),
            units(place.h),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLE: TextStyle = TextStyle::new(10.0, Color::WHITE);

    #[test]
    fn one_line_has_no_breaks() {
        assert_eq!(tidy("one\ntwo\tthree", 1), "one two three");
        assert_eq!(tidy("one\ntwo", 2), "one\ntwo");
        assert_eq!(tidy("one\ntwo", 0), "one\ntwo");
    }

    #[test]
    fn very_long_text_is_cut_between_characters() {
        let text = "é".repeat(5000);
        assert_eq!(tidy(&text, 2).chars().count(), 1024);
        assert_eq!(tidy(&text, 0).len(), text.len());
    }

    #[test]
    fn spaces_have_no_picture() {
        let mut fonts = Fonts::default();
        let layout = fonts.layout("a b", &STYLE, 100.0, 1.0);
        let spots = &layout.lines[0].spots;
        assert_eq!(spots.len(), 3);
        assert!(fonts.glyph(spots[0].place(0.0, 0.0).0).is_some());
        assert!(fonts.glyph(spots[1].place(0.0, 0.0).0).is_none());
    }

    #[test]
    fn the_last_line_does_not_start_with_a_space() {
        let style = STYLE.lines(2);
        let text = "words that will not fit on two lines of this width at all";
        for width in 60..90 {
            let layout = Fonts::default().layout(text, &style, width as f32, 1.0);
            assert_eq!(layout.lines.len(), 2);
            assert_eq!(layout.lines[1].spots[0].x, 0.0, "at {width}");
            assert!(layout.width <= width as f32 + 0.5, "at {width}");
        }
    }

    #[test]
    fn layouts_are_kept_while_they_are_used() {
        let mut fonts = Fonts::default();
        let first = fonts.layout("kept", &STYLE, 100.0, 1.0);
        assert!(Rc::ptr_eq(
            &first,
            &fonts.layout("kept", &STYLE, 300.0, 1.0)
        ));
        assert!(!Rc::ptr_eq(
            &first,
            &fonts.layout("kept", &STYLE.weight(700), 100.0, 1.0)
        ));
        for _ in 0..=LAYOUT_FRAMES {
            fonts.end_frame();
        }
        assert!(!Rc::ptr_eq(
            &first,
            &fonts.layout("kept", &STYLE, 100.0, 1.0)
        ));
    }

    #[test]
    fn other_fonts_are_only_loaded_when_needed() {
        let mut fonts = Fonts::default();
        fonts.layout("Grüße, Привет, Γειά", &STYLE, 500.0, 1.0);
        assert!(!fonts.is_loading());
        fonts.layout("夜に駆ける", &STYLE, 500.0, 1.0);
        assert!(fonts.is_loading());
        while fonts.is_loading() {
            thread::yield_now();
            fonts.end_frame();
        }
        assert!(matches!(fonts.installed, Installed::Ready));
        let mut fonts = Fonts::default();
        let paragraph = Paragraph::new(&mut fonts, "夜に駆ける", &[], &STYLE, None, 1.0);
        assert!(fonts.is_loading(), "fields need them as well");
        let spot = paragraph.rows().next().and_then(|row| row.spots().next());
        let (key, ..) = spot.unwrap().1.place(0.0, 0.0);
        assert!(fonts.glyph(key).is_none(), "nothing is better than a box");
        assert_eq!(
            fonts.layout("still here", &STYLE, 500.0, 1.0).lines.len(),
            1
        );
    }

    #[test]
    fn a_family_is_asked_for_a_weight_that_it_has() {
        let mut fonts = Fonts::default();
        assert_eq!(fonts.weight(620), Weight(620), "Inter has all of them");
        // As in Georgia, and as in a font with an axis.
        fonts.weights = vec![400..=400, 700..=700];
        let weights = [300, 400, 500, 550, 600, 900].map(|weight| fonts.weight(weight).0);
        assert_eq!(weights, [400, 400, 400, 700, 700, 700]);
        fonts.weights = vec![300..=800, 950..=950];
        let weights = [200, 620, 820, 900].map(|weight| fonts.weight(weight).0);
        assert_eq!(weights, [300, 620, 800, 950]);
        let inter = super::weights(&database(false), INTER_NAME);
        assert_eq!(inter.first(), Some(&(400..=700)));
    }

    #[test]
    fn unknown_families_fall_back() {
        let mut fonts = Fonts::default();
        fonts.set_family(Some("  "));
        assert!(!fonts.is_loading(), "a blank name means Inter");
        fonts.set_family(Some("No Such Font Anywhere"));
        assert!(fonts.is_loading());
        assert!(fonts.layout("text", &STYLE, 500.0, 1.0).width > 10.0);
        fonts.set_family(None);
        assert!(fonts.layout("text", &STYLE, 500.0, 1.0).width > 10.0);
    }

    fn paragraph(text: &str, width: Option<f32>) -> Paragraph {
        Paragraph::new(&mut Fonts::default(), text, &[], &STYLE, width, 2.0)
    }

    #[test]
    fn parts_can_be_bold() {
        let text = "normal\nthe heading\nnormal";
        let mut fonts = Fonts::default();
        let mut width = |bold: &[Range<usize>]| {
            let paragraph = Paragraph::new(&mut fonts, text, bold, &STYLE, None, 2.0);
            let ends = [6, 18, 25].map(|end| paragraph.cursor(end).x);
            assert_eq!(paragraph.offset_at(Point::new(500.0, 14.0)), 18);
            ends
        };
        let heading = 11..18;
        let (plain, bold) = (width(&[]), width(std::slice::from_ref(&heading)));
        assert_eq!((plain[0], plain[2]), (bold[0], bold[2]));
        assert!(plain[1] < bold[1], "{plain:?} {bold:?}");
    }

    #[test]
    fn finds_every_character_again() {
        let text = "First line\nsecond é line\n\nfourth";
        let paragraph = paragraph(text, None);
        for (offset, _) in text.char_indices().chain([(text.len(), ' ')]) {
            let cursor = paragraph.cursor(offset);
            let point = Point::new(cursor.x + 0.1, cursor.center().y);
            assert_eq!(paragraph.offset_at(point), offset, "{cursor:?}");
        }
        assert_eq!(paragraph.cursor(0).x, 0.0);
        assert_eq!(paragraph.cursor(25).y, paragraph.cursor(11).y);
        assert!(paragraph.cursor(26).y > paragraph.cursor(25).y);
        assert_eq!(paragraph.size().h, 4.0 * paragraph.cursor(0).h);
    }

    #[test]
    fn marks_cover_every_line_of_a_selection() {
        let paragraph = paragraph("one\ntwo\nthree", None);
        assert_eq!(paragraph.marks(1..2).len(), 1);
        let marks = paragraph.marks(1..9);
        assert_eq!(marks.len(), 3);
        assert_eq!(marks[1].x, 0.0);
        assert!(paragraph.marks(4..4).is_empty());
    }

    #[test]
    fn an_empty_paragraph_still_has_a_cursor() {
        let paragraph = paragraph("", Some(100.0));
        assert_eq!(paragraph.cursor(0), Rect::new(0.0, 0.0, 0.0, 13.0));
        assert_eq!(paragraph.offset_at(Point::new(50.0, 50.0)), 0);
    }
}
