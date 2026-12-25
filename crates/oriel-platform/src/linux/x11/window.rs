//! The one window: a panel above all others, which no window manager touches.

use super::{link::Link, pixels, pixels::Pixels, screens::Place};
use crate::Frame;
use oriel_draw::PxRect;
use x11rb::{
    connection::Connection,
    protocol::{
        shape::{self, ConnectionExt as _},
        xfixes::{ConnectionExt as _, SelectionEventMask},
        xproto::{
            Atom, AtomEnum, ClipOrdering, ColormapAlloc, ConfigureWindowAux, ConnectionExt as _,
            CreateGCAux, CreateWindowAux, EventMask, Gcontext, Gravity, Rectangle, StackMode,
            VisualClass, Visualid, Window, WindowClass,
        },
    },
};

/// The version of drag and drop that is spoken here.
pub(crate) const XDND: u32 = 5;

pub(crate) struct Panel {
    pub id: Window,
    context: Gcontext,
    /// Where it is, in pixels from the top left of all screens.
    place: Option<Rectangle>,
    /// The parts of it that take clicks.
    body: Option<[Rectangle; 2]>,
    pub shown: bool,
    pixels: Pixels,
    /// What belongs to whoever puts the windows together, so that they can be
    /// seen through.
    manager: Atom,
    composited: bool,
}

/// How windows look that can be seen through.
pub(crate) fn visual(link: &Link) -> Result<Visualid, String> {
    let screen = &link.conn.setup().roots[link.number];
    let depths = screen.allowed_depths.iter();
    let mut visuals = depths
        .filter(|depth| depth.depth == 32)
        .flat_map(|depth| &depth.visuals);
    let plain = visuals.find(|visual| {
        let colors = (visual.red_mask, visual.green_mask, visual.blue_mask);
        visual.class == VisualClass::TRUE_COLOR && colors == (0xFF_0000, 0xFF00, 0xFF)
    });
    let visual = plain.map(|visual| visual.visual_id);
    visual.ok_or_else(|| "this X server has no windows that can be seen through".into())
}

/// Makes a window that can be seen through, and that shows nothing yet.
pub(crate) fn create(link: &Link, aux: CreateWindowAux) -> Result<Window, String> {
    let visual = visual(link)?;
    let (colors, window) = (link.id(), link.id());
    let made = link
        .conn
        .create_colormap(ColormapAlloc::NONE, colors, link.root, visual)
        .and_then(|_| {
            let aux = aux.background_pixel(0).border_pixel(0).colormap(colors);
            link.conn.create_window(
                32,
                window,
                link.root,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_OUTPUT,
                visual,
                &aux,
            )
        });
    let made = made.map_err(|error| error.to_string())?;
    made.check().map_err(|error| error.to_string())?;
    link.introduce(window);
    Ok(window)
}

impl Panel {
    pub fn new(link: &Link) -> Result<Self, String> {
        let events = EventMask::EXPOSURE
            | EventMask::FOCUS_CHANGE
            | EventMask::KEY_PRESS
            | EventMask::KEY_RELEASE
            | EventMask::PROPERTY_CHANGE;
        // What was painted stays where it is on the screen while the window gets
        // another size, until the pixels for that size follow.
        let aux = CreateWindowAux::new()
            .override_redirect(1)
            .bit_gravity(Gravity::STATIC)
            .event_mask(events);
        let id = create(link, aux)?;
        let context = link.id();
        link.conn
            .create_gc(context, id, &CreateGCAux::new().graphics_exposures(0))
            .map_err(|error| error.to_string())?;
        let (atoms, conn) = (&link.atoms, &link.conn);
        let kind = [atoms._NET_WM_WINDOW_TYPE_DOCK];
        link.describe(id, atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &kind);
        link.describe(id, atoms.XdndAware, AtomEnum::ATOM, &[XDND]);
        let manager = format!("_NET_WM_CM_S{}", link.number);
        let manager = conn
            .intern_atom(false, manager.as_bytes())
            .map_err(|error| error.to_string())?
            .reply()
            .map_err(|error| error.to_string())?
            .atom;
        conn.xfixes_select_selection_input(
            id,
            manager,
            SelectionEventMask::SET_SELECTION_OWNER
                | SelectionEventMask::SELECTION_WINDOW_DESTROY
                | SelectionEventMask::SELECTION_CLIENT_CLOSE,
        )
        .ok();
        let owner = conn.get_selection_owner(manager).ok();
        let owner = owner.and_then(|cookie| cookie.reply().ok());
        Ok(Self {
            id,
            context,
            place: None,
            body: None,
            shown: false,
            pixels: Pixels::new(link),
            manager,
            composited: owner.is_some_and(|reply| reply.owner != x11rb::NONE),
        })
    }

