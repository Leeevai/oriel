//! A computer that does not exist, to have something to show.

use jiff::SignedDuration;
use oriel_core::{
    calendar::{Access, Event},
    clipboard::ClipContent,
    counters::{self, Amount, Command, What},
    launcher::App,
    media::MediaState,
    notes::Note,
    settings::Settings,
    stats::{
        BatteryInfo, BatteryState, CpuSample, DiskInfo, Flow, GpuSample, MemorySample, ProcessInfo,
        StatsSnapshot,
    },
};
use oriel_draw::{
    Cache, Canvas, Color, Icon, IconStyle, Paint, Path, Picture, Pixmap, Point, Ramp, Rect, Size,
};
use oriel_ui::{Cover, Screen, State};
use std::sync::{Arc, LazyLock};

const GB: u64 = 1 << 30;

/// The artwork of the first track. It takes longer to make than all the rest.
static LANTERNS: LazyLock<Option<Arc<Cover>>> = LazyLock::new(|| artwork(&cover()));

/// Everything as it could be on some afternoon.
pub fn state(settings: Settings, scale: f32) -> State {
    let size = Size {
        w: 1512.0,
        h: 982.0,
    };
    let mut state = State::new(
        settings,
        Screen {
            size,
            scale,
            notch: None,
        },
    );
    state.screens = vec!["Built-in Display".into(), "Studio Display".into()];
    // A Tuesday, at 14:32:08.
    state.set_time(1_796_740_328_000, 0);
    play(&mut state, "Paper Lanterns", 223.0, 97.2, LANTERNS.clone());
    state.battery = Some(BatteryInfo {
        percent: 73.0,
        state: BatteryState::Discharging,
        time_to_empty: Some(4 * 3600 + 1500),
        health: Some(94.0),
        cycles: Some(182),
        power: Some(7.4),
        ..BatteryInfo::default()
    });
    for step in 0..60 {
        let stats = measurement(f64::from(step));
        state.history.push(&stats);
        state.stats = Some(stats);
    }
    let copied = [
        ("Meet at the pier at six, bring the lanterns", "Messages", 3),
        ("https://example.org/tide-tables/2026", "Safari", 12),
        ("fn flare(radius: f32) -> Path", "Zed", 40),
        ("#ff8a5c", "Figma", 61),
        ("Low Tide Club — Night Swim (2024)", "Music", 95),
        ("The quick brown fox jumps over the lazy dog", "Notes", 130),
        ("+1 555 0100", "Contacts", 400),
    ];
    for (text, app, minutes_ago) in copied.iter().rev() {
        let content = ClipContent::plain(*text);
        let then = state.unix - minutes_ago * 60_000;
        state.clips.push(content, Some((*app).to_string()), then);
    }
    let pinned = state.clips.entries(false)[1].id;
    state.clips.set_pinned(pinned, true);
    for (name, size, is_dir) in [
        ("Night Swim.jpg", 2_418_000, false),
        ("tide-tables.pdf", 318_000, false),
        ("Lanterns", 0, true),
        ("notes.md", 4_200, false),
    ] {
        state.shelf.add(
            &format!("/Users/sam/Desktop/{name}"),
            size,
            is_dir,
            state.unix,
        );
    }
    let photo = Picture::new(cover());
    state
        .pictures
        .insert("/Users/sam/Desktop/Night Swim.jpg".into(), photo);
    let path = |name: &str| format!("/Applications/{name}.app");
    let app = |(name, ..): &(&str, _, _)| App {
        name: (*name).into(),
        path: path(name),
    };
    state.set_apps(APPS.iter().map(app).collect());
    for (name, icon, colors) in APPS {
        let picture = Picture::new(app_icon(*icon, *colors));
        state.icons.insert(path(name), Some(picture));
    }
    let notes = NOTES.iter().map(|(text, minutes_ago)| Note {
        file: format!("{minutes_ago}.md"),
        text: (*text).into(),
        changed: state.unix - minutes_ago * 60_000,
    });
    state.notes.take_in(notes.collect());
    let today = state.time.date();
    for (text, count, streak) in COUNTERS {
        let (name, what) = counters::read(text, state.here()).expect("it can be read");
        state.counters.obey(Command::Add { name, what }, today);
        if let Some(What::Tally(tally)) = state.counters.list.last_mut().map(|new| &mut new.what) {
            (tally.count, tally.streak) = (Amount::whole(*count), *streak);
        }
    }
    state.access = Access::Unasked;
    let midnight = state.time.start_of_day();
    let events = EVENTS.iter().map(|(day, (from, to), title, place, color)| {
        let at = |minutes: i64| midnight + SignedDuration::from_mins(day * DAY + minutes);
        let is_call = place.is_empty() && *title != "Lantern night";
        Event {
            title: (*title).into(),
            start: at(*from),
            end: at(*to),
            all_day: (to - from) % DAY == 0,
            place: (*place).into(),
            link: if is_call {
                "https://meet.google.com/abc-defg-hij".into()
            } else {
                String::new()
            },
            color: Some(*color),
        }
    });
    state.agenda.set("sample", events.collect());
    for (name, times) in [("Browser", 9), ("Editor", 7), ("Chat", 5), ("Mail", 3)] {
        for _ in 0..times {
            state.uses.count(&path(name), state.unix);
        }
    }
    state
}

