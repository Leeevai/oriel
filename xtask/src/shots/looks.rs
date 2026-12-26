//! The panel in situations that are easy to forget.

use super::{
    CALENDAR, CLIPBOARD, COUNTERS, HOME, LAUNCHER, MIRROR, NOTES, SETTINGS, SHELF, STATS, Shot,
    TIMERS, TRANSLATE, WELCOME,
};
use crate::sample;
use oriel_core::{
    calendar::{Access, Agenda},
    clipboard::ClipContent,
    counters::{self, Counters},
    launcher::Uses,
    media::MediaState,
    notes::{Note, Notes},
    settings::{
        Background, Gauge, Glance, Graph, Icons, Idle, Metric, MirrorShape, Motion, Numbers,
        OpenOn, Page, PageIcons, SECTIONS, Shape, Tint, Visualizer,
    },
    sound::Sound,
    stats::DiskInfo,
    themes::THEMES,
    timers::{Command, Over, Phase, Plan},
    translate::{Answer, Problem, Question, Translated},
    versions::Search,
};
use oriel_draw::{Color, Picture, Pixmap, Point, Rect};
use oriel_ui::{
    Button, Camera, Cover, Event, Forgotten, Key, Modifiers, News, Peek, Shell, State, Wishes,
};
use std::sync::Arc;

type Change = fn(&mut State);

/// Where "…" is beside a notch, for the pages that do not fit.
const MORE: (f32, f32) = (430.0, 18.0);

/// Settings at their limits, on screens with and without a notch.
pub(super) const LIMITS: &[(&str, Change)] = &[
    ("narrow", |state| state.settings.panel.width = NARROWEST),
    ("narrow-notch", |state| {
        notch(state);
        state.settings.panel.width = NARROWEST;
    }),
    ("low", |state| state.settings.panel.height = 80.0),
    ("low-notch", |state| {
        notch(state);
        state.settings.panel.height = 80.0;
    }),
    ("small", |State { settings, .. }| {
        settings.panel.width = NARROWEST;
        settings.panel.height = 80.0;
        settings.appearance.font_size = 140.0;
        settings.appearance.padding = 32.0;
    }),
    ("large", |State { settings, .. }| {
        settings.panel.width = 900.0;
        settings.panel.height = 180.0;
        settings.appearance.font_size = 80.0;
        settings.appearance.padding = 8.0;
    }),
    ("loud", |state| state.settings.appearance.font_size = 140.0),
    ("square", |State { settings, .. }| {
        let look = &mut settings.appearance;
        (look.corner_radius, look.corner_smoothing, look.flare) = (0.0, 0.0, 0.0);
        (look.border, look.shadow, look.padding) = (100.0, 0.0, 8.0);
    }),
    ("round", |State { settings, .. }| {
        let look = &mut settings.appearance;
        (look.corner_radius, look.corner_smoothing, look.flare) = (48.0, 100.0, 28.0);
        (look.opacity, look.shadow, look.glow) = (30.0, 100.0, 100.0);
        settings.panel.idle_height = 60.0;
        settings.panel.idle_width = 400.0;
    }),
];

/// The least width of the panel.
const NARROWEST: f32 = 280.0;
/// What is drawn at the limits besides the pictures of the documentation.
pub(super) const LIMITED: &[&str] = &[
    "calendar-denied",
    "closed-battery-low",
    "closed-volume",
    "closed-speakers",
    "launcher-own",
    "timers-quick",
    "timers-typed",
    "timers-two",
    "timers-many",
    "timers-stopwatch",
    "timers-rounds",
    "counters-none",
    "counters-typed",
    "counters-days",
    "settings-panel",
    "settings-colour",
    "settings-newer",
    "welcome",
    "translate-old",
    "notes-list",
    "notes-delete",
    "clipboard-deleted",
    "clipboard-preview",
    "clipboard-preview-picture",
    "clipboard-preview-files",
    "clipboard-preview-color",
    "clipboard-glimpse",
];

/// A note with everything that stands out in one.
const MARKED: &str = "# The *big* boat trip\n\
    Ask **Mira** first, she has *all* the maps, and ~~Tom~~ Ada has `boat.key`.\n\
    > It was _not_ my turn to steer, and there was no wind.\n\
    > - And who said that?\n\
    ---\n\
    1. Look at the [tide table](https://example.org/tides)\n\
    2. Read https://example.org/a_long_way\n\
    - [x] Pack the `red` tent\n\
    - snake_case_names and 2 * 3 * 4 stay";
const FENCED: &str = "## Setting up\n\
    ```sh\n\
    for name in *.md; do\n    \
        echo \"$name\" # **not** bold\n\
    done\n\
    ```\n\
    Then `make all`, and with a \\*sign\\* it is done.\n\
    ```\n\
    A line that is too long for one row goes on in the next one, as everywhere\n\
    ```";

fn marked(state: &mut State) {
    state.notes = known_notes(&[MARKED, FENCED]);
}

