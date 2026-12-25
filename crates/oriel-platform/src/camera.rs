//! What cameras see, made ready for the mirror. All of this happens on the thread of
//! the camera, so that the panel stays quick.

use crate::{Message, Proxy};
use oriel_draw::{Picture, Pixmap};
use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
};

/// How much closer a camera can come.
const CLOSEST: f32 = 4.0;
/// What the weights of a pixel are together. With no more than that, all sums fit into
/// 16 bits, of which processors add up many at once.
const ONE: u16 = 1 << 8;

/// Blue, green and red, or a brightness with its colour. The last one means nothing.
type Pixel = [u8; 4];

/// What is needed from a camera.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lens {
    /// The name of the camera, or a part of it. Without one, the system chooses.
    pub camera: String,
    /// The width and the height of its pictures, in pixels. What does not fit in is
    /// cut off.
    pub size: (usize, usize),
    /// Whether left and right are swapped, as in a mirror.
    pub flipped: bool,
    /// How much larger everything is than it has to be.
    pub zoom: f32,
}

/// What became of a camera.
#[derive(Debug)]
pub enum Sight {
    /// The system asks the person whether Oriel may use it.
    Asked,
    /// It works.
    On {
        /// The names of all cameras.
        names: Vec<String>,
        /// The name of this one.
        used: String,
    },
    /// There is a new picture.
    Picture(Film),
    /// The person or the system does not let Oriel use it.
    Denied,
    /// There is none.
    Missing,
    /// It does not work, or another program has it.
    Broken,
}

/// Where a camera leaves its pictures. Only the last one stays there, so that nothing
/// piles up when they come faster than they are shown.
#[derive(Clone, Debug, Default)]
pub struct Film(Arc<Mutex<Option<Picture>>>);

impl From<Picture> for Film {
    fn from(picture: Picture) -> Self {
        Self(Arc::new(Mutex::new(Some(picture))))
    }
}

impl Film {
    /// Takes the last picture, if there is a new one.
    pub fn take(&self) -> Option<Picture> {
        lock(&self.0).take()
    }
}

/// Waits for something that threads share. What one that failed left there is fine.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a camera is on for. Its thread looks here for what is needed, and says here
/// what became of it.
pub(crate) struct Task {
    lens: Mutex<Lens>,
    wanted: AtomicBool,
    film: Film,
    proxy: Proxy,
}

impl Task {
    pub fn new(lens: &Lens, proxy: Proxy) -> Arc<Self> {
        Arc::new(Self {
            lens: Mutex::new(lens.clone()),
            wanted: AtomicBool::new(true),
            film: Film::default(),
            proxy,
        })
    }

    /// Whether the camera is still needed.
    pub fn is_wanted(&self) -> bool {
        self.wanted.load(Ordering::Relaxed)
    }

    /// Tells the thread that it is not.
    pub fn end(&self) {
        self.wanted.store(false, Ordering::Relaxed);
    }

    /// What is needed now.
    pub fn lens(&self) -> Lens {
        lock(&self.lens).clone()
    }

    /// Changes what is needed. Returns whether that is possible while the camera is on.
    pub fn change(&self, lens: &Lens) -> bool {
        let mut current = lock(&self.lens);
        let same = current.camera == lens.camera;
        if same {
            current.clone_from(lens);
        }
        same
    }

    /// Says what became of the camera.
    pub fn say(&self, sight: Sight) {
        if self.is_wanted() {
            self.proxy.send(Message::Camera(sight));
        }
    }

    /// Whether another picture is needed. It is not while the last one was not taken.
    pub fn needs_more(&self) -> bool {
        self.is_wanted() && lock(&self.film.0).is_none()
    }

    /// Shows what the camera sees.
    pub fn show(&self, raw: &Raw) {
        if let Some(map) = develop(raw, &self.lens()) {
            self.leave(Picture::new(map));
        }
    }

