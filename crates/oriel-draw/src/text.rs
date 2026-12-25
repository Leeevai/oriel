//! Fonts, and turning text into lines of glyphs.

use crate::{Color, Picture, Pixmap, Point, Rect, Size, pixel};
use cosmic_text::{
    Align as Edge, Attrs, AttrsList, Buffer, CacheKey, CacheKeyFlags, Cursor, Ellipsize,
    EllipsizeHeightLimit, Family, FeatureTag, FontFeatures, FontSystem, LayoutGlyph, LayoutRun,
    Metrics, Shaping, Style, SwashCache, SwashContent, SwashImage, Weight, Wrap, fontdb,
    skrifa::{FontRef, MetadataProvider as _, Tag},
};
use std::{
    borrow::Cow,
    cmp::Reverse,
    collections::HashMap,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    ops::{Range, RangeInclusive},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    thread::{self, JoinHandle},
};

/// Inter with Latin, Greek and Cyrillic letters, from regular to bold.
static INTER: &[u8] = include_bytes!("../assets/Inter.ttf");
const INTER_NAME: &str = "Inter Variable";

/// Fonts whose letters are all equally wide, the best ones first.
const CODE: &[&str] = &[
    ".SF NS Mono",
    "Menlo",
    "Cascadia Mono",
    "Consolas",
    "Adwaita Mono",
    "Noto Sans Mono",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Courier New",
];
/// Where the systems have them. One file is found and read in no time, while all fonts
/// take a while.
const CODE_FILES: &[&str] = if cfg!(target_os = "macos") {
    &[
        "/System/Library/Fonts/SFNSMono.ttf",
        "/System/Library/Fonts/Menlo.ttc",
    ]
} else if cfg!(windows) {
    &["CascadiaMono.ttf", "consola.ttf"]
} else {
    &[
        "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
        "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
        "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
    ]
};
/// How large code is beside other text, so that both look alike.
const CODE_SIZE: f32 = 0.92;

/// Layouts are dropped after this many frames in which they were not used.
const LAYOUT_FRAMES: u32 = 60;

/// The words of a list only stay beside their signs if there is this much room for
/// them, as a multiple of their size.
const LEAST_ROOM: f32 = 6.0;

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

/// How the letters of a part of a text differ from the others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Face {
    /// Whether they are heavier.
    pub bold: bool,
    /// Whether they lean to the right.
    pub italic: bool,
    /// Whether they are all equally wide, as in code.
    pub code: bool,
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
    /// The family that is used instead of Inter.
    family: Option<Chosen>,
    /// The one for code, once there was some.
    code: Option<Chosen>,
    /// Counts how often other fonts were to be used.
    version: u32,
}

/// A family of fonts that is used.
#[derive(Default)]
struct Chosen {
    name: String,
    /// The weights that it comes in.
    weights: Vec<RangeInclusive<u16>>,
}

impl Chosen {
    fn new(fonts: &fontdb::Database, name: &str) -> Self {
        Self {
            name: name.to_owned(),
            weights: weights(fonts, name),
        }
    }

    /// The weight closest to `wanted` that it comes in. For any other, it would not be
    /// used at all.
    fn weight(&self, wanted: u16) -> Weight {
        let closest = self.weights.iter().map(|range| {
            let weight = wanted.clamp(*range.start(), *range.end());
            (weight.abs_diff(wanted), Reverse(weight))
        });
        Weight(closest.min().map_or(wanted, |(_, Reverse(weight))| weight))
    }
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

/// The first of the fonts for code that is there, or any other one.
fn code_family(fonts: &fontdb::Database) -> Option<String> {
    let names = |face: &fontdb::FaceInfo| Some(face.families.first()?.0.clone());
    let is_there = |name: &&&str| {
        let mut faces = fonts.faces().flat_map(|face| &face.families);
        faces.any(|(known, _)| known == **name)
    };
    let known = CODE.iter().find(is_there).map(|name| (*name).to_owned());
    known.or_else(|| fonts.faces().find(|face| face.monospaced).and_then(names))
}

/// A file with a font for code.
fn code_file() -> Option<PathBuf> {
    let folder = std::env::var_os("WINDIR").filter(|_| cfg!(windows));
    let folder = folder.map_or(PathBuf::new(), |windows| {
        PathBuf::from(windows).join("Fonts")
    });
    let mut files = CODE_FILES.iter().map(|file| folder.join(file));
    files.find(|file| file.is_file())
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
            code: None,
            version: 0,
        }
    }
}