pub(super) const LOOKS: &[Shot] = &[
    Shot::new("closed-idle", 60.0, None).with(nothing_plays),
    Shot::new("closed-1x", 60.0, None).scaled(1.0),
    Shot::new("closed-glances", 60.0, None).with(|state| {
        nothing_plays(state);
        state.settings.panel.closed_left = vec![Glance::Date, Glance::Time];
        state.settings.panel.closed_right = vec![Glance::Cpu, Glance::Battery];
    }),
    Shot::new("closed-glances-music", 60.0, None).with(|state| {
        state.settings.panel.closed_left = vec![Glance::Time];
        state.settings.panel.closed_right = vec![Glance::Event, Glance::Memory];
    }),
    Shot::new("closed-glances-notch", 60.0, None).with(|state| {
        nothing_plays(state);
        notch(state);
        state.settings.panel.closed_left = vec![Glance::Event];
        state.settings.panel.closed_right = vec![Glance::Network, Glance::Power];
    }),
    Shot::new("closed-notch", 60.0, None).with(notch),
    Shot::new("closed-notch-files", 60.0, None).with(|state| {
        nothing_plays(state);
        notch(state);
    }),
    Shot::new("closed-notch-timer", 60.0, None).with(|state| {
        notch(state);
        count(state, &[("Tea", 1240, 461)]);
    }),
    Shot::new("closed-notch-title", 60.0, None).with(|state| {
        notch(state);
        state.settings.player.closed_title = true;
        state.shelf.clear();
    }),
    Shot::new("closed-notch-full", 60.0, None).with(|state| {
        notch(state);
        state.settings.player.closed_title = true;
        state.settings.panel.closed_left = vec![Glance::Time, Glance::Date];
        state.settings.panel.closed_right = vec![Glance::Battery, Glance::Cpu, Glance::Memory];
        count(state, &[("Tea", 1240, 461)]);
    }),
    Shot::new("closed-full", 60.0, None).with(|state| {
        state.settings.player.closed_title = true;
        state.settings.panel.closed_left = vec![Glance::Time, Glance::Date];
        state.settings.panel.closed_right = vec![Glance::Battery, Glance::Cpu, Glance::Memory];
        count(state, &[("Tea", 1240, 461)]);
    }),
    Shot::new("closed-narrow", 60.0, None).with(|state| {
        state.settings.panel.idle_width = 40.0;
        state.shelf.clear();
    }),
    Shot::new("closed-narrow-files", 60.0, None).with(|state| {
        nothing_plays(state);
        state.settings.panel.idle_width = 40.0;
    }),
    Shot::new("closed-narrow-timer", 60.0, None).with(|state| {
        state.settings.panel.idle_width = 40.0;
        count(state, &[("Tea", 1240, 461)]);
    }),
    Shot::new("closed-narrow-alone", 60.0, None).with(|state| {
        nothing_plays(state);
        state.settings.panel.idle_width = 40.0;
        state.settings.panel.closed_left = vec![Glance::Time];
        count(state, &[("Tea", 1240, 461)]);
        state.shelf.clear();
    }),
    Shot::new("closed-notch-power", 100.0, None)
        .with(|state| {
            nothing_plays(state);
            notch(state);
        })
        .then(|shell, state, now| {
            shell.tell(state, News::Power, 60.0, now);
        }),
    Shot::new("closed-notch-track", 100.0, None)
        .with(notch)
        .then(|shell, state, now| {
            shell.tell(state, News::Track, 60.0, now);
        }),
    Shot::new("closed-glances-1x", 60.0, None)
        .with(|state| {
            nothing_plays(state);
            state.settings.panel.closed_left = vec![Glance::Time];
            state.settings.panel.closed_right = vec![Glance::Temperature, Glance::Battery];
        })
        .scaled(1.0),
    Shot::new("closed-track", 100.0, None).then(|shell, state, now| {
        shell.tell(state, News::Track, 60.0, now);
    }),
    Shot::new("closed-event", 100.0, None).then(|shell, state, now| {
        let news = News::Event {
            title: "Call with the lighthouse".into(),
            minutes: 5,
            call: true,
        };
        shell.tell(state, news, 60.0, now);
    }),
    Shot::new("closed-goal", 100.0, None).then(|shell, state, now| {
        let news = News::Goal {
            name: "Water".into(),
            progress: "3 of 8 glasses".into(),
        };
        shell.tell(state, news, 60.0, now);
    }),
    Shot::new("closed-power", 100.0, None).then(|shell, state, now| {
        shell.tell(state, News::Power, 60.0, now);
    }),
    Shot::new("closed-battery-low", 100.0, None)
        .with(|state| drain(state, 20.0, 6120))
        .then(|shell, state, now| {
            shell.tell(state, News::LowBattery, 60.0, now);
        }),
    Shot::new("closed-battery-very-low", 100.0, None)
        .with(|state| {
            nothing_plays(state);
            light(state);
            drain(state, 10.0, 2520);
        })
        .then(|shell, state, now| {
            shell.tell(state, News::LowBattery, 60.0, now);
        }),
    Shot::new("closed-battery-low-notch", 100.0, None)
        .with(|state| {
            notch(state);
            drain(state, 19.0, 0);
        })
        .then(|shell, state, now| {
            shell.tell(state, News::LowBattery, 60.0, now);
        }),
    Shot::new("closed-volume", 100.0, None)
        .with(|state| play_through(state, "MacBook Pro Speakers", 0.62, false))
        .then(|shell, state, now| shell.tell(state, News::Volume, 60.0, now)),
    Shot::new("closed-volume-muted", 100.0, None)
        .with(|state| {
            notch(state);
            play_through(state, "MacBook Pro Speakers", 0.62, true);
        })
        .then(|shell, state, now| shell.tell(state, News::Volume, 60.0, now)),
    Shot::new("closed-speakers", 100.0, None)
        .with(|state| {
            light(state);
            play_through(state, "AirPods Pro", 0.45, false);
        })
        .then(|shell, state, now| shell.tell(state, News::Speakers, 60.0, now)),
    Shot::new("closed-timer", 60.0, None).with(|state| {
        nothing_plays(state);
        count(state, &[("Tea", 240, 61)]);
    }),
    Shot::new("closed-timer-music", 60.0, None).with(|state| {
        count(state, &[("Tea", 1240, 461)]);
    }),
    Shot::new("closed-timer-over", 60.0, None).with(|state| {
        nothing_plays(state);
        count(state, &[("Tea", 240, 240)]);
    }),
    Shot::new("closed-timer-news", 100.0, None)
        .with(|state| {
            nothing_plays(state);
            count(state, &[("Tea", 240, 240)]);
        })
        .then(|shell, state, now| {
            let (name, length) = ("Tea".into(), 240_000);
            let news = News::Timer(Over::Countdown { name, length });
            shell.tell(state, news, 60.0, now);
        }),
    Shot::new("closed-break-news", 100.0, None).then(|shell, state, now| {
        let (over, next) = (Phase::Work, Phase::Pause);
        shell.tell(state, News::Timer(Over::Phase { over, next }), 60.0, now);
    }),
    Shot::new("closed-stopwatch", 60.0, None).with(|state| {
        nothing_plays(state);
        before(state, 7_273_000, Command::ToggleStopwatch);
    }),
    Shot::new("home-1x", 200.0, HOME).scaled(1.0),
    Shot::new("home-notch", 200.0, HOME).with(notch),
    Shot::new("home-notch-pages", 320.0, HOME)
        .with(|state| {
            notch(state);
            count(state, &[("Tea", 240, 240)]);
        })
        .then(|shell, state, now| click(shell, state, MORE, Button::Primary, now)),
    Shot::new("home-notch-pages-light", 320.0, HOME)
        .with(|state| {
            notch(state);
            light(state);
        })
        .then(|shell, state, now| {
            click(shell, state, MORE, Button::Primary, now);
            press(shell, state, Key::Down, now);
        }),
    Shot::new("home-notch-choose", 320.0, HOME)
        .with(notch)
        .then(|shell, state, now| {
            click(shell, state, MORE, Button::Primary, now);
            press(shell, state, Key::Up, now);
            press(shell, state, Key::Enter, now);
        }),
    Shot::new("home-notch-pin", 260.0, HOME)
        .with(notch)
        .then(|shell, state, now| {
            // The icon of the clipboard.
            click(shell, state, (95.0, 18.0), Button::Secondary, now);
        }),
    Shot::new("home-notch-pinned", 220.0, HOME).with(|state| {
        notch(state);
        state.settings.panel.pinned = vec![Page::Stats, Page::Home, Page::Mirror];
    }),
    Shot::new("home-notch-below", 260.0, HOME).with(|state| {
        notch(state);
        state.settings.panel.icons = PageIcons::Below;
    }),
    Shot::new("home-notch-few", 260.0, HOME).with(|state| {
        notch(state);
        state.settings.panel.width = 480.0;
    }),
    Shot::new("translate-notch", 280.0, TRANSLATE).with(notch),
    Shot::new("home-notch-narrow", 220.0, HOME).with(|state| {
        notch(state);
        narrow(state);
        state.settings.panel.show_clock = true;
    }),
    Shot::new("home-notch-clock", 220.0, HOME).with(|state| {
        notch(state);
        state.settings.panel.show_clock = true;
    }),
    Shot::new("home-narrowest-clock", 220.0, HOME).with(|state| {
        state.settings.panel.width = NARROWEST;
        state.settings.panel.show_clock = true;
        state.settings.appearance.font_size = 140.0;
    }),
    Shot::new("home-idle", 200.0, HOME).with(nothing_plays),
    Shot::new("home-idle-calm", 200.0, HOME).with(|state| {
        nothing_plays(state);
        state.agenda = Agenda::default();
    }),
    Shot::new("home-idle-hands", 200.0, HOME).with(|state| {
        nothing_plays(state);
        state.settings.player.idle = Idle::Hands;
    }),
    Shot::new("home-idle-hands-light", 200.0, HOME).with(|state| {
        nothing_plays(state);
        light(state);
        state.settings.player.idle = Idle::Hands;
    }),
    Shot::new("home-idle-narrow", 200.0, HOME).with(|state| {
        nothing_plays(state);
        narrow(state);
    }),
    Shot::new("home-idle-alone", 200.0, HOME).with(|state| {
        nothing_plays(state);
        state.settings.stats.home.clear();
    }),
    Shot::new("home-idle-player", 200.0, HOME).with(|state| {
        nothing_plays(state);
        state.settings.player.idle = Idle::Player;
    }),
    Shot::new("home-scripts", 200.0, HOME).with(|state| {
        state.media.title = "夜に駆ける 🌙".into();
        state.media.artist = "فيروز".into();
    }),
    Shot::new("home-typeface", 200.0, HOME).with(|state| {
        state.settings.appearance.font = "Avenir Next".into();
    }),
    Shot::new("home-serif", 200.0, HOME).with(|state| {
        state.settings.appearance.font = "Georgia".into();
    }),
    Shot::new("home-theme-artwork", 200.0, HOME).with(|state| theme(state, "Artwork")),
    Shot::new("home-theme-graphite", 200.0, HOME).with(|state| theme(state, "Graphite")),
    Shot::new("home-theme-paper", 200.0, HOME).with(|state| theme(state, "Paper")),
    Shot::new("home-theme-ocean", 200.0, HOME).with(|state| theme(state, "Ocean")),
    Shot::new("home-theme-forest", 200.0, HOME).with(|state| theme(state, "Forest")),
    Shot::new("home-theme-sunset", 200.0, HOME).with(|state| theme(state, "Sunset")),
    Shot::new("home-theme-grape", 200.0, HOME).with(|state| theme(state, "Grape")),
    Shot::new("home-theme-rose", 200.0, HOME).with(|state| theme(state, "Rose")),
    Shot::new("home-theme-neon", 200.0, HOME).with(|state| theme(state, "Neon")),
    Shot::new("home-theme-contrast", 200.0, HOME).with(|state| theme(state, "Contrast")),
    Shot::new("home-cover-white", 200.0, HOME).with(|state| {
        theme(state, "Artwork");
        plain_cover(state, 0xFFFF_FFFF);
    }),
    Shot::new("home-cover-black", 200.0, HOME).with(|state| {
        theme(state, "Artwork");
        plain_cover(state, 0xFF00_0000);
    }),
    Shot::new("home-cover-yellow", 200.0, HOME).with(|state| {
        theme(state, "Artwork");
        plain_cover(state, 0xFFFF_E600);
    }),
    Shot::new("home-cover-yellow-light", 200.0, HOME).with(|state| {
        light(state);
        plain_cover(state, 0xFFFF_E600);
    }),
    Shot::new("home-cover-blue-light", 200.0, HOME).with(|state| {
        light(state);
        state.settings.appearance.background = Background::Artwork;
        plain_cover(state, 0xFF10_1080);
    }),
    Shot::new("home-cover-white-light", 200.0, HOME).with(|state| {
        light(state);
        plain_cover(state, 0xFFFF_FFFF);
    }),
    Shot::new("home-visualizer-bars", 200.0, HOME).with(|state| {
        state.settings.player.home_visualizer = Visualizer::Bars;
    }),
    Shot::new("home-visualizer-wave", 200.0, HOME).with(|state| {
        state.settings.player.home_visualizer = Visualizer::Wave;
        state.settings.player.visualizer_tint = Tint::Rainbow;
    }),
    Shot::new("home-visualizer-mirror", 200.0, HOME).with(|state| {
        state.settings.player.home_visualizer = Visualizer::Mirror;
        state.settings.player.visualizer_tint = Tint::Rainbow;
    }),
    Shot::new("home-visualizer-rings", 200.0, HOME).with(|state| {
        state.settings.player.home_visualizer = Visualizer::Rings;
    }),
    Shot::new("home-rings", 200.0, HOME).with(|state| {
        state.settings.stats.home_style = Gauge::Rings;
        state.settings.stats.home = Metric::ALL[..4].to_vec();
    }),
    Shot::new("home-graphs", 200.0, HOME).with(|state| {
        state.settings.stats.home_style = Gauge::Graphs;
    }),
    Shot::new("home-numbers", 200.0, HOME).with(|state| {
        state.settings.stats.home_style = Gauge::Numbers;
    }),
    Shot::new("home-artwork", 200.0, HOME).with(|state| {
        state.settings.appearance.background = Background::Artwork;
    }),
    Shot::new("home-light", 200.0, HOME).with(light),
    Shot::new("home-contrast", 200.0, HOME).with(contrast),
    Shot::new("home-narrow", 200.0, HOME).with(narrow),
    Shot::new("home-island", 220.0, HOME).with(|state| {
        state.settings.panel.shape = Shape::Island;
    }),
    Shot::new("home-long", 200.0, HOME).with(|state| {
        state.media.title = "A Title That Goes On and On and Does Not Seem to End".into();
        state.media.artist = "Somebody with an Equally Long Name, and All of Their Friends".into();
        state.media.album.clear();
    }),
    Shot::new("shelf-menu", 240.0, SHELF).then(|shell, state, now| {
        click(shell, state, (230.0, 70.0), Button::Secondary, now);
    }),
    Shot::new("shelf-empty", 200.0, SHELF).with(|state| {
        state.shelf.clear();
    }),
    Shot::new("shelf-unsent", 200.0, SHELF).with(|state| {
        state.unsent = Some("Not available now".into());
    }),
    Shot::new("shelf-unsent-green", 200.0, SHELF).with(|state| {
        state.unsent = Some("Not available now".into());
        theme(state, "Artwork");
        plain_cover(state, 0xFF20_FF40);
    }),
    Shot::new("shelf-light", 200.0, SHELF).with(light),
    Shot::new("shelf-names", 200.0, SHELF).with(long_names),
    Shot::new("shelf-bar", 200.0, SHELF)
        .with(long_names)
        .then(|shell, state, now| move_to(shell, state, (300.0, 160.0), now)),
    Shot::new("clipboard-menu", 300.0, CLIPBOARD).then(|shell, state, now| {
        click(shell, state, (240.0, 130.0), Button::Secondary, now);
    }),
    Shot::new("clipboard-empty", 300.0, CLIPBOARD).with(|state| {
        for id in state
            .clips
            .entries(false)
            .iter()
            .map(|entry| entry.id)
            .collect::<Vec<_>>()
        {
            state.clips.remove(id);
        }
    }),
    Shot::new("clipboard-light", 300.0, CLIPBOARD).with(light),
    Shot::new("clipboard-sure", 300.0, CLIPBOARD).then(ask_to_clear),
    Shot::new("clipboard-sure-light", 300.0, CLIPBOARD)
        .with(light)
        .then(ask_to_clear),
    Shot::new("clipboard-deleted", 300.0, CLIPBOARD)
        .with(|state| {
            let id = state.clips.entries(false)[3].id;
            let entries = state.clips.remove(id).into_iter().collect();
            state.forgotten = vec![Forgotten {
                entries,
                until: f64::INFINITY,
            }];
        })
        .then(|shell, state, now| {
            move_to(shell, state, (300.0, 150.0), now);
            move_to(shell, state, (300.0, 160.0), now);
        }),
    Shot::new("clipboard-preview", 400.0, CLIPBOARD)
        .with(|state| copied(state, ClipContent::plain(LETTER)))
        .then(preview),
    Shot::new("clipboard-preview-code", 400.0, CLIPBOARD)
        .with(|state| {
            light(state);
            copied(state, ClipContent::plain(CODE));
        })
        .then(preview),
    Shot::new("clipboard-picture", 400.0, CLIPBOARD)
        .with(copied_picture)
        .then(small_picture),
    Shot::new("clipboard-preview-picture", 400.0, CLIPBOARD)
        .with(|state| {
            copied_picture(state);
            state.peek = Some(Peek {
                entry: state.clips.at(0).unwrap().id,
                picture: Some(lamps(1000, 625)),
                ..Peek::default()
            });
        })
        .then(|shell, state, now| {
            small_picture(shell, state, now);
            preview(shell, state, now);
        }),
    Shot::new("clipboard-preview-files", 400.0, CLIPBOARD)
        .with(|state| {
            let paths = [
                "/Users/sam/Desktop/Night Swim.jpg",
                "/Users/sam/Documents/Lake/tide-tables.pdf",
                "/Users/sam/Documents/Lake",
                "/Users/sam/Desktop/how-lanterns-are-made-from-paper-and-wire-in-winter.md",
            ];
            let paths = paths.map(String::from).to_vec();
            copied(state, ClipContent::Files { paths });
            state.peek = Some(Peek {
                entry: state.clips.at(0).unwrap().id,
                sizes: vec![Some(2_418_000), Some(318_000), None, Some(4_200)],
                ..Peek::default()
            });
        })
        .then(preview),
    Shot::new("clipboard-preview-color", 400.0, CLIPBOARD)
        .with(|state| copied(state, ClipContent::plain("#ff8a5c")))
        .then(preview),
    Shot::new("clipboard-glimpse", 300.0, CLIPBOARD)
        .with(|state| copied(state, ClipContent::plain(LETTER)))
        .then(|shell, state, now| {
            move_to(shell, state, (240.0, 89.0), now);
            move_to(shell, state, (240.0, 90.0), now);
        }),
    Shot::new("clipboard-contrast", 300.0, CLIPBOARD).with(|state| {
        light(state);
        contrast(state);
    }),
    Shot::new("launcher-new", 310.0, LAUNCHER).with(|state| {
        state.uses = Uses::default();
        state.icons.clear();
    }),
    Shot::new("launcher-keys", 310.0, LAUNCHER).then(|shell, state, now| {
        for key in [Key::Down, Key::Right, Key::Down, Key::Right] {
            press(shell, state, key, now);
        }
    }),
    Shot::new("launcher-found", 310.0, LAUNCHER).then(|shell, state, now| {
        type_in(shell, state, "ca", now);
        press(shell, state, Key::Down, now);
    }),
    Shot::new("launcher-sum", 310.0, LAUNCHER).then(|shell, state, now| {
        type_in(shell, state, "1249 + 19%", now);
    }),
    Shot::new("launcher-units", 310.0, LAUNCHER)
        .with(|state| state.settings.general.numbers = Numbers::Comma)
        .then(|shell, state, now| {
            type_in(shell, state, "26,2 mi in m", now);
        }),
    Shot::new("launcher-angle", 310.0, LAUNCHER)
        .with(|state| {
            state.settings.panel.width = NARROWEST;
            state.settings.appearance.font_size = 140.0;
        })
        .then(|shell, state, now| {
            type_in(shell, state, "sin(90)", now);
        }),
    Shot::new("launcher-own", 310.0, LAUNCHER).then(|shell, state, now| {
        type_in(shell, state, "hide", now);
    }),
    Shot::new("launcher-setting", 360.0, LAUNCHER).then(|shell, state, now| {
        type_in(shell, state, "announce charger", now);
        press(shell, state, Key::Enter, now);
    }),
    Shot::new("launcher-timer", 310.0, LAUNCHER).then(|shell, state, now| {
        type_in(shell, state, "9 min pasta", now);
    }),
    Shot::new("launcher-marks", 310.0, LAUNCHER)
        .with(|state| {
            state.settings.launcher.bookmarks = vec![
                "Tide tables tides.example.org".into(),
                "Timetable https://trains.example.org/%s".into(),
            ];
        })
        .then(|shell, state, now| {
            type_in(shell, state, "ti", now);
        }),
    Shot::new("launcher-light", 310.0, LAUNCHER)
        .with(light)
        .then(|shell, state, now| type_in(shell, state, "no", now)),
    Shot::new("launcher-narrow", 310.0, LAUNCHER).with(|state| {
        narrow(state);
        state.settings.launcher.names = false;
        state.settings.launcher.icons = 52.0;
    }),
    Shot::new("launcher-menu", 310.0, LAUNCHER).then(|shell, state, now| {
        click(shell, state, (200.0, 130.0), Button::Secondary, now);
    }),
    Shot::new("calendar-day", 280.0, CALENDAR).then(|shell, state, now| {
        click(shell, state, (155.0, 150.0), Button::Primary, now);
        move_to(shell, state, (400.0, 90.0), now);
    }),
    Shot::new("calendar-month", 280.0, CALENDAR).then(|shell, state, now| {
        for key in [Key::PageDown, Key::PageDown, Key::Left] {
            press(shell, state, key, now);
        }
    }),
    Shot::new("calendar-numbers", 280.0, CALENDAR).with(|state| {
        state.settings.calendar.week_numbers = true;
        state.first_day = jiff::civil::Weekday::Sunday;
        state.system_region.month_first = true;
        state.lost_calendars = vec![("https://example.org/a.ics".into(), "404".into())];
    }),
    Shot::new("calendar-new", 280.0, CALENDAR).with(|state| {
        state.agenda = Agenda::default();
    }),
    Shot::new("calendar-asked", 280.0, CALENDAR).with(|state| {
        state.agenda = Agenda::default();
        state.access = Access::Asked;
    }),
    Shot::new("calendar-denied", 280.0, CALENDAR).with(|state| {
        state.agenda = Agenda::default();
        state.access = Access::Denied;
    }),
    Shot::new("calendar-narrow", 280.0, CALENDAR).with(narrow),
    Shot::new("calendar-stacked", 370.0, CALENDAR).with(|state| {
        state.settings.panel.width = NARROWEST;
        light(state);
    }),
    Shot::new("calendar-stacked-new", 370.0, CALENDAR).with(|state| {
        state.settings.panel.width = NARROWEST;
        state.settings.panel.height = 80.0;
        state.agenda = Agenda::default();
    }),
    Shot::new("calendar-light", 280.0, CALENDAR).with(light),
    Shot::new("notes-empty", 310.0, NOTES).with(|state| state.notes = known_notes(&[])),
    Shot::new("notes-new", 310.0, NOTES).then(|shell, state, now| {
        click(shell, state, (173.0, 49.0), Button::Primary, now);
    }),
    Shot::new("notes-write", 310.0, NOTES).then(|shell, state, now| {
        shell.handle(state, Some(Event::Typed(" And a torch.".into())), now);
    }),
    Shot::new("notes-select", 310.0, NOTES).then(|shell, state, now| {
        move_to(shell, state, (300.0, 118.0), now);
        for clicks in [1, 2, 3] {
            let (button, held) = (Button::Primary, Modifiers::default());
            let press = Event::Pressed {
                button,
                clicks,
                held,
            };
            shell.handle(state, Some(press), now);
            shell.handle(state, Some(Event::Released(button)), now);
        }
    }),
    Shot::new("notes-other", 310.0, NOTES).then(|shell, state, now| {
        click(shell, state, (100.0, 140.0), Button::Primary, now);
        click(shell, state, (509.0, 261.0), Button::Primary, now);
    }),
    Shot::new("notes-long", 310.0, NOTES).with(|state| {
        let line = "A longer line that goes on and on until it does not fit any more. ";
        state.notes = known_notes(&[&line.repeat(20), "Short", &"One\n".repeat(30)]);
    }),
    Shot::new("notes-marks", 310.0, NOTES).with(marked),
    Shot::new("notes-marks-light", 310.0, NOTES).with(|state| {
        light(state);
        marked(state);
    }),
    Shot::new("notes-marks-code", 310.0, NOTES).with(|state| {
        state.notes = known_notes(&[FENCED]);
    }),
    // With the cursor in signs that something else is shown for.
    Shot::new("notes-marks-write", 310.0, NOTES)
        .with(marked)
        .then(|shell, state, now| {
            click(shell, state, (274.0, 176.0), Button::Primary, now);
        }),
    Shot::new("notes-link", 310.0, NOTES)
        .with(marked)
        .then(|shell, state, now| {
            move_to(shell, state, (330.0, 206.0), now);
            let held = Modifiers {
                control: true,
                command: true,
                ..Modifiers::default()
            };
            shell.handle(state, Some(Event::Held(held)), now);
        }),
    Shot::new("notes-link-menu", 310.0, NOTES)
        .with(marked)
        .then(|shell, state, now| {
            click(shell, state, (330.0, 206.0), Button::Secondary, now);
        }),
    Shot::new("notes-menu", 310.0, NOTES).then(|shell, state, now| {
        click(shell, state, (100.0, 140.0), Button::Secondary, now);
    }),
    Shot::new("notes-narrow", 310.0, NOTES).with(|state| {
        narrow(state);
        state.settings.notes.size = 18.0;
    }),
    Shot::new("notes-light", 310.0, NOTES).with(light),
    Shot::new("notes-sure", 310.0, NOTES)
        .with(|state| {
            theme(state, "Artwork");
            plain_cover(state, 0xFF20_FF40);
        })
        .then(|shell, state, now| {
            click(shell, state, (509.0, 261.0), Button::Primary, now);
        }),
    Shot::new("notes-list", 310.0, NOTES)
        .with(|state| state.settings.panel.width = NARROWEST)
        .then(|shell, state, now| {
            click(shell, state, (40.0, 49.0), Button::Primary, now);
        }),
    Shot::new("notes-delete", 310.0, NOTES)
        .with(|state| state.settings.panel.width = NARROWEST)
        .then(|shell, state, now| {
            let bin = 236.0 - state.settings.appearance.padding;
            click(shell, state, (bin, 49.0), Button::Primary, now);
        }),
    Shot::new("stats-bars", 280.0, STATS).with(|state| {
        state.settings.stats.graph = Graph::Bars;
        state.settings.stats.processes = false;
    }),
    Shot::new("stats-dots", 280.0, STATS).with(|state| {
        state.settings.stats.graph = Graph::Dots;
        state.settings.appearance.icons = Icons::Outlined;
    }),
    Shot::new("stats-bar", 280.0, STATS)
        .with(|state| state.settings.stats.processes = false)
        .then(|shell, state, now| move_to(shell, state, (522.0, 100.0), now)),
    Shot::new("stats-few", 280.0, STATS).with(|state| {
        state.settings.stats.page = vec![Metric::Cpu, Metric::Network, Metric::Memory];
    }),
    Shot::new("stats-more", 280.0, STATS).with(|state| {
        state.settings.general.numbers = Numbers::Comma;
        state.settings.stats.page = vec![
            Metric::Power,
            Metric::Health,
            Metric::Load,
            Metric::Swap,
            Metric::Traffic,
            Metric::Address,
            Metric::Uptime,
            Metric::DiskSpeed,
        ];
    }),
    Shot::new("stats-disks", 280.0, STATS).with(|state| {
        let disk = |name: &str, total: u64| DiskInfo {
            name: name.into(),
            total,
            available: total / 3,
            ..DiskInfo::default()
        };
        if let Some(stats) = &mut state.stats {
            stats
                .disks
                .push(disk("Backup of everything", 4_000_000_000_000));
            stats.disks.push(disk("Camera", 64_000_000_000));
        }
    }),
    Shot::new("stats-light", 280.0, STATS).with(light),
    Shot::new("timers-quick", 240.0, TIMERS),
    Shot::new("timers-typed", 240.0, TIMERS).then(|shell, state, now| {
        click_the_field(shell, state, now);
        shell.handle(state, Some(Event::Typed("Pasta 9 min".into())), now);
    }),
    Shot::new("timers-unclear", 240.0, TIMERS).then(|shell, state, now| {
        click_the_field(shell, state, now);
        shell.handle(state, Some(Event::Typed("Lunch at 25:00".into())), now);
    }),
    Shot::new("timers-one", 240.0, TIMERS).with(|state| {
        count(state, &[("Tea", 240, 61)]);
    }),
    Shot::new("timers-two", 240.0, TIMERS).with(|state| {
        count(state, &[("", 300, 300), ("Laundry", 5400, 1200)]);
    }),
    Shot::new("timers-many", 240.0, TIMERS)
        .with(|state| {
            let countdowns = [
                ("Bread in the oven", 2700, 400),
                ("Nap", 1200, 700),
                ("", 60, 13),
                ("Call back", 7200, 60),
            ];
            count(state, &countdowns);
            order(state, Command::Toggle(2));
        })
        .then(|shell, state, now| move_to(shell, state, (170.0, 130.0), now)),
    Shot::new("timers-stopwatch", 240.0, TIMERS)
        .with(laps)
        .then(show_stopwatch),
    Shot::new("timers-stopwatch-light", 240.0, TIMERS)
        .with(|state| {
            light(state);
            laps(state);
        })
        .then(show_stopwatch),
    Shot::new("timers-stopwatch-green", 240.0, TIMERS)
        .with(|state| {
            theme(state, "Artwork");
            plain_cover(state, 0xFF20_FF40);
            laps(state);
        })
        .then(show_stopwatch),
    Shot::new("timers-stopwatch-new", 240.0, TIMERS).then(show_stopwatch),
    Shot::new("timers-rounds", 240.0, TIMERS)
        .with(|state| {
            order(state, Command::Skip);
            order(state, Command::Skip);
            before(state, 560_000, Command::ToggleRounds);
        })
        .then(|shell, state, now| show_mode(shell, state, 2, now)),
    Shot::new("timers-break", 240.0, TIMERS)
        .with(|state| {
            order(state, Command::Skip);
            before(state, 60_000, Command::ToggleRounds);
        })
        .then(|shell, state, now| show_mode(shell, state, 2, now)),
    Shot::new("timers-light", 240.0, TIMERS).with(|state| {
        light(state);
        count(state, &[("Tea", 240, 61), ("", 600, 100)]);
    }),
    Shot::new("timers-narrow", 240.0, TIMERS).with(|state| {
        narrow(state);
        count(state, &[("Tea", 240, 61), ("", 600, 100)]);
    }),
    Shot::new("counters-none", 240.0, COUNTERS).with(|state| {
        state.counters = Counters::default();
    }),
    Shot::new("counters-one", 240.0, COUNTERS).with(|state| {
        counters(state, &[("Water 2000 ml", 5)]);
    }),
    Shot::new("counters-two", 240.0, COUNTERS).with(|state| {
        counters(state, &[("Push-ups 50 by 10", 5), ("Pages", 214)]);
    }),
    Shot::new("counters-done", 240.0, COUNTERS).with(|state| {
        counters(
            state,
            &[
                ("Water 8 glasses", 8),
                ("Steps 10000", 12),
                ("Tea 3 cups", 1),
            ],
        );
    }),
    Shot::new("counters-days", 240.0, COUNTERS).with(|state| {
        let days = [
            ("Marathon 25 Dec", 0),
            ("Exam in 1 day", 0),
            ("Moved in 2 Sep 2019", 0),
            ("Grandma's birthday 3 May", 0),
        ];
        counters(state, &days);
    }),
    Shot::new("counters-many", 240.0, COUNTERS)
        .with(|state| {
            let many = [
                ("Glasses of water at my desk 8", 3),
                ("Run 5 km", 2),
                ("Fruit 5", 4),
                ("Read 30 pages", 0),
            ];
            counters(state, &many);
        })
        .then(|shell, state, now| move_to(shell, state, (90.0, 120.0), now)),
    Shot::new("counters-menu", 240.0, COUNTERS).then(|shell, state, now| {
        click(shell, state, (240.0, 100.0), Button::Secondary, now);
    }),
    Shot::new("counters-typed", 240.0, COUNTERS).then(|shell, state, now| {
        click_the_field(shell, state, now);
        shell.handle(state, Some(Event::Typed("Exam 14 Feb".into())), now);
    }),
    Shot::new("counters-wrong", 240.0, COUNTERS).then(|shell, state, now| {
        click_the_field(shell, state, now);
        shell.handle(state, Some(Event::Typed("Trip 31 Feb".into())), now);
    }),
    Shot::new("counters-parts", 240.0, COUNTERS).with(|state| {
        counters(state, &[("Water 1.5 l", 3), ("Steps 12 500", 4)]);
    }),
    Shot::new("counters-light", 240.0, COUNTERS).with(light),
    Shot::new("counters-contrast", 240.0, COUNTERS).with(contrast),
    Shot::new("counters-narrow", 240.0, COUNTERS).with(narrow),
    Shot::new("translate-empty", 280.0, TRANSLATE),
    Shot::new("translate-short", 280.0, TRANSLATE)
        .with(|state| translated(state, "de", "en", "Good morning"))
        .then(|shell, state, now| write(shell, state, "Guten Morgen", now)),
    Shot::new("translate-long", 280.0, TRANSLATE)
        .with(|state| translated(state, "de", "en", &[ENGLISH; 6].join("\n\n")))
        .then(|shell, state, now| write(shell, state, &[GERMAN; 6].join("\n\n"), now)),
    Shot::new("translate-waits", 280.0, TRANSLATE)
        .with(|state| state.translation.asked = Some(question(GERMAN)))
        .then(|shell, state, now| write(shell, state, GERMAN, now)),
    Shot::new("translate-again", 280.0, TRANSLATE)
        .with(|state| {
            translated(state, "de", "en", "Good morning");
            state.translation.asked = Some(question(GERMAN));
        })
        .then(|shell, state, now| write(shell, state, GERMAN, now)),
    Shot::new("translate-missing", 280.0, TRANSLATE)
        .with(|state| {
            let (from, to) = ("uk".into(), "en".into());
            answer(state, Err(Problem::Missing { from, to }));
        })
        .then(|shell, state, now| write(shell, state, "Доброго ранку", now)),
    Shot::new("translate-old", 280.0, TRANSLATE)
        .with(|state| answer(state, Err(Problem::TooOld)))
        .then(|shell, state, now| write(shell, state, "Guten Morgen", now)),
    Shot::new("translate-unknown", 280.0, TRANSLATE)
        .with(|state| answer(state, Err(Problem::Unknown)))
        .then(|shell, state, now| write(shell, state, "xq", now)),
    Shot::new("translate-nobody", 280.0, TRANSLATE).with(|state| {
        state.translation.nobody = true;
    }),
    Shot::new("translate-server", 280.0, TRANSLATE)
        .with(|state| {
            state.settings.translate.server = "https://translate.example.org".into();
            translated(state, "ja", "en", "The lanterns are already lit.");
        })
        .then(|shell, state, now| write(shell, state, "提灯はもう灯っています。", now)),
    Shot::new("welcome", 360.0, WELCOME).with(nothing_plays),
    Shot::new("welcome-light", 360.0, WELCOME).with(|state| {
        light(state);
        nothing_plays(state);
        state.settings.panel.open_on = OpenOn::Click;
        state.settings.shortcuts.toggle.clear();
    }),
    Shot::new("welcome-notch", 360.0, WELCOME).with(|state| {
        nothing_plays(state);
        notch(state);
    }),
    Shot::new("welcome-narrow", 360.0, WELCOME).with(|state| {
        nothing_plays(state);
        state.settings.panel.width = 400.0;
    }),
    Shot::new("translate-menu", 280.0, TRANSLATE)
        .with(|state| {
            state.languages = vec!["en", "fr"];
            translated(state, "de", "en", ENGLISH);
        })
        .then(|shell, state, now| {
            write(shell, state, GERMAN, now);
            click(shell, state, (300.0, 58.0), Button::Primary, now);
        }),
    Shot::new("translate-light", 280.0, TRANSLATE)
        .with(|state| {
            light(state);
            translated(state, "de", "en", ENGLISH);
        })
        .then(|shell, state, now| write(shell, state, GERMAN, now)),
    Shot::new("translate-narrow", 280.0, TRANSLATE)
        .with(|state| {
            narrow(state);
            translated(state, "de", "en", ENGLISH);
        })
        .then(|shell, state, now| write(shell, state, GERMAN, now)),
    Shot::new("settings-appearance", 360.0, SETTINGS)
        .then(|shell, state, now| section(shell, state, "appearance", now)),
    Shot::new("settings-typefaces", 420.0, SETTINGS)
        .with(|state| state.settings.appearance.font = "Avenir Next".into())
        .then(|shell, state, now| {
            click(shell, state, (80.0, 52.0), Button::Primary, now);
            shell.handle(state, Some(Event::Typed("typeface".into())), now);
            click(shell, state, (450.0, 84.0), Button::Primary, now);
        }),
    Shot::new("settings-panel", 360.0, SETTINGS)
        .then(|shell, state, now| section(shell, state, "panel", now)),
    Shot::new("settings-panel-notch", 360.0, SETTINGS)
        .with(notch)
        .then(|shell, state, now| {
            section(shell, state, "panel", now);
            move_to(shell, state, (300.0, 230.0), now);
        }),
    Shot::new("settings-width", 360.0, SETTINGS)
        .then(|shell, state, now| hold(shell, state, (390.0, 123.0), now)),
    Shot::new("settings-width-notch", 360.0, SETTINGS)
        .with(notch)
        .then(|shell, state, now| hold(shell, state, (390.0, 124.0), now)),
    Shot::new("settings-closed-width", 360.0, SETTINGS)
        .then(|shell, state, now| hold(shell, state, (396.0, 264.0), now)),
    Shot::new("settings-closed-light", 360.0, SETTINGS)
        .with(light)
        .then(|shell, state, now| hold(shell, state, (396.0, 264.0), now)),
    Shot::new("settings-player", 360.0, SETTINGS)
        .then(|shell, state, now| section(shell, state, "player", now)),
    Shot::new("settings-clipboard", 360.0, SETTINGS)
        .then(|shell, state, now| section(shell, state, "clipboard", now)),
    Shot::new("settings-stats", 360.0, SETTINGS)
        .then(|shell, state, now| section(shell, state, "stats", now)),
    Shot::new("settings-shelf", 360.0, SETTINGS)
        .then(|shell, state, now| section(shell, state, "shelf", now)),
    Shot::new("settings-launcher", 360.0, SETTINGS)
        .then(|shell, state, now| section(shell, state, "launcher", now)),
    Shot::new("settings-calendar", 360.0, SETTINGS)
        .then(|shell, state, now| section(shell, state, "calendar", now)),
    Shot::new("settings-notes", 360.0, SETTINGS)
        .then(|shell, state, now| section(shell, state, "notes", now)),
    Shot::new("settings-timers", 360.0, SETTINGS)
        .then(|shell, state, now| section(shell, state, "timers", now)),
    Shot::new("settings-counters", 360.0, SETTINGS)
        .then(|shell, state, now| section(shell, state, "counters", now)),
    Shot::new("settings-found", 360.0, SETTINGS)
        .with(|state| state.settings.stats.interval = 5.0)
        .then(|shell, state, now| {
            click(shell, state, (90.0, 49.0), Button::Primary, now);
            shell.handle(state, Some(Event::Typed("meas".into())), now);
            move_to(shell, state, (300.0, 140.0), now);
        }),
    Shot::new("settings-newer", 360.0, SETTINGS).with(|state| newer(state, Some(INSTALLER))),
    Shot::new("settings-newer-light", 360.0, SETTINGS).with(|state| {
        light(state);
        notch(state);
        newer(state, Some(INSTALLER));
    }),
    Shot::new("settings-newer-package", 360.0, SETTINGS).with(|state| newer(state, None)),
    Shot::new("settings-no-answer", 360.0, SETTINGS).with(|state| {
        let reason = "Could not resolve host: github.com";
        state.versions.search = Search::Failed(reason.into());
    }),
    Shot::new("settings-nothing", 360.0, SETTINGS).then(|shell, state, now| {
        click(shell, state, (90.0, 49.0), Button::Primary, now);
        shell.handle(state, Some(Event::Typed("zebra".into())), now);
    }),
    Shot::new("settings-colour-typed", 360.0, SETTINGS).then(|shell, state, now| {
        type_in(shell, state, "accent colour", now);
        click(shell, state, (470.0, 119.0), Button::Primary, now);
        for _ in 0..2 {
            press(shell, state, Key::Backspace, now);
        }
    }),
    Shot::new("settings-colour", 360.0, SETTINGS).then(pick_color),
    Shot::new("settings-colour-light", 360.0, SETTINGS)
        .with(light)
        .then(pick_color),
    Shot::new("settings-colour-low", 300.0, SETTINGS)
        .with(|state| {
            narrow(state);
            notch(state);
            state.settings.panel.height = 80.0;
            state.settings.appearance.motion = Motion::Off;
        })
        .then(pick_color),
    Shot::new("settings-keys", 360.0, SETTINGS)
        .with(|state| {
            state.settings.shortcuts.hide = "Ctrl+Alt+Up".into();
            state.settings.shortcuts.launcher = "F9".into();
            state.taken_keys = vec!["F9".into()];
        })
        .then(|shell, state, now| {
            section(shell, state, "shortcuts", now);
            click(shell, state, (430.0, 193.0), Button::Primary, now);
        }),
    Shot::new("settings-narrow", 360.0, SETTINGS)
        .with(narrow)
        .then(|shell, state, now| section(shell, state, "stats", now)),
    Shot::new("settings-light", 360.0, SETTINGS).with(light),
    Shot::new("settings-contrast", 360.0, SETTINGS).with(contrast),
    Shot::new("keys-header", 200.0, HOME).then(|shell, state, now| tab(shell, state, 3, now)),
    Shot::new("keys-home", 200.0, HOME).then(|shell, state, now| tab(shell, state, 14, now)),
    Shot::new("keys-shelf", 200.0, SHELF).then(|shell, state, now| tab(shell, state, 15, now)),
    Shot::new("keys-shelf-end", 200.0, SHELF)
        .with(long_names)
        .then(|shell, state, now| {
            press(shell, state, Key::Right, now);
            press(shell, state, Key::End, now);
        }),
    Shot::new("keys-stats", 280.0, STATS).then(|shell, state, now| {
        press(shell, state, Key::End, now);
    }),
    Shot::new("keys-timers", 240.0, TIMERS).then(|shell, state, now| tab(shell, state, 15, now)),
    Shot::new("keys-calendar", 290.0, CALENDAR)
        .then(|shell, state, now| tab(shell, state, 14, now)),
    Shot::new("keys-counters", 240.0, COUNTERS)
        .then(|shell, state, now| tab(shell, state, 14, now)),
    Shot::new("keys-settings", 360.0, SETTINGS)
        .then(|shell, state, now| tab(shell, state, 28, now)),
    Shot::new("mirror-off", 330.0, MIRROR),
    Shot::new("mirror-starting", 330.0, MIRROR).with(|state| state.camera = Camera::Starting),
    Shot::new("mirror-asking", 330.0, MIRROR).with(|state| state.camera = Camera::Asking),
    Shot::new("mirror-denied", 330.0, MIRROR).with(|state| state.camera = Camera::Denied),
    Shot::new("mirror-missing", 330.0, MIRROR).with(|state| state.camera = Camera::Missing),
    Shot::new("mirror-broken", 330.0, MIRROR).with(|state| state.camera = Camera::Broken),
    Shot::new("mirror-photo", 330.0, MIRROR).with(|state| {
        state.settings.mirror.shape = MirrorShape::Photo;
        smile(state);
    }),
    Shot::new("mirror-round", 330.0, MIRROR).with(|state| {
        state.settings.mirror.shape = MirrorShape::Round;
        smile(state);
    }),
    Shot::new("mirror-buttons", 330.0, MIRROR)
        .with(smile)
        .then(|shell, state, now| move_to(shell, state, (270.0, 250.0), now)),
    Shot::new("mirror-focus", 330.0, MIRROR)
        .with(smile)
        .then(|shell, state, now| tab(shell, state, 13, now)),
    Shot::new("mirror-light", 330.0, MIRROR).with(|state| {
        light(state);
        smile(state);
    }),
    Shot::new("mirror-off-light", 330.0, MIRROR).with(light),
    Shot::new("mirror-1x", 330.0, MIRROR)
        .with(smile)
        .scaled(1.0),
];