    /// Leaves a picture, and says so if nobody was told about an earlier one.
    fn leave(&self, picture: Picture) {
        if lock(&self.film.0).replace(picture).is_none() {
            self.say(Sight::Picture(self.film.clone()));
        }
    }
}

/// Which of the cameras is called like that, or has that in its name.
pub(crate) fn called<'a>(names: impl Iterator<Item = &'a str>, wanted: &str) -> Option<usize> {
    let wanted = wanted.trim().to_lowercase();
    let names: Vec<String> = names.map(str::to_lowercase).collect();
    let find = |fits: &dyn Fn(&String) -> bool| names.iter().position(fits);
    (!wanted.is_empty())
        .then(|| find(&|name| *name == wanted).or_else(|| find(&|name| name.contains(&wanted))))
        .flatten()
}

/// How the bytes of a picture are arranged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
// Every system has its own way.
#[allow(dead_code)]
pub(crate) enum Format {
    /// Blue, green, red, and one that means nothing.
    Bgrx,
    /// Red, green, blue.
    Rgb,
    /// Two brightnesses with the colour that they share: Y, U, Y, V.
    Yuyv,
    /// All brightnesses first, then a colour for every four of them: U, V.
    Nv12,
}

/// A picture as it comes from a camera.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Raw<'a> {
    pub width: usize,
    pub height: usize,
    /// How many bytes there are from one row to the next.
    pub stride: usize,
    pub format: Format,
    /// Whether the last row comes first.
    pub upside_down: bool,
    pub bytes: &'a [u8],
}

impl Raw<'_> {
    /// Whether all rows are there.
    fn is_whole(&self) -> bool {
        let (width, rows) = match self.format {
            Format::Bgrx => (self.width * 4, self.height),
            Format::Rgb => (self.width * 3, self.height),
            Format::Yuyv => (self.width.next_multiple_of(2) * 2, self.height),
            Format::Nv12 => (
                self.width.next_multiple_of(2),
                self.height + self.height.div_ceil(2),
            ),
        };
        // The last row may end early.
        let needed = (rows.max(1) - 1) * self.stride + width;
        self.width > 0 && self.height > 0 && self.stride >= width && self.bytes.len() >= needed
    }

    /// Copies some pixels of a row, from an even one on.
    fn row(&self, y: usize, first: usize, out: &mut [Pixel]) {
        let y = if self.upside_down {
            self.height - 1 - y
        } else {
            y
        };
        let row = &self.bytes[y * self.stride..];
        match self.format {
            Format::Bgrx => {
                let (pixels, _) = row[first * 4..].as_chunks::<4>();
                for (out, pixel) in out.iter_mut().zip(pixels) {
                    *out = *pixel;
                }
            }
            Format::Rgb => {
                let (pixels, _) = row[first * 3..].as_chunks::<3>();
                for (out, [red, green, blue]) in out.iter_mut().zip(pixels) {
                    *out = [*blue, *green, *red, 0];
                }
            }
            Format::Yuyv => {
                let (pairs, _) = row[first * 2..].as_chunks::<4>();
                for (out, &[one, u, other, v]) in out.chunks_mut(2).zip(pairs) {
                    for (out, y) in out.iter_mut().zip([one, other]) {
                        *out = [y, u, v, 0];
                    }
                }
            }
            Format::Nv12 => {
                let colors = &self.bytes[(self.height + y / 2) * self.stride..];
                let (colors, _) = colors[first..].as_chunks::<2>();
                let pairs = out.chunks_mut(2).zip(row[first..].chunks(2));
                for ((out, row), &[u, v]) in pairs.zip(colors) {
                    for (out, y) in out.iter_mut().zip(row) {
                        *out = [*y, u, v, 0];
                    }
                }
            }
        }
    }

    /// What such pixels look like.
    fn colors(&self, pixels: &[Pixel], out: &mut Vec<u32>) {
        match self.format {
            Format::Bgrx | Format::Rgb => out.extend(
                pixels
                    .iter()
                    .map(|&[blue, green, red, _]| u32::from_be_bytes([255, red, green, blue])),
            ),
            Format::Yuyv | Format::Nv12 => {
                out.extend(pixels.iter().map(|&[y, u, v, _]| color(y, u, v)));
            }
        }
    }
}

