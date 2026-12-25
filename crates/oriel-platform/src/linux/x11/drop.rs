//! Files that are dragged onto the window from other programs.

use super::{super::formats, link::Link, screens::Place};
use oriel_draw::Point;
use oriel_ui::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, SelectionNotifyEvent, Timestamp,
    Window,
};

/// Something that is held over the window.
#[derive(Default)]
pub(crate) struct Drops {
    /// The window it comes from.
    source: Window,
    /// Whether it can be had as a list of files.
    offers: bool,
    /// The files, once the other program has said which.
    files: Option<Vec<String>>,
    /// Whether it was asked.
    asked: bool,
    at: Point,
    /// Whether the files were dropped before it was known which.
    dropped: bool,
}

impl Drops {
    /// Another program says something about what it drags.
    pub fn told(
        &mut self,
        link: &Link,
        window: Window,
        screen: Place,
        message: &ClientMessageEvent,
    ) -> Option<Event> {
        let atoms = &link.atoms;
        let data = message.data.as_data32();
        if message.type_ == atoms.XdndEnter {
            *self = Self {
                source: data[0],
                ..Self::default()
            };
            let types = if data[1] & 1 == 0 {
                data[2..].to_vec()
            } else {
                link.numbers(data[0], atoms.XdndTypeList, AtomEnum::ATOM)
            };
            self.offers = types.contains(&atoms.URIS);
            return None;
        }
        if self.source == x11rb::NONE || data[0] != self.source {
            return None;
        }
        if message.type_ == atoms.XdndPosition {
            let (x, y) = ((data[2] >> 16) as i32, (data[2] & 0xFFFF) as i32);
            self.at = Point::new(
                (x - screen.x) as f32 / screen.scale,
                (y - screen.y) as f32 / screen.scale,
            );
            self.ask(link, window, data[3]);
            self.answer(link, window);
            return self.over();
        }
        if message.type_ == atoms.XdndLeave {
            let was_over = self.over().is_some();
            *self = Self::default();
            return was_over.then_some(Event::FilesLeft);
        }
        if message.type_ == atoms.XdndDrop {
            self.dropped = true;
            self.ask(link, window, data[2]);
            return self.finish(link, window);
        }
        None
    }

    /// Asks which files they are, once.
    fn ask(&mut self, link: &Link, window: Window, time: Timestamp) {
        if self.offers && !std::mem::replace(&mut self.asked, true) {
            let atoms = &link.atoms;
            let (selection, kind, property) = (atoms.XdndSelection, atoms.URIS, atoms.ORIEL_DATA);
            link.conn
                .convert_selection(window, selection, kind, property, time)
                .ok();
        }
    }

    /// The other program says which files they are.
    pub fn arrived(
        &mut self,
        link: &Link,
        window: Window,
        event: &SelectionNotifyEvent,
    ) -> Option<Event> {
        if event.selection != link.atoms.XdndSelection || !self.asked || self.files.is_some() {
            return None;
        }
        let list = (event.property != x11rb::NONE)
            .then(|| read(link, window))
            .flatten();
        self.files = Some(formats::paths(&list.unwrap_or_default()));
        if self.dropped {
            return self.finish(link, window);
        }
        self.answer(link, window);
        self.over()
    }

    fn over(&self) -> Option<Event> {
        let files = self.files.as_ref()?;
        (!files.is_empty()).then_some(Event::FilesOver(self.at))
    }

    /// Says whether the files can be dropped here.
    fn answer(&self, link: &Link, window: Window) {
        let atoms = &link.atoms;
        let takes = self.over().is_some();
        // It wants to hear of every movement, not only of those that leave an area.
        let flags = u32::from(takes) | 2;
        let action = if takes {
            atoms.XdndActionCopy
        } else {
            x11rb::NONE
        };
        tell(
            link,
            self.source,
            atoms.XdndStatus,
            [window, flags, 0, 0, action],
        );
    }

    /// Takes the files that were dropped, if it is known which they are.
    fn finish(&mut self, link: &Link, window: Window) -> Option<Event> {
        if self.offers && self.files.is_none() {
            return None;
        }
        let atoms = &link.atoms;
        let files = self.files.take().unwrap_or_default();
        let took = !files.is_empty();
        let action = if took {
            atoms.XdndActionCopy
        } else {
            x11rb::NONE
        };
        let data = [window, u32::from(took), action, 0, 0];
        tell(link, self.source, atoms.XdndFinished, data);
        *self = Self::default();
        took.then_some(Event::FilesDropped(files))
    }
}

/// The list that another program has put at the window.
fn read(link: &Link, window: Window) -> Option<String> {
    let property = link.atoms.ORIEL_DATA;
    let reply = link
        .conn
        .get_property(true, window, property, AtomEnum::ANY, 0, 1 << 22);
    let list = reply.ok()?.reply().ok()?.value;
    Some(String::from_utf8_lossy(&list).into_owned())
}

/// Sends a message about something that is dragged.
pub(crate) fn tell(link: &Link, to: Window, kind: u32, data: [u32; 5]) {
    let message = ClientMessageEvent::new(32, to, kind, data);
    link.conn
        .send_event(false, to, EventMask::NO_EVENT, message)
        .ok();
}