pub(super) const GERMAN: &str = "Guten Morgen! Wie war die Überfahrt? Die Laternen \
                                 brennen schon.";
pub(super) const ENGLISH: &str = "Good morning! How was the crossing? The lanterns \
                                  are already lit.";

/// Somebody looks into the mirror, with one of two cameras.
pub(super) fn smile(state: &mut State) {
    state.camera = Camera::On(sample::portrait(1200, 520));
    state.cameras = vec!["Built-in Camera".into(), "Studio Display Camera".into()];
    state.used = "Built-in Camera".into();
}

fn question(text: &str) -> Question {
    Question {
        text: text.into(),
        ..Question::default()
    }
}

/// Answers whatever was asked.
fn answer(state: &mut State, answer: Answer) {
    let asked = question("");
    state.translation.asked = Some(asked.clone());
    state.translation.answered = Some((asked, answer));
}

pub(super) fn translated(state: &mut State, from: &str, to: &str, text: &str) {
    let (text, from, to) = (text.into(), from.into(), to.into());
    answer(state, Ok(Translated { text, from, to }));
}

/// Types into the field for the text to translate.
pub(super) fn write(shell: &mut Shell, state: &State, text: &str, now: f64) {
    click(shell, state, (100.0, 120.0), Button::Primary, now);
    shell.handle(state, Some(Event::Pasted(text.into())), now);
}