/// Minutes in a day.
const DAY: i64 = 24 * 60;
const BLUE: [u8; 3] = [0x3D, 0x9B, 0xFF];
const GREEN: [u8; 3] = [0x30, 0xD1, 0x58];
const PINK: [u8; 3] = [0xFF, 0x5C, 0x8A];

/// Which day after today, from when to when in minutes, what, where, and its colour.
type Planned = (i64, (i64, i64), &'static str, &'static str, [u8; 3]);

/// What happens around that afternoon.
const EVENTS: &[Planned] = &[
    (-7, (600, 660), "Sail repair", "Harbour workshop", GREEN),
    (-4, (1080, 1200), "Choir", "Old customs house", PINK),
    (-1, (0, 2 * DAY), "Mira is in town", "", PINK),
    (0, (420, 480), "Morning swim", "East pier", GREEN),
    (0, (570, 600), "Standup", "", BLUE),
    (0, (840, 900), "Tide tables review", "Room 4", BLUE),
    (0, (875, 905), "Call with the lighthouse", "", BLUE),
    (0, (1080, 1200), "Choir", "Old customs house", PINK),
    (1, (570, 600), "Standup", "", BLUE),
    (1, (720, 780), "Lunch with Noor", "The Net Loft", GREEN),
    (4, (0, DAY), "Lantern night", "", PINK),
    (4, (1260, 1500), "Lanterns on the water", "East pier", PINK),
    (6, (840, 900), "Tide tables review", "Room 4", BLUE),
    (9, (600, 630), "Dentist", "12 Mill Lane", GREEN),
    (13, (840, 900), "Tide tables review", "Room 4", BLUE),
    (17, (0, 5 * DAY), "Days off", "", GREEN),
    (24, (1080, 1200), "Choir", "Old customs house", PINK),
];

/// What is counted there, how much of it there was, and on how many days in a row
/// there was enough.
const COUNTERS: &[(&str, u32, u32)] = &[
    ("Water 8 glasses", 5, 6),
    ("Books 12 in total", 7, 0),
    ("Trip to the coast 14 Feb", 0, 0),
];

/// The notes on that computer, and how many minutes ago they were written.
const NOTES: &[(&str, u64)] = &[
    (
        "# Lantern night\n\n\
         - [x] Ask Mira about the boat\n\
         - [x] Forty paper lanterns\n\
         - [ ] Matches, and a spare box\n\
         - [ ] Blankets for the pier\n\n\
         High tide is at 21:40, so everyone should be there by nine. \
         Bring the small speaker, the big one does not like salt water.",
        4,
    ),
    (
        "Words for the postcard\nThe sea was loud and we were not.",
        64,
    ),
    (
        "Books to give back\nThe Lighthouse Keeper's Year\nSalt",
        1500,
    ),
    (
        "Paint for the shed\n2.5 l, the blue with the number 5011",
        4400,
    ),
    ("Soup\nLeek, potato, too much pepper", 9000),
];

