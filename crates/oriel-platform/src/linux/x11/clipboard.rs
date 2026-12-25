//! The clipboard of X11, which belongs to whichever program copied last. Everyone
//! else asks that program for what is on it.

use super::{
    super::{
        clipboard::{MOST, Order},
        entries, formats,
        mail::{Inbox, doze},
    },
    drag::{notify, respond},
    link::Link,
};
use crate::{Clip, Message, Proxy};
use std::{
    collections::HashMap,
    os::fd::AsFd,
    time::{Duration, Instant},
};
use x11rb::{
    COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT,
    connection::{Connection, RequestConnection},
    protocol::{
        Event,
        xfixes::{ConnectionExt as _, SelectionEventMask},
        xproto::{
            Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux,
            EventMask, PropMode, Property, PropertyNotifyEvent, SelectionRequestEvent, Timestamp,
            Window, WindowClass,
        },
    },
    wrapper::ConnectionExt as _,
};

/// How long another program has to answer, each time.
const PATIENCE: Duration = Duration::from_secs(1);
/// Larger things are handed over in parts of this many bytes.
const PART: usize = 256 << 10;

struct Keeper<'a> {
    link: Link,
    window: Window,
    proxy: &'a Proxy,
    watches: bool,
    /// What was copied here, while it is on the clipboard.
    ours: Option<Clip>,
    /// When something was copied that was not read yet.
    copied: Option<Timestamp>,
    /// What is on its way to other programs.
    sending: Vec<Sending>,
    /// What programs are called, by the class of their windows.
    names: HashMap<String, String>,
}

/// Something that another program fetches in parts.
struct Sending {
    to: Window,
    property: Atom,
    kind: Atom,
    bytes: Vec<u8>,
    sent: usize,
}

/// Looks after the clipboard until the program ends.
pub(crate) fn keep(orders: &Inbox<Order>, proxy: &Proxy) -> Result<(), String> {
    let mut keeper = Keeper::new(proxy)?;
    loop {
        let mut idle = true;
        while let Some(event) = keeper.next()? {
            keeper.heard(&event);
            idle = false;
        }
        if let Some(time) = keeper.copied.take() {
            keeper.tell(time);
            idle = false;
        }
        if let Some(order) = orders.next() {
            match order {
                Order::Watch(on) => keeper.watches = on,
                Order::Copy(clip) => keeper.copy(clip),
                Order::Paste(answer) => {
                    answer.send(keeper.text()).ok();
                }
                Order::End => {
                    keeper.hand_over();
                    return Ok(());
                }
            }
            idle = false;
        }
        if idle {
            orders.wait(keeper.link.conn.as_fd(), None)?;
        }
    }
}