/// Notes that were read a moment ago.
fn known_notes(texts: &[&str]) -> Notes {
    let mut notes = Notes::default();
    let read = texts.iter().enumerate().map(|(index, text)| Note {
        file: format!("{index}.md"),
        text: (*text).into(),
        changed: 0,
    });
    notes.take_in(read.collect());
    notes
}

fn nothing_plays(state: &mut State) {
    state.media = MediaState::default();
    state.cover = None;
}

/// Uses the battery up to a percentage. If they are known, some seconds are left.
fn drain(state: &mut State, percent: f32, seconds: u64) {
    if let Some(battery) = &mut state.battery {
        battery.percent = percent;
        battery.time_to_empty = Some(seconds).filter(|seconds| *seconds > 0);
    }
}

/// Has the sound come out of a device.
fn play_through(state: &mut State, device: &str, volume: f32, muted: bool) {
    state.sound = Sound {
        device: device.into(),
        volume: Some(volume),
        muted,
    };
}

fn light(state: &mut State) {
    theme(state, "Snow");
}

/// Asks for what the system does when more contrast is chosen there.
fn contrast(state: &mut State) {
    state.wishes = Wishes {
        contrast: true,
        ..Wishes::default()
    };
}

/// Plays something with a cover in one colour, which is hard to do anything with.
fn plain_cover(state: &mut State, color: u32) {
    let picture = Picture::new(Pixmap::from_pixels(8, 8, vec![color; 64]));
    state.cover = Some(Arc::new(Cover {
        ambient: picture.ambient(),
        accents: picture.accents(2),
        picture,
    }));
}