/// The applications of that computer, with what their icons show.
const APPS: &[(&str, Icon, [&str; 2])] = &[
    ("Books", Icon::BookOpen, ["#ffb14a", "#f2762e"]),
    ("Browser", Icon::Compass, ["#5cc8ff", "#1f6ff2"]),
    ("Calculator", Icon::Calculator, ["#6c727c", "#33363d"]),
    ("Calendar", Icon::CalendarBlank, ["#ff7a70", "#e0362f"]),
    ("Camera", Icon::Camera, ["#9aa2ad", "#565c66"]),
    ("Chat", Icon::ChatCircle, ["#7be97a", "#1fae4b"]),
    ("Editor", Icon::Code, ["#4a5570", "#1c2130"]),
    ("Files", Icon::Folder, ["#7cc4ff", "#2f7fe6"]),
    ("Games", Icon::GameController, ["#c58bff", "#7a3ff2"]),
    ("Mail", Icon::EnvelopeSimple, ["#6fd0ff", "#2470f0"]),
    ("Maps", Icon::MapPin, ["#8fe38a", "#2aa56a"]),
    ("Music", Icon::MusicNotes, ["#ff7a9c", "#f0355f"]),
    ("Notes", Icon::NotePencil, ["#ffe07a", "#f0ad1e"]),
    ("Photos", Icon::Image, ["#ffb1d2", "#c65bd8"]),
    ("Podcasts", Icon::Microphone, ["#cf8cff", "#8a36d9"]),
    ("Recorder", Icon::Waveform, ["#ff8f6b", "#d8382e"]),
    ("Settings", Icon::GearSix, ["#a5abb5", "#666c77"]),
    ("Terminal", Icon::TerminalWindow, ["#4d5159", "#16181c"]),
    ("Translate", Icon::Translate, ["#66d9d0", "#1b8f9e"]),
    ("Videos", Icon::FilmStrip, ["#8796ff", "#3d46d8"]),
    ("Weather", Icon::CloudArrowDown, ["#8fd3ff", "#3a8de0"]),
];

/// An icon for an application: a symbol on a rounded square.
fn app_icon(icon: Icon, colors: [&str; 2]) -> Pixmap {
    let mut target = Pixmap::new(128, 128);
    let (area, mut cache) = (target.bounds(), Cache::new());
    let mut canvas = Canvas::new(&mut target, &mut cache, 1.0, area);
    canvas.set_corner_smoothing(0.6);
    let body = Rect::new(0.0, 0.0, 128.0, 128.0).inset(10.0);
    let colors = colors.map(|hex| Color::from_hex(hex).unwrap());
    canvas.rounded(body, 25.0, Paint::vertical(body, &colors));
    let white = Color::rgb(255, 255, 255);
    canvas.icon(body.centered(66.0, 66.0), icon, IconStyle::Filled, white);
    target
}

fn measurement(step: f64) -> StatsSnapshot {
    let wave = |speed: f64, apart: f64| 0.5 + 0.5 * (step * speed + apart).sin();
    let mix = |one: f64, other: f64| (0.6 * wave(one, 0.0) + 0.4 * wave(other, 2.0)) as f32;
    let cores = |core: usize| (6.0 + 70.0 * wave(0.21, core as f64 * 1.7).powi(2)) as f32;
    StatsSnapshot {
        cpu: CpuSample {
            total: 8.0 + 34.0 * mix(0.31, 1.7),
            per_core: (0..8).map(cores).collect(),
        },
        memory: MemorySample {
            used: (15.2e9 + 1.8e9 * wave(0.09, 0.0)) as u64,
            total: 24 * GB,
            available: 8 * GB,
            swap_used: GB / 2,
            swap_total: 2 * GB,
        },
        network: Flow {
            incoming: 2.6e6 * wave(0.4, 0.3) * wave(1.9, 0.0),
            outgoing: 0.4e6 * wave(0.7, 0.0),
        },
        disks: vec![DiskInfo {
            name: "Macintosh HD".into(),
            mount: "/".into(),
            total: 995_000_000_000,
            available: 425_000_000_000,
        }],
        traffic: Flow {
            incoming: 12.4e9 + 2e6 * step,
            outgoing: 1.9e9 + 3e5 * step,
        },
        address: Some("192.168.1.24".into()),
        drives: Some(Flow {
            incoming: 48e6 * wave(0.33, 1.1).powi(8),
            outgoing: 0.3e6 + 9e6 * wave(0.61, 0.4).powi(4),
        }),
        gpus: vec![GpuSample {
            name: "Apple M4".into(),
            utilization: 6.0 + 30.0 * mix(0.17, 0.9),
            ..GpuSample::default()
        }],
        top_processes: [
            ("Safari", 14.2),
            ("Music", 6.1),
            ("Zed", 3.8),
            ("Window Server", 2.9),
            ("Messages", 1.7),
            ("Finder", 0.9),
            ("Notes", 0.4),
            ("Calendar", 0.2),
        ]
        .iter()
        .enumerate()
        .map(|(index, (name, cpu))| ProcessInfo {
            pid: 100 + index as u32,
            name: (*name).to_string(),
            cpu: *cpu,
        })
        .collect(),
        temperature: Some(51.0),
        load: Some([1.9 + step.sin() as f32 * 0.4, 2.2, 2.0]),
        uptime: 3 * 86_400 + 5 * 3600,
        process_count: 412,
    }
}