/// The colour of a brightness with its U and V, as cameras mean them.
fn color(y: u8, u: u8, v: u8) -> u32 {
    let y = ((u16::from(y.saturating_sub(16)) * 149 + 64) >> 7) as i16;
    let (u, v) = (i16::from(u) - 128, i16::from(v) - 128);
    let byte = |value: i16| value.clamp(0, 255) as u8;
    let red = y + ((v * 102 + 32) >> 6);
    let green = y - ((u * 25 + v * 52 + 32) >> 6);
    let blue = y + ((u * 129 + 32) >> 6);
    u32::from_be_bytes([255, byte(red), byte(green), byte(blue)])
}

/// The pixels that make up one of the result along one side: the first of them, and
/// how much each counts.
struct Taps {
    first: usize,
    weights: Vec<u16>,
}

/// Shows `length` pixels from `start` on as `target` ones. The source has `source`.
fn taps(start: f32, length: f32, source: usize, target: usize) -> Vec<Taps> {
    let ratio = length / target as f32;
    let reach = ratio.max(1.0);
    let place = |at: usize| {
        let middle = start + (at as f32 + 0.5) * ratio;
        // Those whose middle is within reach.
        let first = ((middle - reach + 0.5).floor().max(0.0) as usize).min(source - 1);
        let last = ((middle + reach - 0.5).ceil() as usize).clamp(first + 1, source);
        let shares: Vec<f32> = (first..last)
            .map(|at| (1.0 - (at as f32 + 0.5 - middle).abs() / reach).max(0.0))
            .collect();
        let scale = f32::from(ONE) / shares.iter().sum::<f32>();
        // Together, they have to be one. Otherwise, bright areas would change. That is
        // why the sums are rounded instead of the weights.
        let (mut sum, mut given) = (0.0, 0);
        let weights = shares.iter().map(|share| {
            sum += share * scale;
            let weight = sum.round() as u16 - given;
            given += weight;
            weight
        });
        let weights = weights.collect();
        Taps { first, weights }
    };
    (0..target).map(place).collect()
}

/// How to make a row as wide as the lens. All pixels get their first part, then all their
/// second one, and so on: processors are quickest with plain loops over many pixels.
struct Columns {
    firsts: Vec<usize>,
    weights: Vec<Vec<[u16; 4]>>,
}

impl Columns {
    /// Rows begin with the pixel `first` of the source.
    fn new(taps: &[Taps], first: usize) -> Self {
        let most = taps.iter().map(|taps| taps.weights.len()).max();
        let weights = |at: usize| {
            let weight = |taps: &Taps| taps.weights.get(at).copied().unwrap_or(0);
            taps.iter().map(|taps| [weight(taps); 4]).collect()
        };
        Self {
            firsts: taps.iter().map(|taps| taps.first - first).collect(),
            weights: (0..most.unwrap_or(0)).map(weights).collect(),
        }
    }

    /// Adds the parts of all pixels. After its last pixel, the row needs as many others as
    /// a pixel has parts.
    fn add(&self, row: &[Pixel], picked: &mut [Pixel], sums: &mut [[u16; 4]]) {
        for (at, weights) in self.weights.iter().enumerate() {
            let row = &row[at..];
            for (picked, first) in picked.iter_mut().zip(&self.firsts) {
                *picked = row[*first];
            }
            let parts = picked.as_flattened().iter().zip(weights.as_flattened());
            for (sum, (value, weight)) in sums.as_flattened_mut().iter_mut().zip(parts) {
                *sum += u16::from(*value) * weight;
            }
        }
    }
}