impl<'a> Keeper<'a> {
    fn new(proxy: &'a Proxy) -> Result<Self, String> {
        let link = Link::new()?;
        let window = link.id();
        let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        let conn = &link.conn;
        let made = conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            link.root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            COPY_FROM_PARENT,
            &aux,
        );
        made.map_err(|error| error.to_string())?;
        let version = conn.xfixes_query_version(5, 0);
        let version = version.map_err(|error| error.to_string())?.reply();
        version.map_err(|_| "this X server has no XFixes")?;
        let events = SelectionEventMask::SET_SELECTION_OWNER;
        conn.xfixes_select_selection_input(window, link.atoms.CLIPBOARD, events)
            .map_err(|error| error.to_string())?;
        Ok(Self {
            link,
            window,
            proxy,
            watches: false,
            ours: None,
            copied: None,
            sending: Vec::new(),
            names: HashMap::new(),
        })
    }

    fn next(&self) -> Result<Option<Event>, String> {
        let conn = &self.link.conn;
        let event = conn.flush().and_then(|()| conn.poll_for_event());
        event.map_err(|error| error.to_string())
    }

    fn heard(&mut self, event: &Event) {
        let clipboard = self.link.atoms.CLIPBOARD;
        match event {
            Event::XfixesSelectionNotify(event) if event.selection == clipboard => {
                let other = event.owner != self.window && event.owner != x11rb::NONE;
                if other && self.watches {
                    self.copied = Some(event.selection_timestamp);
                }
            }
            Event::SelectionClear(event) if event.selection == clipboard => self.ours = None,
            Event::SelectionRequest(event) => self.answer(event),
            Event::PropertyNotify(event) if event.window != self.window => self.send_more(event),
            _ => {}
        }
    }

    /// Waits for an event, and deals with all others in the meantime.
    fn wait_for<T>(&mut self, wanted: impl Fn(&Event) -> Option<T>) -> Option<T> {
        let until = Instant::now() + PATIENCE;
        loop {
            while let Some(event) = self.next().ok()? {
                if let Some(found) = wanted(&event) {
                    return Some(found);
                }
                self.heard(&event);
            }
            let left = until.checked_duration_since(Instant::now())?;
            doze(&[self.link.conn.as_fd()], Some(left)).ok()?;
        }
    }

    /// Asks the other program for what is on the clipboard, in one of its types.
    fn ask(&mut self, kind: Atom, time: Timestamp) -> Option<Vec<u8>> {
        let (atoms, window) = (self.link.atoms, self.window);
        let (selection, property) = (atoms.CLIPBOARD, atoms.ORIEL_DATA);
        let conn = &self.link.conn;
        conn.delete_property(window, property).ok()?;
        conn.convert_selection(window, selection, kind, property, time)
            .ok()?;
        let place = self.wait_for(|event| match event {
            Event::SelectionNotify(event)
                if (event.selection, event.target) == (selection, kind) =>
            {
                Some(event.property)
            }
            _ => None,
        })?;
        if place == x11rb::NONE {
            return None;
        }
        let (bytes, whole) = self.fetch()?;
        if whole {
            return Some(bytes);
        }
        // Large things come in parts. The last one is empty.
        let mut all = Vec::new();
        loop {
            self.wait_for(|event| match event {
                Event::PropertyNotify(event) => {
                    let new = event.state == Property::NEW_VALUE;
                    (new && (event.window, event.atom) == (window, property)).then_some(())
                }
                _ => None,
            })?;
            let (part, _) = self.fetch()?;
            if part.is_empty() {
                return Some(all);
            }
            all.extend(part);
            if all.len() > MOST {
                return None;
            }
        }
    }

    /// Takes what another program left at the window, and says whether that is
    /// everything.
    fn fetch(&self) -> Option<(Vec<u8>, bool)> {
        let property = self.link.atoms.ORIEL_DATA;
        let most = (MOST / 4) as u32;
        let conn = &self.link.conn;
        let reply = conn.get_property(true, self.window, property, AtomEnum::ANY, 0, most);
        let reply = reply.ok()?.reply().ok()?;
        Some((reply.value, reply.type_ != self.link.atoms.INCR))
    }

    /// The types that the clipboard can be read in, and their names.
    fn offered(&mut self, time: Timestamp) -> Option<Vec<(Atom, String)>> {
        let list = self.ask(self.link.atoms.TARGETS, time)?;
        let numbers = list.as_chunks::<4>().0.iter();
        let numbers = numbers.map(|bytes| u32::from_ne_bytes(*bytes));
        // All of them are asked for before the first answer is read.
        let conn = &self.link.conn;
        let names: Vec<_> = numbers
            .filter(|&number| number != x11rb::NONE)
            .map(|number| (number, conn.get_atom_name(number)))
            .collect();
        let known = names.into_iter().filter_map(|(number, name)| {
            let name = name.ok()?.reply().ok()?.name;
            Some((number, String::from_utf8(name).ok()?))
        });
        Some(known.collect())
    }

    fn read(&mut self, best: Best, time: Timestamp) -> Option<(Clip, bool)> {
        let offered = self.offered(time)?;
        let names: Vec<&str> = offered.iter().map(|(_, name)| name.as_str()).collect();
        let kind = best(&names)?;
        let secret = formats::is_secret(&names);
        let (number, _) = offered.iter().find(|(_, name)| name == kind)?;
        let bytes = self.ask(*number, time)?;
        Some((formats::read(kind, bytes)?, secret))
    }

    /// Tells the program what was copied.
    fn tell(&mut self, time: Timestamp) {
        let app = self.front();
        if let Some((clip, concealed)) = self.read(formats::best, time) {
            self.proxy.send(Message::Clipboard {
                clip,
                app,
                concealed,
            });
        }
    }

    /// The text on the clipboard.
    fn text(&mut self) -> Option<String> {
        let clip = match &self.ours {
            Some(clip) => clip.clone(),
            None => self.read(formats::best_text, x11rb::CURRENT_TIME)?.0,
        };
        match clip {
            Clip::Text(text) => Some(text),
            Clip::Files(paths) => Some(paths.join("\n")),
            Clip::Image { .. } => None,
        }
    }

    /// The name of the program whose window is in front.
    fn front(&mut self) -> Option<String> {
        let link = &self.link;
        let front = link.numbers(link.root, link.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW);
        let front = front.first().copied().filter(|&id| id != x11rb::NONE)?;
        let (property, kind) = (AtomEnum::WM_CLASS, AtomEnum::STRING);
        let class = link.conn.get_property(false, front, property, kind, 0, 256);
        let class = class.ok()?.reply().ok()?.value;
        // The first part is about the window, the second about the program.
        let class = class.split(|&byte| byte == 0).nth(1)?;
        let class = String::from_utf8_lossy(class).into_owned();
        let name = self.names.entry(class).or_insert_with_key(|class| {
            let entry = entries::find(&entries::data_folders(), class);
            entry.map_or_else(|| class.clone(), |entry| entry.name)
        });
        Some(name.clone())
    }

    fn copy(&mut self, clip: Clip) {
        self.ours = Some(clip);
        self.sending.clear();
        let (clipboard, now) = (self.link.atoms.CLIPBOARD, x11rb::CURRENT_TIME);
        let conn = &self.link.conn;
        conn.set_selection_owner(self.window, clipboard, now).ok();
    }

    /// Another program wants to have what was copied here.
    fn answer(&mut self, request: &SelectionRequestEvent) {
        let (link, atoms) = (&self.link, &self.link.atoms);
        let ours = self.ours.as_ref();
        let Some(clip) = ours.filter(|_| request.selection == atoms.CLIPBOARD) else {
            return respond(link, request, request.target, None);
        };
        if request.target == atoms.TARGETS {
            let mut kinds = vec![atoms.TARGETS];
            kinds.extend(self.kinds(clip));
            let bytes: Vec<u8> = kinds.iter().flat_map(|kind| kind.to_ne_bytes()).collect();
            // This kind is numbers of four bytes, unlike everything else.
            let property = request.property;
            let conn = &link.conn;
            conn.change_property(
                PropMode::REPLACE,
                request.requestor,
                property,
                AtomEnum::ATOM,
                32,
                kinds.len() as u32,
                &bytes,
            )
            .ok();
            return notify(link, request, property);
        }
        let name = link.conn.get_atom_name(request.target).ok();
        let name = name.and_then(|cookie| cookie.reply().ok());
        let name = name.and_then(|reply| String::from_utf8(reply.name).ok());
        let bytes = name
            .as_deref()
            .and_then(|name| formats::write(clip, name))
            .map(|bytes| bytes.into_owned());
        let kind = match name.as_deref() {
            Some("TEXT") => atoms.UTF8_STRING,
            _ => request.target,
        };
        let most = link.conn.maximum_request_bytes().min(4 << 20) - 1024;
        match bytes {
            Some(bytes) if bytes.len() > most => self.send_parts(request, kind, bytes),
            bytes => respond(link, request, kind, bytes.as_deref()),
        }
    }

    /// The numbers of the types in which something can be had.
    fn kinds(&self, clip: &Clip) -> Vec<Atom> {
        let conn = &self.link.conn;
        let names = formats::offered(clip);
        let names: Vec<_> = names
            .iter()
            .map(|name| conn.intern_atom(false, name.as_bytes()))
            .collect();
        let known = names
            .into_iter()
            .filter_map(|cookie| Some(cookie.ok()?.reply().ok()?.atom));
        known.collect()
    }

    /// Starts to hand over something large. The other program takes away each part
    /// before it gets the next one.
    fn send_parts(&mut self, request: &SelectionRequestEvent, kind: Atom, bytes: Vec<u8>) {
        let link = &self.link;
        let (to, property) = (request.requestor, request.property);
        let events = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        link.conn.change_window_attributes(to, &events).ok();
        let length = [bytes.len() as u32];
        link.describe(to, property, link.atoms.INCR, &length);
        notify(link, request, property);
        self.sending.push(Sending {
            to,
            property,
            kind,
            bytes,
            sent: 0,
        });
    }

    fn send_more(&mut self, event: &PropertyNotifyEvent) {
        if event.state != Property::DELETE {
            return;
        }
        let place = self
            .sending
            .iter()
            .position(|sending| (sending.to, sending.property) == (event.window, event.atom));
        let Some(place) = place else {
            return;
        };
        let sending = &mut self.sending[place];
        let end = (sending.sent + PART).min(sending.bytes.len());
        let part = &sending.bytes[sending.sent..end];
        let (mode, kind) = (PropMode::REPLACE, sending.kind);
        self.link
            .conn
            .change_property8(mode, sending.to, sending.property, kind, part)
            .ok();
        sending.sent = end;
        // The last part is empty.
        if part.is_empty() {
            self.sending.remove(place);
        }
    }

    /// Asks whoever keeps the clipboard of programs that end to do so.
    fn hand_over(&mut self) {
        let atoms = self.link.atoms;
        let (manager, property) = (atoms.CLIPBOARD_MANAGER, atoms.ORIEL_DATA);
        let conn = &self.link.conn;
        let owner = conn.get_selection_owner(manager).ok();
        let owner = owner.and_then(|cookie| cookie.reply().ok());
        let there = owner.is_some_and(|reply| reply.owner != x11rb::NONE);
        let Some(clip) = self.ours.as_ref().filter(|_| there) else {
            return;
        };
        let kinds = self.kinds(clip);
        self.link
            .describe(self.window, property, AtomEnum::ATOM, &kinds);
        let (save, now) = (atoms.SAVE_TARGETS, x11rb::CURRENT_TIME);
        conn.convert_selection(self.window, manager, save, property, now)
            .ok();
        self.wait_for(|event| match event {
            Event::SelectionNotify(event) if event.selection == manager => Some(()),
            _ => None,
        });
    }
}

/// Chooses one of several types.
type Best = fn(&[&str]) -> Option<&'static str>;