/// Measures the computer once more.
pub fn measure(state: &mut State, step: u32, now: f64) {
    let stats = measurement(step.into());
    state.history.push(&stats);
    (state.stats, state.measured) = (Some(stats), now);
}

/// Goes on to another track, with artwork in other colours.
pub fn play_other(state: &mut State) {
    play(state, "Long Way Down", 187.0, 0.0, artwork(&other_cover()));
}

/// Goes back to the track that plays at the beginning.
pub fn play_first(state: &mut State) {
    play(state, "Paper Lanterns", 223.0, 0.0, LANTERNS.clone());
}

fn play(state: &mut State, title: &str, duration: f64, elapsed: f64, cover: Option<Arc<Cover>>) {
    state.media = MediaState {
        available: true,
        playing: true,
        title: title.into(),
        artist: "Low Tide Club".into(),
        album: "Night Swim".into(),
        app_name: "Music".into(),
        duration: Some(duration),
        elapsed: Some(elapsed),
        timestamp: Some(state.unix),
        rate: 1.0,
        ..MediaState::default()
    };
    state.cover = cover;
}

fn artwork(image: &Pixmap) -> Option<Arc<Cover>> {
    Cover::new(&image.to_png(), 512).map(Arc::new)
}

/// Artwork for another one: light that falls into deep water.
pub fn other_cover() -> Pixmap {
    let mut target = Pixmap::new(512, 512);
    let (area, mut cache) = (target.bounds(), Cache::new());
    let mut canvas = Canvas::new(&mut target, &mut cache, 1.0, area);
    let color = |hex| Color::from_hex(hex).unwrap();
    let whole = Rect::new(0.0, 0.0, 512.0, 512.0);
    let water = ["#7be0c4", "#1f9e9a", "#0c4a6e", "#071b33"].map(color);
    canvas.rect(whole, Paint::vertical(whole, &water));
    for (at, width) in [(90.0, 60.0), (230.0, 96.0), (400.0, 44.0)] {
        let mut beam = Path::new();
        beam.move_to(Point::new(at, 0.0))
            .line_to(Point::new(at + width, 0.0))
            .line_to(Point::new(at + width * 2.2 - 60.0, 420.0))
            .line_to(Point::new(at - 90.0, 420.0));
        beam.close();
        let light = ["#e8fff2", "#1f9e9a"].map(|hex| color(hex).faded(0.22));
        canvas.fill_path(&beam, Paint::vertical(whole, &light));
    }
    for (x, y, size) in [
        (150.0, 330.0, 15.0),
        (300.0, 402.0, 9.0),
        (356.0, 270.0, 6.0),
    ] {
        canvas.circle(Point::new(x, y), size, color("#e8fff2").faded(0.6));
    }
    target
}

