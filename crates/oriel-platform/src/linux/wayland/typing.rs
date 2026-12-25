//! The keyboard, which the panel takes only while something is typed.

use super::State;
use crate::linux::{
    desktop::{News, tell},
    keyboard::Keys,
};
use oriel_ui::{Event, Keyboard, Modifiers};
use rustix::mm::{MapFlags, ProtFlags, mmap, munmap};
use std::{
    os::fd::OwnedFd,
    ptr, slice,
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum,
    protocol::{
        wl_keyboard::{self, KeyState, KeymapFormat, WlKeyboard},
        wl_seat::WlSeat,
    },
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::Layer, zwlr_layer_surface_v1::KeyboardInteractivity,
};

/// Some compositors take the keyboard away within this time after they were told
/// that the panel does not insist on it.
const REGRET: Duration = Duration::from_millis(150);

pub(super) struct Typing {
    /// What has the keyboard, if there is one now.
    seat: Option<WlSeat>,
    keyboard: Option<WlKeyboard>,
    keys: Option<Keys>,
    wanted: Keyboard,
    mode: KeyboardInteractivity,
    focused: bool,
    /// Whether the keyboard was taken away, and not given back yet.
    lost: bool,
    /// When others were allowed to have the keyboard.
    allowed: Option<Instant>,
    /// Whether the panel only has the keyboard as long as nobody else can.
    insists: bool,
    /// The key that is held, and when it is pressed again.
    held: Option<(u32, Instant)>,
    /// How long that takes at first, and then each time.
    pauses: (Duration, Duration),
}

impl Typing {
    /// `insists` if the panel can only have the keyboard for itself.
    pub fn new(insists: bool) -> Self {
        Self {
            seat: None,
            keyboard: None,
            keys: None,
            wanted: Keyboard::Nothing,
            mode: KeyboardInteractivity::None,
            focused: false,
            lost: false,
            allowed: None,
            insists,
            held: None,
            pauses: (Duration::from_millis(500), Duration::from_millis(33)),
        }
    }

    pub fn mode(&self) -> KeyboardInteractivity {
        self.mode
    }

    /// Where clicks elsewhere have to be watched for, if they have to: behind all
    /// windows, since a click there gives the keyboard to nobody else. Or in front
    /// of them, where the keyboard stays here whatever happens.
    pub fn watches(&self) -> Option<Layer> {
        let place = if self.insists {
            Layer::Top
        } else {
            Layer::Bottom
        };
        (self.wanted != Keyboard::Nothing).then_some(place)
    }

    /// What is held, as far as the compositor tells.
    pub fn held(&self) -> Modifiers {
        self.keys
            .as_ref()
            .map_or_else(Modifiers::default, Keys::held)
    }

    /// There is a keyboard now, or none any more.
    pub fn meet(&mut self, queue: &QueueHandle<State>, seat: &WlSeat, there: bool) {
        if there == self.seat.is_some() {
            return;
        }
        self.seat = there.then(|| seat.clone());
        if let Some(keyboard) = self.keyboard.take() {
            keyboard.release();
            (self.held, self.focused, self.lost) = (None, false, false);
        }
        if self.wanted != Keyboard::Nothing {
            self.listen(queue);
        }
    }

    /// Hears about keys from now on. Without this, no program would tell what is
    /// typed anywhere, and this one never wakes up for it.
    fn listen(&mut self, queue: &QueueHandle<State>) {
        if let (Some(seat), None) = (&self.seat, &self.keyboard) {
            self.keys = Keys::new();
            self.keyboard = Some(seat.get_keyboard(queue, ()));
        }
    }

    pub fn take(&mut self, queue: &QueueHandle<State>, needed: Keyboard) {
        let had = self.wanted != Keyboard::Nothing;
        self.wanted = needed;
        if needed == Keyboard::Nothing {
            self.mode = KeyboardInteractivity::None;
            (self.held, self.allowed) = (None, None);
        } else if !had {
            // The panel gets the keyboard even if nobody clicked on it.
            self.mode = KeyboardInteractivity::Exclusive;
            self.listen(queue);
        }
    }

    pub fn due(&self) -> Option<Instant> {
        self.held.map(|(_, due)| due)
    }