/// Has everything look like one of the themes.
fn theme(state: &mut State, name: &str) {
    let theme = THEMES.iter().find(|theme| theme.name == name);
    let theme = theme.expect("the theme exists");
    theme.apply(&mut state.settings.appearance);
}

/// Puts it on the screen of a laptop, which has a notch.
pub(crate) fn notch(state: &mut State) {
    let width = state.screen.size.w;
    state.screen.notch = Some(Rect::new((width - 186.0) / 2.0, 0.0, 186.0, 32.0));
}

/// What brings Oriel up to date on a Mac.
const INSTALLER: &str =
    "curl -fsSL https://raw.githubusercontent.com/Leeevai/oriel/main/packaging/install.sh | sh";

/// There is a newer version, and perhaps a command to get it.
fn newer(state: &mut State, command: Option<&'static str>) {
    state.versions.newer = Some("1.10.0".into());
    state.versions.command = command;
}

fn narrow(state: &mut State) {
    state.settings.panel.width = 400.0;
}

/// Opens the picker of the accent colour.
fn pick_color(shell: &mut Shell, state: &State, now: f64) {
    type_in(shell, state, "accent colour", now);
    let spoken = shell.spoken(state, now).unwrap_or_default();
    let mut parts = spoken.parts.iter();
    let swatch = parts.find(|part| part.name == "Pick a colour");
    let swatch = swatch.expect("there is a colour").area.center();
    let body = shell.body(now);
    let at = (swatch.x - body.x, swatch.y - body.y - lower(shell, state));
    click(shell, state, at, Button::Primary, now);
}