/// Artwork for a song that does not exist: lanterns over the sea at night.
fn cover() -> Pixmap {
    let mut target = Pixmap::new(512, 512);
    let (area, mut cache) = (target.bounds(), Cache::new());
    let mut canvas = Canvas::new(&mut target, &mut cache, 1.0, area);
    let color = |hex| Color::from_hex(hex).unwrap();
    let whole = Rect::new(0.0, 0.0, 512.0, 512.0);
    let sky = ["#1a1440", "#4a2a6b", "#c2566d", "#f7a86b"].map(color);
    canvas.rect(
        Rect { h: 340.0, ..whole },
        Paint::vertical(Rect { h: 340.0, ..whole }, &sky),
    );
    let sea = Rect {
        y: 336.0,
        h: 176.0,
        ..whole
    };
    canvas.rect(
        sea,
        Paint::vertical(sea, &["#a34a66", "#2b1c4f", "#120d2e"].map(color)),
    );
    canvas.circle(Point::new(256.0, 336.0), 66.0, color("#ffd9a0").faded(0.9));
    canvas.rect(
        sea,
        Paint::vertical(sea, &["#a34a66", "#2b1c4f", "#120d2e"].map(color)),
    );
    for (i, width) in [150.0, 118.0, 92.0, 54.0].into_iter().enumerate() {
        let line = Rect::new(256.0 - width / 2.0, 350.0 + 20.0 * i as f32, width, 5.0);
        canvas.rounded(line, 2.5, color("#ffd9a0").faded(0.55 - 0.1 * i as f32));
    }
    let lanterns = [
        (120.0, 150.0, 34.0),
        (380.0, 96.0, 26.0),
        (300.0, 208.0, 20.0),
        (206.0, 70.0, 16.0),
    ];
    for (x, y, size) in lanterns {
        canvas.circle(Point::new(x, y), size * 2.1, color("#ffb45e").faded(0.16));
        let paper = Rect::new(x - size * 0.75, y - size, size * 1.5, size * 2.0);
        let light = ["#ffe2a8", "#ff9a4d"].map(color);
        canvas.rounded(paper, size * 0.6, Paint::vertical(paper, &light));
        let mut string = Path::new();
        string
            .move_to(Point::new(x, y + size))
            .line_to(Point::new(x, y + size * 1.7));
        canvas.stroke_path(&string, size * 0.1, color("#ff9a4d"));
    }
    target
}

/// Somebody in front of a camera, at home in the evening. It fills the size, and what
/// does not fit in is cut off, as with a real camera.
pub fn portrait(width: usize, height: usize) -> Picture {
    const WIDE: f32 = 1280.0;
    const HIGH: f32 = 720.0;
    let mut target = Pixmap::new(width, height);
    let (area, mut cache) = (target.bounds(), Cache::new());
    let scale = (width as f32 / WIDE).max(height as f32 / HIGH);
    let mut canvas = Canvas::new(&mut target, &mut cache, scale, area);
    canvas.shift(
        (width as f32 / scale - WIDE) / 2.0,
        (height as f32 / scale - HIGH) * 0.45,
    );
    let color = |hex| Color::from_hex(hex).unwrap();
    let whole = Rect::new(0.0, 0.0, WIDE, HIGH);
    canvas.rect(
        whole,
        Paint::Linear {
            from: Point::new(0.0, 0.0),
            to: Point::new(WIDE, HIGH * 0.8),
            ramp: Ramp::even(&["#c98f78", "#7c5a73", "#3a3352"].map(color)),
        },
    );
    // The window, with the last light of the day.
    let window = Rect::new(70.0, 40.0, 330.0, 420.0);
    let sky = ["#5b6fa8", "#d98f86", "#ffcf97"].map(color);
    canvas.rounded(window.inset(-12.0), 10.0, color("#e9cdb8"));
    canvas.rect(window, Paint::vertical(window, &sky));
    canvas.circle(Point::new(180.0, 372.0), 34.0, color("#fff0cf").faded(0.9));
    canvas.rect(window.centered(9.0, 420.0), color("#e9cdb8"));
    canvas.rect(window.centered(330.0, 9.0), color("#e9cdb8"));
    // A shelf with books, and a lamp.
    canvas.rounded(Rect::new(930.0, 330.0, 350.0, 14.0), 3.0, color("#251f38"));
    let books = [
        ("#e2a15c", 118.0),
        ("#4f8a8b", 140.0),
        ("#c25b56", 104.0),
        ("#d8d0c4", 128.0),
    ];
    for (at, (hex, tall)) in books.into_iter().enumerate() {
        let left = 958.0 + 33.0 * at as f32;
        let book = Rect::new(left, 330.0 - tall, 29.0, tall);
        canvas.rounded(book, 3.0, color(hex));
        canvas.rect(
            Rect::new(left, 354.0 - tall, 29.0, 5.0),
            Color::WHITE.faded(0.35),
        );
    }
    canvas.circle(
        Point::new(1190.0, 230.0),
        128.0,
        color("#ffcf97").faded(0.16),
    );
    canvas.circle(Point::new(1190.0, 230.0), 52.0, color("#ffe3b8"));
    canvas.rect(Rect::new(1186.0, 280.0, 8.0, 50.0), color("#251f38"));
    person(&mut canvas, Point::new(640.0, 0.0));
    Picture::new(target)
}