    /// Presses a key again that is held long enough.
    pub fn repeat(&mut self, news: &mut Vec<News>) {
        let now = Instant::now();
        if let Some((code, due)) = self.held.filter(|(_, due)| *due <= now) {
            // After a long pause, it goes on from now.
            let next = (due + self.pauses.1).max(now + self.pauses.1 / 2);
            self.held = Some((code, next));
            self.press(code, news);
        }
    }

    fn press(&mut self, code: u32, news: &mut Vec<News>) {
        let recording = self.wanted == Keyboard::Recording;
        if let Some(keys) = &mut self.keys
            && let Some(event) = keys.press(code, recording)
        {
            tell(news, event);
        }
    }
}

impl State {
    /// Does something about it if the keyboard went elsewhere. This is only certain
    /// once everything was heard: Sway takes it away and gives it back at once when
    /// the panel asks for it again.
    pub(super) fn settle_keys(&mut self, queue: &QueueHandle<Self>) {
        let typing = &mut self.typing;
        if !std::mem::take(&mut typing.lost) || typing.wanted == Keyboard::Nothing {
            return;
        }
        if typing.allowed.is_some_and(|then| then.elapsed() < REGRET) {
            typing.insists = true;
            typing.mode = KeyboardInteractivity::Exclusive;
            self.sync_keys(queue);
        } else {
            tell(&mut self.news, Event::PressedOutside);
        }
    }
}

/// Reads the description of the keyboard out of a file.
fn read(file: &OwnedFd, size: usize) -> Option<Vec<u8>> {
    let start = unsafe {
        mmap(
            ptr::null_mut(),
            size,
            ProtFlags::READ,
            MapFlags::PRIVATE,
            file,
            0,
        )
    };
    let start = start.ok()?;
    let text = unsafe { slice::from_raw_parts(start.cast::<u8>(), size) }.to_vec();
    unsafe { munmap(start, size).ok() };
    Some(text)
}

impl Dispatch<WlKeyboard, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        let on_panel = matches!(
            &event,
            wl_keyboard::Event::Enter { surface, .. } if state.is_panel(surface)
        );
        let typing = &mut state.typing;
        match event {
            wl_keyboard::Event::Keymap {
                format: WEnum::Value(KeymapFormat::XkbV1),
                fd,
                size,
            } => {
                if let (Some(keys), Some(text)) = (&mut typing.keys, read(&fd, size as usize)) {
                    keys.read(&text);
                }
            }
            wl_keyboard::Event::Enter { .. } if on_panel => {
                (typing.focused, typing.lost) = (true, false);
                if typing.wanted != Keyboard::Nothing && !typing.insists {
                    // Whoever clicks on something else gets on with that.
                    typing.mode = KeyboardInteractivity::OnDemand;
                    typing.allowed = Some(Instant::now());
                    state.sync_keys(queue);
                }
            }
            wl_keyboard::Event::Leave { .. } => {
                typing.held = None;
                typing.lost |= std::mem::take(&mut typing.focused);
                // Nobody tells when they are let go from now on.
                if let Some(keys) = &mut typing.keys {
                    keys.hold([0; 3], [0; 3]);
                    tell(&mut state.news, Event::Held(keys.held()));
                }
            }
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(pressed),
                ..
            } => {
                // Files that describe keyboards count from 8.
                let code = key + 8;
                if pressed == KeyState::Pressed {
                    typing.press(code, &mut state.news);
                    let repeats = typing.keys.as_ref().is_some_and(|keys| keys.repeats(code));
                    if repeats && typing.pauses.1 > Duration::ZERO {
                        typing.held = Some((code, Instant::now() + typing.pauses.0));
                    }
                } else if typing.held.is_some_and(|(other, _)| other == code) {
                    typing.held = None;
                }
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                if let Some(keys) = &mut typing.keys {
                    let modifiers = [mods_depressed, mods_latched, mods_locked];
                    keys.hold(modifiers, [0, 0, group]);
                    tell(&mut state.news, Event::Held(keys.held()));
                }
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                let pause = if rate > 0 {
                    Duration::from_secs(1) / rate as u32
                } else {
                    Duration::ZERO
                };
                typing.pauses = (Duration::from_millis(delay.max(0) as u64), pause);
            }
            _ => {}
        }
    }
}