/// Does something with the timers as if it was `ago` milliseconds earlier.
fn before(state: &mut State, ago: u64, command: Command) {
    let plan = Plan::new(&state.settings.timers);
    state.timers.obey(command, state.unix - ago, &plan);
}

fn order(state: &mut State, command: Command) {
    before(state, 0, command);
}

/// Starts countdowns: a name, a length, and what has passed, in seconds.
fn count(state: &mut State, countdowns: &[(&str, u64, u64)]) {
    for (name, length, passed) in countdowns {
        let (name, length) = ((*name).to_string(), length * 1000);
        before(state, passed * 1000, Command::Add { name, length });
    }
    let plan = Plan::new(&state.settings.timers);
    state.timers.tick(state.unix, &plan);
}

/// Files with longer names than there is room for.
fn long_names(state: &mut State) {
    state.shelf.clear();
    for name in [
        "Screenshot 2026-09-04 at 21.14.08.png",
        "how-lanterns-are-made-from-paper-and-wire.pdf",
        "IMG_4711.heic",
        "Einverständniserklärung.docx",
        "a.txt",
        "Everything we packed for the lake.zip",
    ] {
        state.shelf.add(&format!("/tmp/{name}"), 48_210, false, 0);
    }
}

/// Runs the stopwatch for a while, with a few laps.
fn laps(state: &mut State) {
    for (ago, command) in [
        (754_300, Command::ToggleStopwatch),
        (690_100, Command::Lap),
        (611_900, Command::Lap),
        (560_000, Command::Lap),
    ] {
        before(state, ago, command);
    }
}