/// Head and shoulders, below a place.
fn person(canvas: &mut Canvas, top: Point) {
    let color = |hex| Color::from_hex(hex).unwrap();
    let at = |x: f32, y: f32| Point::new(top.x + x, top.y + y);
    let round = |x: f32, y: f32, w: f32, h: f32| Rect::new(top.x + x, top.y + y, w, h);
    let skin = ["#f3c3a0", "#dd9f7d"].map(color);
    let hair = color("#35223a");
    // Hair behind the head.
    canvas.rounded(round(-148.0, 118.0, 296.0, 372.0), 146.0, hair);
    // The shoulders, in a pullover.
    let mut body = Path::new();
    body.move_to(at(-330.0, 740.0))
        .curve_to(at(-322.0, 560.0), at(-250.0, 520.0), at(-96.0, 482.0))
        .line_to(at(96.0, 482.0))
        .curve_to(at(250.0, 520.0), at(322.0, 560.0), at(330.0, 740.0));
    body.close();
    let knit = ["#3f8f8c", "#235a63"].map(color);
    canvas.fill_path(
        &body,
        Paint::vertical(round(-330.0, 482.0, 660.0, 240.0), &knit),
    );
    canvas.rounded(round(-62.0, 400.0, 124.0, 128.0), 50.0, color("#cf8f6f"));
    canvas.stroke_path(
        Path::new().move_to(at(-92.0, 484.0)).curve_to(
            at(-60.0, 556.0),
            at(60.0, 556.0),
            at(92.0, 484.0),
        ),
        22.0,
        color("#54a7a2"),
    );
    // The face.
    let face = round(-112.0, 148.0, 224.0, 296.0);
    canvas.rounded(face, 110.0, Paint::vertical(face, &skin));
    for x in [-62.0, 62.0] {
        canvas.circle(at(x, 356.0), 22.0, color("#e9806f").faded(0.28));
        canvas.circle(at(x * 0.74, 300.0), 10.5, color("#2a1b2b"));
        canvas.circle(at(x * 0.74 + 3.5, 296.0), 3.2, Color::WHITE);
        canvas.stroke_path(
            Path::new().move_to(at(x * 0.74 - 19.0, 272.0)).curve_to(
                at(x * 0.74 - 8.0, 264.0),
                at(x * 0.74 + 8.0, 264.0),
                at(x * 0.74 + 19.0, 272.0),
            ),
            6.0,
            hair,
        );
    }
    canvas.stroke_path(
        Path::new().move_to(at(-2.0, 312.0)).curve_to(
            at(-12.0, 340.0),
            at(-8.0, 346.0),
            at(5.0, 346.0),
        ),
        4.5,
        color("#c27f62"),
    );
    canvas.stroke_path(
        Path::new().move_to(at(-34.0, 378.0)).curve_to(
            at(-18.0, 400.0),
            at(18.0, 400.0),
            at(34.0, 378.0),
        ),
        7.0,
        color("#a8483f"),
    );
    // Hair in front, parted on one side.
    let mut fringe = Path::new();
    fringe
        .move_to(at(-124.0, 300.0))
        .curve_to(at(-140.0, 150.0), at(-70.0, 104.0), at(0.0, 106.0))
        .curve_to(at(82.0, 106.0), at(142.0, 160.0), at(124.0, 300.0))
        .curve_to(at(112.0, 232.0), at(70.0, 196.0), at(-20.0, 180.0))
        .curve_to(at(-70.0, 204.0), at(-108.0, 240.0), at(-124.0, 300.0));
    fringe.close();
    canvas.fill_path(&fringe, hair);
}