    /// Where the window is on all screens together.
    pub fn place(&self) -> Option<Rectangle> {
        self.place.filter(|_| self.shown)
    }

    /// Whether a place on all screens together is on the panel itself, or on what is
    /// beside it.
    pub fn covers(&self, x: i32, y: i32) -> bool {
        let Some((window, body)) = self.place().zip(self.body) else {
            return false;
        };
        let (x, y) = (x - i32::from(window.x), y - i32::from(window.y));
        body.iter().any(|part| {
            let (x, y) = (x - i32::from(part.x), y - i32::from(part.y));
            (0..i32::from(part.width)).contains(&x) && (0..i32::from(part.height)).contains(&y)
        })
    }

    pub fn present(&mut self, link: &Link, screen: Place, frame: &Frame) {
        let Frame {
            area,
            body,
            beside,
            pixels,
            changed,
            ..
        } = *frame;
        let conn = &link.conn;
        let px = |length: f32| (length * screen.scale).round();
        let place = Rectangle {
            x: (screen.x + px(area.x) as i32) as i16,
            y: (screen.y + px(area.y) as i32) as i16,
            width: pixels.width().max(1) as u16,
            height: pixels.height().max(1) as u16,
        };
        let body = [body, beside].map(|part| {
            let (left, top) = (px(part.x - area.x).max(0.0), px(part.y - area.y).max(0.0));
            Rectangle {
                x: left as i16,
                y: top as i16,
                width: (px(part.right() - area.x) - left).max(0.0) as u16,
                height: (px(part.bottom() - area.y) - top).max(0.0) as u16,
            }
        });
        let fresh = self.pixels.fill(link, pixels, changed);
        let solid = (!self.composited && !fresh.is_empty()).then(|| pixels::solid(pixels));
        let set = |how, body: Option<[Rectangle; 2]>| {
            if let Some(body) = body {
                self.shape(link, how, shape::SK::INPUT, &body);
            }
            if let Some(solid) = &solid {
                self.shape(link, how, shape::SK::BOUNDING, solid);
            }
        };
        let moves = self.place != Some(place);
        if moves {
            // With only its old shape in the new place, the window would lose the
            // pointer that rests on it for a moment.
            set(shape::SO::UNION, Some(body));
            let aux = ConfigureWindowAux::new()
                .x(i32::from(place.x))
                .y(i32::from(place.y))
                .width(u32::from(place.width))
                .height(u32::from(place.height));
            conn.configure_window(self.id, &aux).ok();
        }
        let shaped = moves || self.body != Some(body);
        set(shape::SO::SET, shaped.then_some(body));
        (self.place, self.body) = (Some(place), Some(body));
        if self.shown {
            self.pixels.show(link, self.id, self.context, fresh);
        } else {
            // It is filled once it is on the screen. Before that, there is nothing
            // to paint on.
            self.shown = true;
            conn.map_window(self.id).ok();
            self.raise(link);
            self.pixels
                .show(link, self.id, self.context, pixels.bounds());
        }
    }

    fn shape(&self, link: &Link, how: shape::SO, kind: shape::SK, areas: &[Rectangle]) {
        let order = ClipOrdering::UNSORTED;
        link.conn
            .shape_rectangles(how, kind, order, self.id, 0, 0, areas)
            .ok();
    }

    /// Puts the window above all others.
    pub fn raise(&self, link: &Link) {
        if self.shown {
            let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
            link.conn.configure_window(self.id, &above).ok();
        }
    }

    pub fn hide(&mut self, link: &Link) {
        if std::mem::take(&mut self.shown) {
            // If this is the end, nobody sends it later.
            let sent = link.conn.unmap_window(self.id);
            sent.and_then(|_| link.conn.flush()).ok();
        }
    }

    /// Shows a part again that the server has lost.
    pub fn repaint(&mut self, link: &Link, part: PxRect) {
        if self.shown {
            self.pixels.show(link, self.id, self.context, part);
        }
    }

    /// The server has read what was to be shown.
    pub fn done(&mut self) {
        self.pixels.done();
    }

    /// Somebody puts the windows together now, or stopped doing so.
    pub fn manager_changed(&mut self, link: &Link, selection: Atom, owner: Window) {
        if selection != self.manager {
            return;
        }
        self.composited = owner != x11rb::NONE;
        if self.composited {
            let (set, kind) = (shape::SO::SET, shape::SK::BOUNDING);
            link.conn
                .shape_mask(set, kind, self.id, 0, 0, x11rb::NONE)
                .ok();
        }
    }
}
