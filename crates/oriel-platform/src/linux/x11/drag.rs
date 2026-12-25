//! Files that are dragged from the window to other programs.

use super::{
    super::{dragged, formats},
    drop::tell,
    link::Link,
    pixels,
    window::{self, Panel, XDND},
};
use crate::Clip;
use std::time::{Duration, Instant};
use x11rb::{
    protocol::{
        shape::{self, ConnectionExt as _},
        xinput::{ConnectionExt as _, DeviceId, GrabOwner, XIEventMask},
        xproto::{
            self, Atom, AtomEnum, ClientMessageEvent, ClipOrdering, ConfigureWindowAux,
            ConnectionExt as _, CreateGCAux, CreateWindowAux, EventMask, GrabMode, GrabStatus,
            ImageFormat, PropMode, SelectionNotifyEvent, SelectionRequestEvent, Timestamp, Window,
        },
    },
    wrapper::ConnectionExt as _,
};

/// How long a program has to say whether it takes the files, and to read them.
const PATIENCE: Duration = Duration::from_secs(4);
/// How far the picture is from the pointer, in pixels.
const ASIDE: i32 = 6;

pub(crate) struct Drag {
    files: Clip,
    device: DeviceId,
    /// The window with the picture, until the button comes up.
    picture: Option<Window>,
    over: Option<Over>,
    /// When the button came up.
    dropped: Option<(Instant, Timestamp)>,
    /// Whether another program has the files now.
    taken: bool,
}

/// A window that files can be dropped on.
struct Over {
    window: Window,
    /// Who is told, which may be somebody else than the window itself.
    ear: Window,
    /// The version of drag and drop that it speaks.
    version: u32,
    takes: bool,
    /// Whether it has not answered yet.
    thinks: bool,
    /// Where the pointer went in the meantime.
    next: Option<(i32, i32, Timestamp)>,
}

impl Drag {
    /// Takes the pointer, which has a button down over the window.
    pub fn start(
        link: &Link,
        panel: &Panel,
        device: DeviceId,
        paths: &[String],
        scale: f32,
    ) -> Option<Self> {
        let events = XIEventMask::BUTTON_RELEASE | XIEventMask::MOTION;
        let mode = GrabMode::ASYNC;
        let time = link.time.get();
        let grabbed = link
            .conn
            .xinput_xi_grab_device(
                panel.id,
                time,
                x11rb::NONE,
                device,
                mode,
                mode,
                GrabOwner::NO_OWNER,
                &[u32::from(events)],
            )
            .ok()?
            .reply()
            .ok()?;
        if grabbed.status != GrabStatus::SUCCESS {
            return None;
        }
        let selection = link.atoms.XdndSelection;
        link.conn
            .set_selection_owner(panel.id, selection, time)
            .ok()?;
        Some(Self {
            files: Clip::Files(paths.to_vec()),
            device,
            picture: picture(link, paths.len(), scale),
            over: None,
            dropped: None,
            taken: false,
        })
    }

    /// Whether the button is still down.
    pub fn is_held(&self) -> bool {
        self.dropped.is_none()
    }

    /// The pointer is at another place on all screens together.
    pub fn moved(&mut self, link: &Link, panel: &Panel, (x, y): (i32, i32), time: Timestamp) {
        if let Some(picture) = self.picture {
            let at = ConfigureWindowAux::new().x(x + ASIDE).y(y + ASIDE);
            link.conn.configure_window(picture, &at).ok();
        }
        let target = target(link, panel, x, y);
        let same = match (&self.over, &target) {
            (Some(over), Some((window, ..))) => over.window == *window,
            (None, None) => true,
            _ => false,
        };
        let atoms = &link.atoms;
        if !same {
            if let Some(over) = self.over.take() {
                tell(link, over.ear, atoms.XdndLeave, [panel.id, 0, 0, 0, 0]);
            }
            if let Some((window, ear, version)) = target {
                let mut data = [panel.id, XDND << 24, atoms.URIS, atoms.UTF8_STRING, 0];
                data[4] = u32::from(AtomEnum::STRING);
                tell(link, ear, atoms.XdndEnter, data);
                self.over = Some(Over {
                    window,
                    ear,
                    version,
                    takes: false,
                    thinks: false,
                    next: None,
                });
            }
        }
        if let Some(over) = &mut self.over {
            over.next = Some((x, y, time));
            over.follow(link, panel);
        }
    }