/// Rounds the sums, and begins new ones.
fn finish(sums: &mut [[u16; 4]], out: &mut [Pixel]) {
    let sums = sums.as_flattened_mut();
    for (out, sum) in out.as_flattened_mut().iter_mut().zip(&*sums) {
        *out = (sum >> 8) as u8;
    }
    sums.fill(ONE / 2);
}

/// The part of a picture that fills the lens: left, top, width and height.
fn part(width: usize, height: usize, lens: &Lens) -> [f32; 4] {
    let (width, height) = (width as f32, height as f32);
    let (w, h) = (lens.size.0 as f32, lens.size.1 as f32);
    let scale = (width / w).min(height / h) / lens.zoom.clamp(1.0, CLOSEST);
    let (w, h) = (w * scale, h * scale);
    // Faces are a little above the middle.
    [(width - w) / 2.0, (height - h) * 0.45, w, h]
}

/// Cuts out what the lens shows, in its size. Nothing comes of a damaged picture.
pub(crate) fn develop(raw: &Raw, lens: &Lens) -> Option<Pixmap> {
    let (width, height) = lens.size;
    if !raw.is_whole() || width == 0 || height == 0 {
        return None;
    }
    let [left, top, w, h] = part(raw.width, raw.height, lens);
    let mut columns = taps(left, w, raw.width, width);
    let rows = taps(top, h, raw.height, height);
    // Two pixels can share a colour, so they are read together.
    let first = columns.iter().map(|taps| taps.first).min()? / 2 * 2;
    let last = columns.iter().map(|taps| taps.first + taps.weights.len());
    let wide = last.max()? - first;
    if lens.flipped {
        columns.reverse();
    }
    let columns = Columns::new(&columns, first);
    // The rows that were read already, which the next ones need too.
    let deepest = rows.iter().map(|taps| taps.weights.len()).max()?;
    let mut held = vec![(usize::MAX, vec![[0; 4]; wide]); deepest];
    let mut sums = vec![[ONE / 2; 4]; wide];
    let mut row = vec![[0; 4]; wide + columns.weights.len()];
    let mut narrow_sums = vec![[ONE / 2; 4]; width];
    let mut narrow = vec![[0; 4]; width];
    let mut pixels = Vec::with_capacity(width * height);
    for taps in &rows {
        for (y, weight) in (taps.first..).zip(&taps.weights) {
            let (known, source) = &mut held[y % deepest];
            if *known != y {
                raw.row(y, first, source);
                *known = y;
            }
            let values = source.as_flattened().iter();
            for (sum, value) in sums.as_flattened_mut().iter_mut().zip(values) {
                *sum += u16::from(*value) * weight;
            }
        }
        finish(&mut sums, &mut row);
        columns.add(&row, &mut narrow, &mut narrow_sums);
        finish(&mut narrow_sums, &mut narrow);
        raw.colors(&narrow, &mut pixels);
    }
    Some(Pixmap::from_pixels(width, height, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lens(width: usize, height: usize) -> Lens {
        Lens {
            size: (width, height),
            zoom: 1.0,
            ..Lens::default()
        }
    }

    /// Pixels with a number each, which is their blue.
    fn numbered(width: usize, height: usize) -> Vec<u8> {
        let pixels = (0..width * height).flat_map(|at| [at as u8, 0, 0, 0]);
        pixels.collect()
    }

    fn raw(width: usize, height: usize, bytes: &[u8]) -> Raw<'_> {
        Raw {
            width,
            height,
            stride: width * 4,
            format: Format::Bgrx,
            upside_down: false,
            bytes,
        }
    }

    fn blues(map: &Pixmap) -> Vec<u32> {
        map.pixels().iter().map(|pixel| pixel & 255).collect()
    }

    #[test]
    fn a_picture_in_the_right_size_stays_as_it_is() {
        let bytes = numbered(4, 3);
        let map = develop(&raw(4, 3, &bytes), &lens(4, 3)).unwrap();
        assert_eq!(blues(&map), (0..12).collect::<Vec<_>>());
        assert_eq!(map.pixels()[1] >> 24, 255, "nothing shines through");
    }

    #[test]
    fn a_mirror_swaps_left_and_right() {
        let bytes = numbered(4, 2);
        let flipped = Lens {
            flipped: true,
            ..lens(4, 2)
        };
        let map = develop(&raw(4, 2, &bytes), &flipped).unwrap();
        assert_eq!(blues(&map), [3, 2, 1, 0, 7, 6, 5, 4]);
    }

    #[test]
    fn the_last_row_can_come_first() {
        let bytes = numbered(2, 3);
        let raw = Raw {
            upside_down: true,
            ..raw(2, 3, &bytes)
        };
        let map = develop(&raw, &lens(2, 3)).unwrap();
        assert_eq!(blues(&map), [4, 5, 2, 3, 0, 1]);
    }

    #[test]
    fn what_does_not_fit_is_cut_off() {
        let bytes = numbered(6, 2);
        let map = develop(&raw(6, 2, &bytes), &lens(2, 2)).unwrap();
        assert_eq!(blues(&map), [2, 3, 8, 9], "the middle");
    }

    #[test]
    fn the_zoom_goes_to_the_middle() {
        let bytes = numbered(8, 1);
        let close = Lens {
            zoom: 2.0,
            ..lens(8, 1)
        };
        let map = develop(&raw(8, 1, &bytes), &close).unwrap();
        let blues = blues(&map);
        assert!(blues[0] >= 1 && blues[7] <= 6, "{blues:?}");
        assert!(blues.is_sorted());
    }

    #[test]
    fn one_colour_stays_that_colour_in_every_size() {
        let bytes = [200, 100, 50, 0].repeat(37 * 23);
        // From many pixels for one to several of one.
        for (width, height) in [(1, 1), (2, 1), (4, 3), (10, 7), (37, 23), (90, 41)] {
            let map = develop(&raw(37, 23, &bytes), &lens(width, height)).unwrap();
            assert_eq!((map.width(), map.height()), (width, height));
            assert!(map.pixels().iter().all(|pixel| *pixel == 0xFF32_64C8));
        }
    }

    #[test]
    fn every_way_to_arrange_the_bytes_is_read() {
        // A pure red in every one of them, 2 by 2 pixels large.
        let cases: [(Format, usize, Vec<u8>); 4] = [
            (Format::Bgrx, 8, [0, 0, 255, 9].repeat(4)),
            (Format::Rgb, 6, [255, 0, 0].repeat(4)),
            (Format::Yuyv, 4, [81, 90, 81, 240].repeat(2)),
            (Format::Nv12, 2, vec![81, 81, 81, 81, 90, 240]),
        ];
        for (format, stride, bytes) in cases {
            let raw = Raw {
                width: 2,
                height: 2,
                stride,
                format,
                upside_down: false,
                bytes: &bytes,
            };
            let map = develop(&raw, &lens(2, 2)).unwrap();
            for pixel in map.pixels() {
                let [_, r, g, b] = pixel.to_be_bytes();
                assert!(r > 250 && g < 5 && b < 5, "{format:?}: {r} {g} {b}");
            }
        }
    }

    #[test]
    fn colours_that_two_pixels_share_go_to_both() {
        // A green and a red pair, 5 pixels wide, so that the last one is alone.
        let row = |one: u8, u: u8, v: u8, other: u8| [one, u, other, v];
        let (green, red) = (row(145, 54, 34, 145), row(81, 90, 240, 81));
        let yuyv: Vec<u8> = [green, red, green].concat();
        let nv12 = [145, 145, 81, 81, 145, 0, 54, 34, 90, 240, 54, 34];
        let cases = [(Format::Yuyv, 12, &yuyv[..]), (Format::Nv12, 6, &nv12[..])];
        for (format, stride, bytes) in cases {
            let raw = Raw {
                stride,
                format,
                ..raw(5, 1, bytes)
            };
            let map = develop(&raw, &lens(5, 1)).unwrap();
            let names = map.pixels().iter().map(|pixel| {
                let [_, r, g, b] = pixel.to_be_bytes();
                match (r > 250, g > 250, b < 5) {
                    (true, false, true) => 'r',
                    (false, true, true) => 'g',
                    _ => '?',
                }
            });
            assert_eq!(names.collect::<String>(), "ggrrg", "{format:?}");
            // From the third one on.
            let close = Lens {
                zoom: 4.0,
                ..lens(1, 1)
            };
            let map = develop(&raw, &close).unwrap();
            let [_, r, g, _] = map.pixels()[0].to_be_bytes();
            assert!(r > 250 && g < 5, "{format:?}: the middle is red");
        }
    }

    #[test]
    fn the_weights_of_a_pixel_are_always_one() {
        for (source, target) in [(1280, 1012), (1280, 506), (640, 1012), (3000, 1), (7, 3)] {
            for taps in taps(0.0, source as f32, source, target) {
                assert_eq!(
                    taps.weights.iter().sum::<u16>(),
                    ONE,
                    "{source} to {target}"
                );
                assert!(taps.first + taps.weights.len() <= source);
            }
        }
    }

    #[test]
    fn a_damaged_picture_is_left_out() {
        let bytes = numbered(4, 3);
        assert!(develop(&raw(4, 4, &bytes), &lens(4, 4)).is_none());
        assert!(develop(&raw(0, 0, &[]), &lens(4, 4)).is_none());
        assert!(develop(&raw(4, 3, &bytes), &lens(0, 3)).is_none());
        let narrow = Raw {
            stride: 3,
            ..raw(4, 3, &bytes)
        };
        assert!(develop(&narrow, &lens(4, 3)).is_none());
    }

    #[test]
    fn a_camera_is_found_by_a_part_of_its_name() {
        let names = ["Desk View Camera", "FaceTime HD Camera", "Camera"];
        let find = |wanted: &str| called(names.into_iter(), wanted);
        assert_eq!(find("facetime"), Some(1));
        assert_eq!(find("camera"), Some(2), "one that is called just that");
        assert_eq!(find("view "), Some(0));
        assert_eq!(find(" "), None);
        assert_eq!(find("webcam"), None);
    }

    #[test]
    fn only_the_last_picture_waits() {
        let told = Arc::new(Mutex::new(Vec::new()));
        let hears = told.clone();
        let proxy = Proxy::new(move |message| hears.lock().unwrap().push(message));
        let task = Task::new(&lens(4, 3), proxy);
        let bytes = numbered(4, 3);
        assert!(task.needs_more());
        task.show(&raw(4, 3, &bytes));
        assert!(!task.needs_more(), "nobody took it yet");
        task.show(&raw(4, 3, &bytes));
        let film = match told.lock().unwrap().as_slice() {
            [Message::Camera(Sight::Picture(film))] => film.clone(),
            other => panic!("once is enough: {other:?}"),
        };
        assert!(film.take().is_some());
        assert_eq!(film.take(), None);
        task.show(&raw(4, 3, &bytes));
        assert_eq!(
            told.lock().unwrap().len(),
            2,
            "somebody has to be told again"
        );
        task.end();
        film.take();
        task.show(&raw(4, 3, &bytes));
        assert_eq!(told.lock().unwrap().len(), 2, "nobody needs it any more");
    }

    #[test]
    fn another_camera_needs_a_new_start() {
        let task = Task::new(&lens(4, 3), Proxy::new(|_| {}));
        assert!(task.change(&lens(8, 6)));
        assert_eq!(task.lens().size, (8, 6));
        let other = Lens {
            camera: "another".into(),
            ..lens(8, 6)
        };
        assert!(!task.change(&other));
        assert_eq!(task.lens(), lens(8, 6));
    }
}