impl Fonts {
    /// Draws text in the installed font family of that name, or in Inter.
    pub fn set_family(&mut self, name: Option<&str>) {
        let name = name.map(str::trim).filter(|name| !name.is_empty());
        if self.family.as_ref().map(|family| &*family.name) != name {
            self.family = name.map(|name| Chosen::new(self.system.db(), name));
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
        if let Some(family) = &mut self.family {
            *family = Chosen::new(self.system.db(), &family.name);
        }
        self.code = None;
        self.version = self.version.wrapping_add(1);
        self.layouts.clear();
    }

    /// Finds a font for code, if nobody needed one yet.
    fn find_code(&mut self) {
        if self.code.is_some() {
            return;
        }
        let mut name = code_family(self.system.db());
        if name.is_none() && matches!(self.installed, Installed::Unused) {
            if let Some(file) = code_file() {
                _ = self.system.db_mut().load_font_file(file);
            } else {
                self.load_installed();
            }
            name = code_family(self.system.db());
        }
        // Until there is one, it looks like other text.
        let name = name.as_deref().unwrap_or(INTER_NAME);
        self.code = Some(Chosen::new(self.system.db(), name));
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

    /// The size of `text` when it may be at most `width` wide. `scale` is the number
    /// of pixels for each unit.
    pub fn measure(&mut self, text: &str, style: &TextStyle, width: f32, scale: f32) -> Size {
        let layout = self.layout(text, style, width, scale);
        Size::new(layout.width / scale, layout.height / scale)
    }

    /// Splits text into positioned glyphs. Text that does not fit in `width` is
    /// wrapped, or cut off with an ellipsis after its last line. `scale` is the
    /// number of device pixels in a logical unit.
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

    /// Shapes text, with `faces` for some parts of it, from the first to the last. A
    /// part is on one line.
    fn shape(
        &mut self,
        text: &str,
        faces: &[(Range<usize>, Face)],
        style: &TextStyle,
        limit: Option<f32>,
        scale: f32,
    ) -> Buffer {
        if faces.iter().any(|(_, face)| face.code) {
            self.find_code();
        }
        let size = style.size * scale;
        let row = (size * style.leading).round();
        let mut buffer = Buffer::new_empty(Metrics::new(size, row));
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
        let inter = Chosen {
            name: INTER_NAME.into(),
            ..Chosen::default()
        };
        let family = self.family.as_ref().unwrap_or(&inter);
        let attrs = Attrs::new()
            .family(Family::Name(&family.name))
            .weight(family.weight(style.weight))
            .font_features(features);
        buffer.set_text(
            &tidy(text, style.lines),
            &attrs,
            Shaping::Advanced,
            Some(Edge::Left),
        );
        let starts = starts(&buffer);
        let mut faces = faces.iter().peekable();
        for (line, start) in buffer.lines.iter_mut().zip(starts) {
            let end = start + line.text().len();
            let mut list = AttrsList::new(&attrs);
            if faces.peek().is_some_and(|(part, _)| part.end <= end) {
                // Without a span of their own, letters look like those before them in a word.
                list.add_span(0..end - start, &attrs);
            }
            while let Some((part, face)) = faces.next_if(|(part, _)| part.end <= end) {
                let mut own = attrs.clone();
                let mut family = family;
                if let Some(code) = self.code.as_ref().filter(|_| face.code) {
                    family = code;
                    own = own.metrics(Metrics::new(size * CODE_SIZE, row));
                }
                let weight = if face.bold { 600 } else { style.weight };
                own = own
                    .family(Family::Name(&family.name))
                    .weight(family.weight(weight));
                if face.italic {
                    own = own.style(Style::Italic);
                }
                list.add_span(part.start - start..part.end - start, &own);
            }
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
    blocks: Vec<Block>,
    /// Height of a row in pixels.
    row: f32,
    scale: f32,
}

/// Lines that are laid out together. An item of a list has two of them beside each
/// other: the sign it begins with, and its words.
struct Block {
    buffer: Buffer,
    /// Where each line of the buffer starts in the text.
    starts: Vec<usize>,
    /// Where it is, in pixels.
    left: f32,
    top: f32,
}

/// A row of a [`Paragraph`].
pub(crate) struct Row<'a> {
    /// The part of the paragraph that it covers.
    pub area: Rect,
    /// Where the line that it belongs to starts in the text.
    start: usize,
    /// Where the block that it belongs to is, in pixels.
    at: (f32, f32),
    run: LayoutRun<'a>,
}

impl Row<'_> {
    /// Every glyph, with the offset of the character that it is for.
    pub fn spots(&self) -> impl Iterator<Item = (usize, Spot)> {
        let (left, top) = self.at;
        self.run.glyphs.iter().map(move |glyph| {
            let mut spot = Spot::new(glyph, top + self.run.line_y);
            spot.x += left;
            (self.start + glyph.start, spot)
        })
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

impl Block {
    /// The place in the buffer of a character of the text, or the closest one.
    fn cursor(&self, offset: usize) -> Cursor {
        let line = self.starts.partition_point(|&start| start <= offset);
        let line = line.saturating_sub(1);
        let length = self.buffer.lines.get(line).map(|line| line.text().len());
        let start = self.starts.get(line).copied().unwrap_or_default();
        let index = offset.saturating_sub(start).min(length.unwrap_or_default());
        Cursor::new(line, index)
    }

    /// Every row, with the block itself.
    fn runs(&self) -> impl Iterator<Item = (&Self, LayoutRun<'_>)> {
        self.buffer.layout_runs().map(move |run| (self, run))
    }

    /// Where its text begins and ends.
    fn range(&self) -> Range<usize> {
        let last = self.starts.last().zip(self.buffer.lines.last());
        let end = last.map_or(0, |(start, line)| start + line.text().len());
        self.starts.first().copied().unwrap_or_default()..end
    }
}

impl Paragraph {
    /// Lays out `text`, wrapped at `width` if there is one. The parts that have
    /// `faces` come one after the other, and none of them goes on over the end of a
    /// line. `signs` are what the items of
    /// lists begin with, from the start of their line. The words of an item stay
    /// beside its sign when they are wrapped.
    pub fn new(
        fonts: &mut Fonts,
        text: &str,
        faces: &[(Range<usize>, Face)],
        signs: &[Range<usize>],
        style: &TextStyle,
        width: Option<f32>,
        scale: f32,
    ) -> Self {
        let limit = width.map(|width| width * scale);
        let style = style.lines(0);
        let mut shape = |part: Range<usize>, limit: Option<f32>| {
            let inside = |(range, face): &(Range<usize>, Face)| {
                let within = part.start <= range.start && range.end <= part.end;
                within.then(|| (range.start - part.start..range.end - part.start, *face))
            };
            let faces: Vec<_> = faces.iter().filter_map(inside).collect();
            let buffer = fonts.shape(&text[part.clone()], &faces, &style, limit, scale);
            let starts = starts(&buffer).iter().map(|at| part.start + at).collect();
            (buffer, starts)
        };
        let (mut blocks, mut top) = (Vec::new(), 0.0);
        let mut add = |(buffer, starts): (Buffer, Vec<usize>), left: f32, goes_on: bool| {
            let height = buffer.layout_runs().last();
            let height = height.map_or(0.0, |run| run.line_top + run.line_height);
            blocks.push(Block {
                buffer,
                starts,
                left,
                top,
            });
            top += if goes_on { height } else { 0.0 };
        };
        // Where the line starts that comes next, if there is one.
        let mut next = Some(0);
        for sign in signs {
            let Some(from) = next.filter(|from| *from <= sign.start) else {
                continue;
            };
            let end = text[sign.end..].find('\n').map(|at| sign.end + at);
            let words = sign.end..end.map_or(text.len(), |end| without_return(text, end));
            let before = shape(sign.clone(), None);
            let row = before.0.layout_runs().next();
            let left = row.and_then(|row| row.cursor_position(&Cursor::new(0, sign.len())));
            let left = left.unwrap_or_default().ceil();
            // They need some room, and the other direction has its signs elsewhere.
            let room = limit.map(|limit| limit - left);
            if room.is_some_and(|room| room < style.size * scale * LEAST_ROOM) {
                continue;
            }
            let words = shape(words, room);
            if words.0.layout_runs().any(|row| row.rtl) {
                continue;
            }
            if from < sign.start {
                add(
                    shape(from..without_return(text, sign.start - 1), limit),
                    0.0,
                    true,
                );
            }
            add(before, 0.0, false);
            add(words, left, true);
            next = end.map(|end| end + 1);
        }
        if let Some(from) = next {
            add(shape(from..text.len(), limit), 0.0, true);
        }
        Self {
            blocks,
            row: (style.size * scale * style.leading).round(),
            scale,
        }
    }

    /// Every row, and the block that it is in.
    fn runs(&self) -> impl Iterator<Item = (&Block, LayoutRun<'_>)> {
        self.blocks.iter().flat_map(Block::runs)
    }

    /// How wide and high the text is.
    pub fn size(&self) -> crate::Size {
        let (mut width, mut height) = (0.0_f32, 0.0_f32);
        for (block, run) in self.runs() {
            width = width.max(block.left + run.line_w);
            height = height.max(block.top + run.line_top + run.line_height);
        }
        crate::Size::new(width / self.scale, height / self.scale)
    }

    /// Where the cursor is drawn when it is before the character at `offset`.
    /// The rectangle has no width.
    pub fn cursor(&self, offset: usize) -> Rect {
        let starts = |block: &Block| block.range().start <= offset;
        let after = self.blocks.partition_point(starts);
        let Some(block) = self.blocks.get(after.saturating_sub(1)) else {
            return self.to_units(Rect::new(0.0, 0.0, 0.0, self.row));
        };
        let cursor = block.cursor(offset);
        let mut place = Rect::new(0.0, 0.0, 0.0, self.row);
        for run in block.buffer.layout_runs() {
            if let Some(x) = run.cursor_position(&cursor) {
                place = Rect::new(x, run.line_top, 0.0, run.line_height);
            }
        }
        self.to_units(place.shifted(block.left, block.top))
    }

    /// The offset of the character boundary closest to `point`.
    pub fn offset_at(&self, point: Point) -> usize {
        let (x, y) = (point.x * self.scale, (point.y * self.scale).max(0.0));
        let below = self.blocks.partition_point(|block| block.top <= y);
        let mut at = below.saturating_sub(1);
        // Beside the first row of the words is their sign.
        let words = self.blocks.get(at).filter(|block| x < block.left);
        if words.is_some_and(|words| y < words.top + self.row) {
            at = at.saturating_sub(1);
        }
        let Some(block) = self.blocks.get(at) else {
            return 0;
        };
        let cursor = block.buffer.hit(x - block.left, y - block.top);
        let cursor = cursor.unwrap_or_default();
        let start = block.starts.get(cursor.line);
        start.map_or(0, |start| start + cursor.index)
    }

    /// The areas behind the characters in `range`.
    pub fn marks(&self, range: Range<usize>) -> Vec<Rect> {
        let row = |(block, run): (&Block, LayoutRun<'_>)| {
            let own = block.range();
            let part = range.start.max(own.start)..range.end.min(own.end);
            let (from, to) = (block.cursor(part.start), block.cursor(part.end));
            let inside = (from.line..=to.line).contains(&run.line_i) && !part.is_empty();
            let parts: Vec<_> = if inside {
                run.highlight(from, to).collect()
            } else {
                Vec::new()
            };
            let place = |(x, w)| {
                let place = Rect::new(x, run.line_top, w, run.line_height);
                self.to_units(place.shifted(block.left, block.top))
            };
            parts.into_iter().map(place).collect::<Vec<_>>()
        };
        self.runs().flat_map(row).collect()
    }

    /// Every row of the text.
    pub(crate) fn rows(&self) -> impl Iterator<Item = Row<'_>> {
        self.runs().map(|(block, run)| {
            let area = Rect::new(0.0, run.line_top, run.line_w, run.line_height);
            Row {
                area: self.to_units(area.shifted(block.left, block.top)),
                start: block.starts[run.line_i],
                at: (block.left, block.top),
                run,
            }
        })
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

/// Where a line ends whose last character is before `end`, if some files have two
/// characters there.
fn without_return(text: &str, end: usize) -> usize {
    end - usize::from(text[..end].ends_with('\r'))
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
        let paragraph = Paragraph::new(&mut fonts, "夜に駆ける", &[], &[], &STYLE, None, 1.0);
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
        // As in Georgia, and as in a font with an axis.
        let family = |weights: &[RangeInclusive<u16>]| Chosen {
            weights: weights.to_vec(),
            ..Chosen::default()
        };
        let two = family(&[400..=400, 700..=700]);
        let weights = [300, 400, 500, 550, 600, 900].map(|weight| two.weight(weight).0);
        assert_eq!(weights, [400, 400, 400, 700, 700, 700]);
        let many = family(&[300..=800, 950..=950]);
        let weights = [200, 620, 820, 900].map(|weight| many.weight(weight).0);
        assert_eq!(weights, [300, 620, 800, 950]);
        let inter = Chosen::new(&database(false), INTER_NAME);
        assert_eq!(inter.weights.first(), Some(&(400..=700)));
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
        Paragraph::new(&mut Fonts::default(), text, &[], &[], &STYLE, width, 2.0)
    }

    /// The offsets at which rows begin, with how far to the right that is.
    fn rows_of(paragraph: &Paragraph) -> Vec<(usize, f32)> {
        let rows = paragraph.rows();
        rows.map(|row| {
            (
                row.spots().next().map_or(row.start, |(at, _)| at),
                row.area.x,
            )
        })
        .collect()
    }

    #[test]
    fn the_words_of_a_list_stay_beside_their_sign() {
        let text = "Before\n\n- [ ] words that need two rows here\r\n1. one\nafter\n- last\n";
        let signs = [8..14, 45..48, 58..60];
        assert_eq!(
            signs.clone().map(|sign| &text[sign]),
            ["- [ ] ", "1. ", "- "]
        );
        let mut fonts = Fonts::default();
        let paragraph = Paragraph::new(&mut fonts, text, &[], &signs, &STYLE, Some(110.0), 2.0);
        let rows = rows_of(&paragraph);
        let left = paragraph.cursor(14).x;
        assert!(left > 15.0);
        let words: Vec<_> = rows.iter().filter(|(_, x)| *x == left).collect();
        assert_eq!(words.len(), 2, "{rows:?}");
        let second = words[1].0;
        assert_eq!(&text[second - 1..second], " ");
        // Every place is found again, but for the one between the two characters that
        // end a line.
        let places = text.char_indices().map(|(at, _)| at).chain([text.len()]);
        for offset in places.filter(|at| !text[..*at].ends_with('\r')) {
            let cursor = paragraph.cursor(offset);
            let point = Point::new(cursor.x + 0.1, cursor.center().y);
            assert_eq!(paragraph.offset_at(point), offset, "{cursor:?}");
        }
        let beside = Point::new(1.0, paragraph.cursor(second + 1).center().y);
        assert_eq!(paragraph.offset_at(beside), second);
        assert_eq!(paragraph.cursor(text.len()).x, 0.0, "a line of its own");
        assert_eq!(paragraph.size().h, 8.0 * paragraph.cursor(0).h);
        // A selection covers the sign and all rows of the words.
        assert_eq!(paragraph.marks(8..40).len(), 3);
        // Without the room for it, or in the other direction, nothing is special.
        for (text, width) in [("- a few words", 40.0), ("- מילים בעברית כאן", 60.0)] {
            let sign = std::slice::from_ref(&(0..2));
            let paragraph = Paragraph::new(&mut fonts, text, &[], sign, &STYLE, Some(width), 2.0);
            assert!(rows_of(&paragraph).iter().all(|(_, x)| *x == 0.0));
        }
    }

    #[test]
    fn parts_have_their_own_face() {
        let text = "normal\nthe heading\nnormal";
        let mut fonts = Fonts::default();
        let mut width = |faces: &[(Range<usize>, Face)]| {
            let paragraph = Paragraph::new(&mut fonts, text, faces, &[], &STYLE, None, 2.0);
            let ends = [6, 18, 25].map(|end| paragraph.cursor(end).x);
            assert_eq!(paragraph.offset_at(Point::new(500.0, 14.0)), 18);
            assert_eq!(paragraph.size().h, 3.0 * paragraph.cursor(0).h);
            (ends, paragraph)
        };
        let (bold, italic) = (
            Face {
                bold: true,
                ..Face::default()
            },
            Face {
                italic: true,
                ..Face::default()
            },
        );
        let (plain, _) = width(&[]);
        let (heavy, _) = width(&[(11..18, bold)]);
        assert_eq!((plain[0], plain[2]), (heavy[0], heavy[2]));
        assert!(plain[1] < heavy[1], "{plain:?} {heavy:?}");
        let (both, paragraph) = width(&[(7..10, italic), (11..18, bold), (19..25, bold)]);
        assert_eq!(both[..2], heavy[..2], "it only leans to the side");
        assert!(both[2] > plain[2]);
        let rows: Vec<_> = paragraph.rows().collect();
        let leans = rows[1].spots().map(|(at, spot)| (at, spot.flags));
        for (at, flags) in leans {
            assert_eq!(flags.contains(CacheKeyFlags::FAKE_ITALIC), at < 10);
        }
    }

    #[test]
    fn a_face_ends_in_the_middle_of_a_word() {
        let bold = Face {
            bold: true,
            ..Face::default()
        };
        let mut fonts = Fonts::default();
        let mut width = |faces: &[(Range<usize>, Face)]| {
            let paragraph = Paragraph::new(&mut fonts, "WWWW", faces, &[], &STYLE, None, 2.0);
            [0, 2, 4].map(|at| paragraph.cursor(at).x)
        };
        let (plain, half) = (width(&[]), width(&[(0..2, bold)]));
        assert!(half[1] > plain[1], "{plain:?} {half:?}");
        assert!((half[2] - half[1] - (plain[2] - plain[1])).abs() < 0.01);
    }

    #[test]
    fn letters_of_code_are_equally_wide() {
        let code = Face {
            code: true,
            ..Face::default()
        };
        let mut fonts = Fonts::default();
        let mut widths = || {
            let text = "ill WWW\nill WWW";
            let faces = [(8..15, code)];
            let paragraph = Paragraph::new(&mut fonts, text, &faces, &[], &STYLE, None, 2.0);
            assert_eq!(
                paragraph.cursor(8).y,
                paragraph.cursor(0).h,
                "as high as others"
            );
            while fonts.is_loading() {
                thread::yield_now();
                fonts.end_frame();
            }
            let place = |at: usize| paragraph.cursor(at).x;
            assert!(place(3) < 0.5 * (place(7) - place(4)), "other text is not");
            (place(11), place(15) - place(12))
        };
        // Where no file is known, all fonts are looked through first.
        widths();
        let (narrow, wide) = widths();
        let name = &fonts.code.as_ref().unwrap().name;
        let known = cfg!(any(target_os = "macos", windows)) || name != INTER_NAME;
        assert!(
            !known || (narrow - wide).abs() < 0.1,
            "{narrow} {wide}, {name}"
        );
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
    fn a_point_left_of_a_text_belongs_to_its_beginning() {
        let paragraph = paragraph("one\ntwo", None);
        let beside = |row: f32| Point::new(-9.0, paragraph.cursor(0).h * row);
        assert_eq!(paragraph.offset_at(beside(0.5)), 0);
        assert_eq!(paragraph.offset_at(beside(1.5)), 4);
    }

    #[test]
    fn an_empty_paragraph_still_has_a_cursor() {
        let paragraph = paragraph("", Some(100.0));
        assert_eq!(paragraph.cursor(0), Rect::new(0.0, 0.0, 0.0, 13.0));
        assert_eq!(paragraph.offset_at(Point::new(50.0, 50.0)), 0);
    }
}