    /// The button came up.
    pub fn released(&mut self, link: &Link, panel: &Panel, time: Timestamp) {
        if let Some(picture) = self.picture.take() {
            link.conn.destroy_window(picture).ok();
        }
        link.conn.xinput_xi_ungrab_device(time, self.device).ok();
        self.dropped = Some((Instant::now(), time));
        // It may still think about whether it takes them.
        if self.over.as_ref().is_some_and(|over| !over.thinks) {
            self.drop(link, panel);
        }
    }

    fn drop(&mut self, link: &Link, panel: &Panel) {
        let Some((over, (_, time))) = self.over.as_ref().zip(self.dropped) else {
            return;
        };
        let atoms = &link.atoms;
        if over.takes {
            tell(link, over.ear, atoms.XdndDrop, [panel.id, 0, time, 0, 0]);
        } else {
            tell(link, over.ear, atoms.XdndLeave, [panel.id, 0, 0, 0, 0]);
            self.over = None;
        }
    }

    /// The program below the pointer answers.
    pub fn told(&mut self, link: &Link, panel: &Panel, message: &ClientMessageEvent) {
        let data = message.data.as_data32();
        let Some(over) = self.over.as_mut().filter(|over| over.window == data[0]) else {
            return;
        };
        if message.type_ == link.atoms.XdndStatus {
            over.takes = data[1] & 1 != 0;
            over.thinks = false;
            if self.dropped.is_some() {
                self.drop(link, panel);
            } else {
                over.follow(link, panel);
            }
        } else if message.type_ == link.atoms.XdndFinished {
            // Older programs do not say how it went.
            self.taken = over.version < 5 || data[1] & 1 != 0;
            self.over = None;
        }
    }

    /// The files, if another program has them now.
    pub fn taken(self) -> Option<Vec<String>> {
        match self.files {
            Clip::Files(files) if self.taken => Some(files),
            _ => None,
        }
    }

    /// When to stop waiting for the program that the files were dropped on.
    pub fn due(&self) -> Option<Instant> {
        self.dropped.map(|(since, _)| since + PATIENCE)
    }

    /// Whether nothing is left to do.
    pub fn is_over(&self) -> bool {
        self.dropped.is_some()
            && (self.over.is_none() || self.due().is_some_and(|due| due <= Instant::now()))
    }

    /// Hands over the list of files.
    pub fn answer(&self, link: &Link, request: &SelectionRequestEvent) {
        let atoms = &link.atoms;
        if request.target == atoms.TARGETS {
            // GNOME asks for this first when it takes them to a Wayland program.
            let string = AtomEnum::STRING.into();
            let kinds = [atoms.TARGETS, atoms.URIS, atoms.UTF8_STRING, string];
            return offer(link, request, &kinds);
        }
        let kind = match request.target {
            target if target == link.atoms.URIS => Some(formats::FILES),
            target if target == link.atoms.UTF8_STRING => Some("UTF8_STRING"),
            target if target == u32::from(AtomEnum::STRING) => Some("STRING"),
            _ => None,
        };
        let bytes = kind.and_then(|kind| formats::write(&self.files, kind));
        respond(link, request, request.target, bytes.as_deref());
    }
}

impl Over {
    /// Tells where the pointer is, unless an answer is still waited for.
    fn follow(&mut self, link: &Link, panel: &Panel) {
        if self.thinks {
            return;
        }
        if let Some((x, y, time)) = self.next.take() {
            self.thinks = true;
            let at = (x as u32) << 16 | (y as u32 & 0xFFFF);
            let atoms = &link.atoms;
            let data = [panel.id, 0, at, time, atoms.XdndActionCopy];
            // The window is named even if somebody else hears for it.
            let message = ClientMessageEvent::new(32, self.window, atoms.XdndPosition, data);
            link.conn
                .send_event(false, self.ear, EventMask::NO_EVENT, message)
                .ok();
        }
    }
}