fn show_stopwatch(shell: &mut Shell, state: &State, now: f64) {
    show_mode(shell, state, 1, now);
}

/// Clicks on one of the three things that the page of the timers can show.
fn show_mode(shell: &mut Shell, state: &State, number: u8, now: f64) {
    let padding = state.settings.appearance.padding;
    let width = shell.body(now).w - 2.0 * padding;
    // Where there is little room, the field beside them has one word, or is only a button.
    let width = (width - 60.0).min(280.0);
    let x = padding + width * (f32::from(number) + 0.5) / 3.0;
    click(shell, state, (x, 49.0), Button::Primary, now);
}

/// Clicks on the right end of the field at the top of a page.
fn click_the_field(shell: &mut Shell, state: &State, now: f64) {
    let x = shell.body(now).w - state.settings.appearance.padding - 13.0;
    click(shell, state, (x, 49.0), Button::Primary, now);
}

/// Clicks on the broom of the clipboard once.
fn ask_to_clear(shell: &mut Shell, state: &State, now: f64) {
    click(shell, state, (508.0, 49.0), Button::Primary, now);
}

/// Replaces the counters. What is counted is at some number of steps.
fn counters(state: &mut State, texts: &[(&str, usize)]) {
    state.counters = Counters::default();
    let today = state.time.date();
    for (text, steps) in texts {
        let (name, what) = counters::read(text, state.here()).expect("it can be read");
        let mut obey = |command| state.counters.obey(command, today);
        obey(counters::Command::Add { name, what });
        let id = state.counters.list.last().map_or(0, |counter| counter.id);
        for _ in 0..*steps {
            let step = counters::Command::Step { id, back: false };
            state.counters.obey(step, today);
        }
    }
}

