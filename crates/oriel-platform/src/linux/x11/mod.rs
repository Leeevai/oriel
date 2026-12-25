//! X11, and also the Wayland sessions that have no place for windows like this
//! one, such as GNOME. Programs for X11 can still put them there.

pub(crate) mod clipboard;
mod drag;
mod drop;
mod frames;
mod link;
mod others;
mod pixels;
mod pointer;
mod scout;
mod screens;
mod shortcuts;
mod typing;
mod window;

use super::desktop::{Desktop, News, tell};
use crate::{Display, Frame, Message, Request, SystemEvent};
use drag::Drag;
use drop::Drops;
use frames::Frames;
use link::Link;
use oriel_core::keys::Chord;
use oriel_draw::PxRect;
use oriel_ui::{Button, Event as Told, Keyboard, Modifiers, Pointer};
use others::Others;
use pointer::Pointing;
use screens::{Place, Screens};
use shortcuts::Shortcuts;
use std::{
    os::fd::{AsFd, BorrowedFd},
    time::Instant,
};
use typing::Typing;
use window::Panel;
use x11rb::{
    connection::Connection,
    cursor,
    protocol::{
        Event,
        present::CompleteKind,
        xproto::{
            AtomEnum, ChangeWindowAttributesAux, ClientMessageData, ClientMessageEvent,
            ConnectionExt as _, Cursor, EventMask,
        },
    },
    resource_manager,
};

pub(crate) struct X11 {
    link: Link,
    screens: Screens,
    /// Whether the screens may be different now.
    changed: bool,
    /// The display that the panel is on.
    display: usize,
    panel: Panel,
    pointing: Pointing,
    typing: Typing,
    /// The keys that were held when that was told last.
    keys: Modifiers,
    frames: Frames,
    others: Others,
    /// Whether to tell when somebody goes to another window, the one that they were in
    /// last, and its display.
    follows: bool,
    front: Option<(u32, usize)>,
    shortcuts: Shortcuts,
    drops: Drops,
    drag: Option<Drag>,
    /// The shapes of the pointer that were needed so far.
    cursors: [Option<Cursor>; 3],
    /// How many programs were opened.
    opened: u32,
}

impl X11 {
    pub fn connect() -> Result<Self, String> {
        let link = Link::new()?;
        let screens = Screens::read(&link);
        screens::watch(&link);
        let panel = Panel::new(&link)?;
        Ok(Self {
            screens,
            changed: false,
            display: 0,
            pointing: Pointing::new(&link, panel.id)?,
            typing: Typing::new(&link),
            keys: Modifiers::default(),
            frames: Frames::new(&link, panel.id),
            others: Others::new(&link),
            follows: false,
            front: None,
            shortcuts: Shortcuts::default(),
            drops: Drops::default(),
            drag: None,
            cursors: [None; 3],
            opened: 0,
            panel,
            link,
        })
    }

    /// Where the display is that the panel is on.
    fn screen(&self) -> Place {
        let place = self.screens.place(self.display);
        place
            .or_else(|| self.screens.place(0))
            .expect("there is always a screen")
    }

    /// Tells if somebody went to another window.
    fn look_for_front(&mut self, news: &mut Vec<News>) {
        let display = self.others.display(&self.link, &self.screens);
        let front = display.map(|display| (self.others.front, display));
        // While windows change, there may be none.
        if self.follows && front.is_some() && front != self.front {
            self.front = front;
            let went = display.map(SystemEvent::Went);
            news.extend(went.map(|went| News::Message(Message::System(went))));
        }
    }

    /// Tells which keys are held, if those are others than before.
    fn hold(&mut self, held: Modifiers, news: &mut Vec<News>) {
        if std::mem::replace(&mut self.keys, held) != held {
            tell(news, Told::Held(held));
        }
    }