/// Answers a program that wants to know which kinds of data there are.
pub(crate) fn offer(link: &Link, request: &SelectionRequestEvent, kinds: &[Atom]) {
    // Unlike everything else, this is a list of numbers.
    link.describe(request.requestor, request.property, AtomEnum::ATOM, kinds);
    notify(link, request, request.property);
}

/// Answers a program that wants to have something. Without bytes, it hears that
/// there is nothing.
pub(crate) fn respond(
    link: &Link,
    request: &SelectionRequestEvent,
    kind: Atom,
    bytes: Option<&[u8]>,
) {
    // Old programs leave the property out.
    let property = match request.property {
        x11rb::NONE => request.target,
        property => property,
    };
    if let Some(bytes) = bytes {
        link.conn
            .change_property8(PropMode::REPLACE, request.requestor, property, kind, bytes)
            .ok();
    }
    notify(link, request, bytes.map_or(x11rb::NONE, |_| property));
}

/// Tells a program that what it asked for is there.
pub(crate) fn notify(link: &Link, request: &SelectionRequestEvent, property: Atom) {
    let notice = SelectionNotifyEvent {
        response_type: xproto::SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: request.time,
        requestor: request.requestor,
        selection: request.selection,
        target: request.target,
        property,
    };
    link.conn
        .send_event(false, request.requestor, EventMask::NO_EVENT, notice)
        .ok();
}

/// The window at a place that takes what is dropped on it, who hears for it, and
/// which version of drag and drop it speaks.
fn target(link: &Link, panel: &Panel, x: i32, y: i32) -> Option<(Window, Window, u32)> {
    let (x, y) = (x as i16, y as i16);
    let mut window = link.root;
    // Windows are in frames, which are in other windows sometimes.
    for _ in 0..16 {
        let inside = link
            .conn
            .translate_coordinates(link.root, window, x, y)
            .ok()?;
        window = inside.reply().ok()?.child;
        if window == x11rb::NONE || window == panel.id {
            return None;
        }
        let atoms = &link.atoms;
        let ear = link.numbers(window, atoms.XdndProxy, AtomEnum::WINDOW);
        let ear = ear.first().copied().unwrap_or(window);
        let version = link.numbers(ear, atoms.XdndAware, AtomEnum::ATOM);
        if let Some(&version) = version.first().filter(|&&version| version >= 3) {
            return Some((window, ear, version));
        }
    }
    None
}

/// Shows what is dragged beside the pointer.
fn picture(link: &Link, count: usize, scale: f32) -> Option<Window> {
    let pixels = dragged::picture(count, scale);
    let (width, height) = (pixels.width() as u16, pixels.height() as u16);
    let aux = CreateWindowAux::new().override_redirect(1);
    let window = window::create(link, aux).ok()?;
    let (atoms, conn) = (&link.atoms, &link.conn);
    let kind = [atoms._NET_WM_WINDOW_TYPE_DND];
    link.describe(window, atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &kind);
    let pointer = conn.query_pointer(link.root).ok()?.reply().ok()?;
    let place = ConfigureWindowAux::new()
        .x(i32::from(pointer.root_x) + ASIDE)
        .y(i32::from(pointer.root_y) + ASIDE)
        .width(u32::from(width))
        .height(u32::from(height));
    conn.configure_window(window, &place).ok();
    // The pointer goes right through it.
    let order = ClipOrdering::UNSORTED;
    let (set, input, outline) = (shape::SO::SET, shape::SK::INPUT, shape::SK::BOUNDING);
    conn.shape_rectangles(set, input, order, window, 0, 0, &[])
        .ok();
    let solid = pixels::solid(&pixels);
    conn.shape_rectangles(set, outline, order, window, 0, 0, &solid)
        .ok();
    conn.map_window(window).ok();
    let context = link.id();
    conn.create_gc(context, window, &CreateGCAux::new()).ok();
    let bytes = pixels.pixels().iter().flat_map(|pixel| pixel.to_ne_bytes());
    let bytes: Vec<u8> = bytes.collect();
    let format = ImageFormat::Z_PIXMAP;
    conn.put_image(format, window, context, width, height, 0, 0, 0, 32, &bytes)
        .ok();
    conn.free_gc(context).ok();
    Some(window)
}