/// Puts something on the clipboard, and nothing before it.
fn copied(state: &mut State, content: ClipContent) {
    for id in state
        .clips
        .entries(false)
        .iter()
        .map(|e| e.id)
        .collect::<Vec<_>>()
    {
        state.clips.set_pinned(id, false);
    }
    let then = state.unix - 4 * 60_000;
    state.clips.push(content, Some("Preview".into()), then);
}

/// Shows all of the first entry.
fn preview(shell: &mut Shell, state: &State, now: f64) {
    shell.handle(state, Some(Event::Typed(" ".into())), now);
}

const LETTER: &str = "Dear Ines,

the boats are out of the water, and the pier is ours until spring. Come on Saturday if the wind lets you:

  - bring the lanterns, the paper ones
  - and a second thermos, the first one leaks

We walk to the lighthouse when it gets dark. Last year it took us two hours, since somebody had to look at every single stone, and nobody minded. There is soup afterwards.

If the ferry does not run, call the harbour. They know where the key is.

Yours,
Mattis";

const CODE: &str = "/// The curve beside the notch.
fn flare(radius: f32) -> Path {
    let mut path = Path::new();
    if radius <= 0.0 {
        return path;
    }
    for step in 0..=STEPS {
        let share = step as f32 / STEPS as f32;
        path.line_to(corner(radius, share));
    }
    path.close();
    path
}
";

fn copied_picture(state: &mut State) {
    let picture = ClipContent::Image {
        width: 2048,
        height: 1280,
        size: 3_841_000,
        path: "/tmp/picture.png".into(),
        thumbnail: "/tmp/picture.thumb.png".into(),
        digest: 1,
    };
    copied(state, picture);
}

/// Has the small copy of that picture read.
fn small_picture(shell: &mut Shell, state: &State, now: f64) {
    let small = Some(lamps(96, 60));
    shell.take_thumbs(vec![("/tmp/picture.thumb.png".into(), small)]);
    shell.handle(state, None, now);
}

/// A picture of some size with a few lights in it.
fn lamps(width: usize, height: usize) -> Picture {
    Picture::from_fn(width, height, |x, y| {
        let glow = |at: (f32, f32), color: &str| {
            let far = ((x - at.0) * 1.6).hypot(y - at.1);
            Color::from_hex(color)
                .unwrap()
                .faded((1.0 - far * 3.0).max(0.0))
        };
        let night = Color::from_hex("#141a3a").unwrap();
        let lights = [
            glow((0.25, 0.4), "#ffb45c"),
            glow((0.55, 0.62), "#ff7a6b"),
            glow((0.8, 0.35), "#ffd98a"),
        ];
        lights.into_iter().fold(night, |under, light| {
            under.mix(Color { a: 255, ..light }, f32::from(light.a) / 255.0)
        })
    })
}

/// How much lower everything is than usual, because the icons have no room beside the notch.
fn lower(shell: &Shell, state: &State) -> f32 {
    let usual = 37.0;
    let height = shell.is_open().then(|| shell.header_height(state));
    height.map_or(0.0, |height| (height - usual).max(0.0))
}

/// Moves the pointer to a place in the panel.
fn move_to(shell: &mut Shell, state: &State, (x, y): (f32, f32), now: f64) {
    let body = shell.body(now);
    let at = Point::new(body.x + x, body.y + y + lower(shell, state));
    shell.handle(state, Some(Event::Moved(at)), now);
}

/// Keeps the button down on a slider in the settings of the panel.
fn hold(shell: &mut Shell, state: &State, at: (f32, f32), now: f64) {
    section(shell, state, "panel", now);
    move_to(shell, state, at, now);
    let press = Event::Pressed {
        button: Button::Primary,
        clicks: 1,
        held: Modifiers::default(),
    };
    shell.handle(state, Some(press), now);
}

fn click(shell: &mut Shell, state: &State, at: (f32, f32), button: Button, now: f64) {
    move_to(shell, state, at, now);
    let press = Event::Pressed {
        button,
        clicks: 1,
        held: Modifiers::default(),
    };
    shell.handle(state, Some(press), now);
    shell.handle(state, Some(Event::Released(button)), now);
}

/// Goes from one thing to the next with the keyboard.
fn tab(shell: &mut Shell, state: &State, times: usize, now: f64) {
    for _ in 0..times {
        press(shell, state, Key::Tab, now);
    }
}

fn press(shell: &mut Shell, state: &State, key: Key, now: f64) {
    let held = Modifiers::default();
    shell.handle(state, Some(Event::Key { key, held }), now);
}

/// Types into the search field at the top of the page.
fn type_in(shell: &mut Shell, state: &State, text: &str, now: f64) {
    click(shell, state, (90.0, 52.0), Button::Primary, now);
    shell.handle(state, Some(Event::Typed(text.into())), now);
}

/// Shows one section of the settings.
pub(super) fn section(shell: &mut Shell, state: &State, id: &str, now: f64) {
    let index = SECTIONS.iter().position(|section| section.id == id);
    let index = index.expect("the section exists") as f32;
    let (panel, looks) = (&state.settings.panel, &state.settings.appearance);
    let room = 1.0 + 0.6 * (looks.font_size / 100.0 - 1.0).max(0.0);
    let mut seen = (290.0 * room * panel.height / 100.0).round();
    let mut first = 50.0;
    if panel.width - 2.0 * looks.padding >= 420.0 {
        // The search is above them, where there is room for their names.
        (first, seen) = (first + 34.0, seen - 34.0);
    }
    let x = looks.padding + 16.0;
    let mut y = first + 28.0 * index;
    let hidden = 28.0 * SECTIONS.len() as f32 - seen;
    if 28.0 * (index + 1.0) > seen {
        // The last ones only come into sight at the end of the list.
        move_to(shell, state, (x, 100.0), now);
        let down = Event::Scrolled {
            dx: 0.0,
            dy: -1000.0,
            exact: true,
        };
        shell.handle(state, Some(down), now);
        y -= hidden;
    }
    click(shell, state, (x, y), Button::Primary, now);
}