    /// Sorts out what the server said.
    fn heard(&mut self, event: Event, news: &mut Vec<News>) {
        let screen = self.screen();
        let link = &self.link;
        match event {
            Event::XinputMotion(event) => {
                link.time.set(event.time);
                if let Some(drag) = self.drag.as_mut().filter(|drag| drag.is_held()) {
                    let at = (event.root_x >> 16, event.root_y >> 16);
                    drag.moved(link, &self.panel, at, event.time);
                    return;
                }
                self.hold(pointer::modifiers(event.mods.effective), news);
                for event in self.pointing.moved(&event, screen) {
                    tell(news, event);
                }
            }
            Event::XinputButtonPress(event) => {
                link.time.set(event.time);
                for event in self.pointing.pressed(&event, screen) {
                    tell(news, event);
                }
            }
            Event::XinputButtonRelease(event) => {
                link.time.set(event.time);
                if let Some(drag) = self.drag.as_mut().filter(|drag| drag.is_held()) {
                    drag.released(link, &self.panel, event.time);
                    self.pointing.let_go();
                    // The program does not know that the button was needed.
                    tell(news, Told::Released(Button::Primary));
                    tell(news, Told::Left);
                    return;
                }
                for event in self.pointing.released(&event) {
                    tell(news, event);
                }
            }
            Event::XinputEnter(event) => {
                link.time.set(event.time);
                tell(news, self.pointing.entered(link, &event, screen));
            }
            Event::XinputLeave(event) => {
                link.time.set(event.time);
                if let Some(event) = self.pointing.left() {
                    tell(news, event);
                }
            }
            Event::XinputDeviceChanged(_) => self.pointing.read_wheels(link),
            // Wheels are buttons too, but they do not count.
            Event::XinputRawButtonPress(event) if (4..=7).contains(&event.detail) => {}
            Event::XinputRawButtonPress(_) | Event::XinputRawTouchBegin(_) => {
                if pointer::is_outside(link, &self.panel) {
                    tell(news, Told::PressedOutside);
                }
            }
            Event::KeyPress(event) => {
                link.time.set(event.time);
                if event.event == link.root {
                    if let Some(request) = self.shortcuts.pressed(&event) {
                        news.push(News::Message(Message::Asked(request)));
                    }
                } else if let Some(event) = self.typing.pressed(&event) {
                    tell(news, event);
                }
            }
            Event::KeyRelease(event) => {
                link.time.set(event.time);
                self.shortcuts.released();
            }
            Event::FocusIn(_) => self.typing.arrived(),
            Event::FocusOut(event) => {
                if let Some(event) = self.typing.went(&event) {
                    tell(news, event);
                }
            }
            Event::XkbStateNotify(event) => {
                self.typing.held(&event);
                let held = self.typing.keys.as_ref().map(|keys| keys.held());
                self.hold(held.unwrap_or(self.keys), news);
            }
            Event::XkbMapNotify(_) | Event::XkbNewKeyboardNotify(_) => {
                if self.typing.keys.is_some() {
                    self.typing.read_keys(link);
                }
                if let Some(keys) = &self.typing.keys {
                    self.shortcuts.renew(link, keys);
                }
            }
            Event::PresentCompleteNotify(event) if event.kind == CompleteKind::NOTIFY_MSC => {
                if let Some(ahead) = self.frames.shown(&event) {
                    news.push(News::Frame(ahead));
                }
            }
            Event::ShmCompletion(_) => self.panel.done(),
            Event::Expose(event) if event.window == self.panel.id => {
                let (x, y) = (i32::from(event.x), i32::from(event.y));
                let (width, height) = (i32::from(event.width), i32::from(event.height));
                let part = PxRect::new(x, y, x + width, y + height);
                self.panel.repaint(link, part);
            }
            Event::RandrScreenChangeNotify(_) | Event::RandrNotify(_) => self.changed = true,
            Event::PropertyNotify(event) => {
                let known = u32::from(AtomEnum::RESOURCE_MANAGER);
                if event.window == link.root && event.atom == known {
                    self.changed = true;
                } else if self.others.concerns(link, &event) {
                    if let Some(full) = self.others.look(link, &self.panel, screen) {
                        let full = SystemEvent::FullScreen(full);
                        news.push(News::Message(Message::System(full)));
                    }
                    self.look_for_front(news);
                }
            }
            Event::XfixesSelectionNotify(event) => {
                self.panel
                    .manager_changed(link, event.selection, event.owner);
            }
            Event::ClientMessage(event) => {
                if let Some(drag) = &mut self.drag {
                    drag.told(link, &self.panel, &event);
                }
                let told = self.drops.told(link, self.panel.id, screen, &event);
                if let Some(event) = told {
                    tell(news, event);
                }
            }
            Event::SelectionNotify(event) => {
                if let Some(event) = self.drops.arrived(link, self.panel.id, &event) {
                    tell(news, event);
                }
            }
            Event::SelectionRequest(event) => match &self.drag {
                Some(drag) if event.selection == link.atoms.XdndSelection => {
                    drag.answer(link, &event);
                }
                _ => drag::respond(link, &event, event.target, None),
            },
            _ => {}
        }
    }
}

impl Desktop for X11 {
    fn wire(&self) -> BorrowedFd<'_> {
        self.link.conn.as_fd()
    }

    fn read(&mut self, news: &mut Vec<News>) -> Result<(), String> {
        loop {
            // Answers that something waited for may have brought events along, so
            // this looks again after all of them were dealt with.
            let conn = &self.link.conn;
            let event = conn.flush().and_then(|()| conn.poll_for_event());
            match event.map_err(|error| format!("the X server is gone: {error}"))? {
                Some(event) => self.heard(event, news),
                None => break,
            }
        }
        // Not before everything was read, or a quick answer would go on for ever.
        self.frames.ask(&self.link);
        if let Some(ahead) = self.frames.tick() {
            news.push(News::Frame(ahead));
        }
        if self.drag.as_ref().is_some_and(Drag::is_over) {
            let taken = self.drag.take().and_then(Drag::taken);
            news.extend(taken.map(|files| News::Message(Message::Taken(files))));
        }
        if std::mem::take(&mut self.changed) {
            let screens = Screens::read(&self.link);
            if screens != self.screens {
                self.screens = screens;
                news.push(News::Displays);
            }
        }
        // An application may have the whole of the screen that the panel went to.
        let screen = self.screen();
        if self.others.screen != Some(screen)
            && let Some(full) = self.others.look(&self.link, &self.panel, screen)
        {
            let full = SystemEvent::FullScreen(full);
            news.push(News::Message(Message::System(full)));
        }
        Ok(())
    }

    fn due(&self) -> Option<Instant> {
        let drag = self.drag.as_ref().and_then(Drag::due);
        self.frames.due().into_iter().chain(drag).min()
    }

    fn displays(&self) -> &[Display] {
        &self.screens.displays
    }

    fn corner(&self, display: usize) -> Option<(i32, i32)> {
        let place = self.screens.place(display)?;
        Some((place.x, place.y))
    }

    fn present(&mut self, frame: &Frame) {
        let Some(screen) = self.screens.place(frame.display) else {
            return;
        };
        self.display = frame.display;
        let appears = !self.panel.shown;
        self.panel.present(&self.link, screen, frame);
        if appears {
            self.typing.shown(&self.link, &self.panel);
        }
    }

    fn hide(&mut self, display: usize) {
        self.display = display;
        self.panel.hide(&self.link);
    }

    fn follow_front(&mut self, on: bool) {
        self.follows = on;
        let display = self.front_display();
        self.front = display.map(|display| (self.others.front, display));
    }

    fn front_display(&mut self) -> Option<usize> {
        self.others.display(&self.link, &self.screens)
    }

    fn pointer_display(&mut self) -> Option<usize> {
        // In a Wayland session, it is only known over windows for X11.
        if self.link.guest {
            return None;
        }
        let at = self.link.conn.query_pointer(self.link.root).ok()?;
        let at = at.reply().ok()?;
        self.screens.at(i32::from(at.root_x), i32::from(at.root_y))
    }

    fn animate(&mut self, on: bool) {
        self.frames.run(&self.link, on);
    }

    fn show_pointer(&mut self, pointer: Pointer) {
        let (place, names) = match pointer {
            Pointer::Arrow => (0, ["default", "left_ptr"]),
            Pointer::Hand => (1, ["pointer", "hand2"]),
            Pointer::Text => (2, ["text", "xterm"]),
        };
        let conn = &self.link.conn;
        let load = || {
            let known = resource_manager::new_from_default(conn).ok()?;
            let theme = cursor::Handle::new(conn, self.link.number, &known).ok()?;
            let theme = theme.reply().ok()?;
            let found = names.iter().map(|name| theme.load_cursor(conn, name));
            found
                .filter_map(Result::ok)
                .find(|cursor| *cursor != x11rb::NONE)
        };
        let cursor = self.cursors[place].or_else(load);
        self.cursors[place] = cursor;
        if let Some(cursor) = cursor {
            let aux = ChangeWindowAttributesAux::new().cursor(cursor);
            conn.change_window_attributes(self.panel.id, &aux).ok();
        }
    }

    fn take_keys(&mut self, needed: Keyboard) {
        self.typing.take(&self.link, &self.panel, needed);
    }

    fn watch_clicks(&mut self, on: bool) {
        pointer::watch_presses(&self.link, on);
    }

    fn drag(&mut self, paths: &[String]) {
        let (device, scale) = (self.pointing.device, self.screen().scale);
        self.drag = Drag::start(&self.link, &self.panel, device, paths, scale);
    }

    fn shortcuts(&mut self, wanted: &[(Request, Chord)]) -> Option<Vec<Chord>> {
        // In a Wayland session, keys only come here while an X11 window has them.
        if self.link.guest {
            return None;
        }
        if wanted.is_empty() && self.shortcuts.is_empty() {
            return Some(Vec::new());
        }
        if self.typing.keys.is_none() {
            self.typing.read_keys(&self.link);
        }
        Some(match &self.typing.keys {
            Some(keys) => self.shortcuts.set(&self.link, keys, wanted),
            None => wanted.iter().map(|(_, chord)| chord.clone()).collect(),
        })
    }

    /// The name of a start, which says when the person asked for it. A window
    /// manager then knows that the new window belongs in front.
    fn token(&mut self) -> Option<String> {
        self.opened += 1;
        let (process, time) = (std::process::id(), self.link.time.get());
        let name = format!("oriel-{process}-{}_TIME{time}", self.opened);
        if self.link.guest {
            announce(&self.link, self.panel.id, &name);
        }
        Some(name)
    }
}

/// Tells everybody that a program starts. Programs for Wayland only get to the
/// front if the desktop has heard of that.
fn announce(link: &Link, window: u32, name: &str) {
    let screen = link.number;
    let text = format!("new: ID=\"{name}\" NAME=\"Oriel\" SCREEN={screen} SILENT=1\0");
    let atoms = &link.atoms;
    let mut kind = atoms._NET_STARTUP_INFO_BEGIN;
    for part in text.as_bytes().chunks(20) {
        let mut data = [0; 20];
        data[..part.len()].copy_from_slice(part);
        let mut message = ClientMessageEvent::new(32, window, kind, [0; 5]);
        (message.format, message.data) = (8, ClientMessageData::from(data));
        let to = EventMask::PROPERTY_CHANGE;
        link.conn.send_event(false, link.root, to, message).ok();
        kind = atoms._NET_STARTUP_INFO;
    }
}
