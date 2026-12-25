//! The pointer and its buttons and wheels.

use super::{Globals, State, cursor::Cursors};
use crate::linux::desktop::{Clicks, News, tell};
use oriel_draw::Point;
use oriel_ui::{Button, Event, Pointer};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    protocol::{
        wl_pointer::{self, Axis, AxisSource, ButtonState, WlPointer},
        wl_seat::WlSeat,
    },
};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape, WpCursorShapeDeviceV1,
};

/// How far one notch of a wheel goes, in logical units.
const NOTCH: f32 = 48.0;
/// How far compositors say that is, which is about ten pixels.
const TOLD: f32 = 10.0;

pub(super) struct Pointing {
    pointer: Option<WlPointer>,
    /// Lets the compositor draw one of the usual shapes.
    device: Option<WpCursorShapeDeviceV1>,
    cursors: Cursors,
    shape: Pointer,
    /// Says that the pointer came onto the panel, while it is there.
    entered: Option<u32>,
    /// Whether it is on the surface that watches for clicks elsewhere.
    elsewhere: bool,
    at: Point,
    /// Says which press was the last one on the panel.
    pub pressed: Option<u32>,
    clicks: Clicks,
    turned: Turned,
}

/// What wheels and fingers did, until the compositor says that this is all.
#[derive(Clone, Copy, Default)]
struct Turned {
    /// How far it is to the side and down.
    way: [f32; 2],
    /// By how many notches a wheel was turned, if it has them.
    notches: [Option<f32>; 2],
    /// Whether fingers do it, and things have to follow them.
    fingers: bool,
}

impl Pointing {
    pub fn new(conn: &Connection) -> Self {
        Self {
            pointer: None,
            device: None,
            cursors: Cursors::new(conn),
            shape: Pointer::Arrow,
            entered: None,
            elsewhere: false,
            at: Point::default(),
            pressed: None,
            clicks: Clicks::default(),
            turned: Turned::default(),
        }
    }

    /// There is a pointer now, or none any more.
    pub fn meet(
        &mut self,
        globals: &Globals,
        queue: &QueueHandle<State>,
        seat: &WlSeat,
        there: bool,
    ) {
        if there == self.pointer.is_some() {
            return;
        }
        if let Some(device) = self.device.take() {
            device.destroy();
        }
        if let Some(pointer) = self.pointer.take() {
            pointer.release();
        }
        if there {
            let pointer = seat.get_pointer(queue, ());
            let shapes = globals.shapes.as_ref();
            self.device = shapes.map(|shapes| shapes.get_pointer(&pointer, queue, ()));
            self.pointer = Some(pointer);
        }
    }

    pub fn show(
        &mut self,
        globals: &Globals,
        queue: &QueueHandle<State>,
        scale: f32,
        shape: Pointer,
    ) {
        self.shape = shape;
        let (Some(serial), Some(pointer)) = (self.entered, &self.pointer) else {
            return;
        };
        if let Some(device) = &self.device {
            let shape = match shape {
                Pointer::Arrow => Shape::Default,
                Pointer::Hand => Shape::Pointer,
                Pointer::Text => Shape::Text,
            };
            device.set_shape(serial, shape);
        } else {
            self.cursors
                .show(globals, queue, pointer, serial, scale, shape);
        }
    }

    /// Something else has the pointer now.
    pub fn let_go(&mut self) {
        (self.entered, self.elsewhere) = (None, false);
        self.turned = Turned::default();
    }

    /// There is no window any more.
    pub fn forget(&mut self) {
        self.let_go();
        self.pressed = None;
    }
}

impl Turned {
    /// What the program is told.
    fn event(self) -> Option<Event> {
        let [dx, dy] = [0, 1].map(|axis| match self.notches[axis] {
            Some(notches) => notches * NOTCH,
            None if self.fingers => self.way[axis],
            None => self.way[axis] / TOLD * NOTCH,
        });
        ((dx, dy) != (0.0, 0.0)).then_some(Event::Scrolled {
            dx: -dx,
            dy: -dy,
            exact: self.fingers,
        })
    }
}

impl State {
    /// Where the pointer is on the screen.
    fn move_pointer(&mut self, x: f64, y: f64) {
        let (left, top) = self.panel.origin();
        self.pointing.at = Point::new(left + x as f32, top + y as f32);
        tell(&mut self.news, Event::Moved(self.pointing.at));
    }

    fn turn(&mut self) {
        let turned = std::mem::take(&mut self.pointing.turned);
        if self.pointing.entered.is_some() {
            self.news.extend(turned.event().map(News::Event));
        }
    }
}

impl Dispatch<WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        pointer: &WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        let axis = |axis: WEnum<Axis>| match axis {
            WEnum::Value(Axis::HorizontalScroll) => 0,
            _ => 1,
        };
        let here = state.pointing.entered.is_some();
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            } => {
                state.pointing.elsewhere = state.outside.is(&surface);
                if state.is_panel(&surface) {
                    state.pointing.entered = Some(serial);
                    state.move_pointer(surface_x, surface_y);
                    let scale = state.panel.scale();
                    let shape = state.pointing.shape;
                    state.pointing.show(&state.globals, queue, scale, shape);
                }
            }
            wl_pointer::Event::Leave { .. } => {
                state.pointing.elsewhere = false;
                if state.pointing.entered.take().is_some() {
                    state.pointing.turned = Turned::default();
                    tell(&mut state.news, Event::Left);
                }
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } if here => state.move_pointer(surface_x, surface_y),
            wl_pointer::Event::Button {
                serial,
                time,
                button,
                state: WEnum::Value(pressed),
            } => {
                if state.pointing.elsewhere && pressed == ButtonState::Pressed {
                    tell(&mut state.news, Event::PressedOutside);
                }
                /// The numbers that Linux has for the two buttons.
                const LEFT: u32 = 0x110;
                const RIGHT: u32 = 0x111;
                let button = match button {
                    LEFT if here => Button::Primary,
                    RIGHT if here => Button::Secondary,
                    _ => return,
                };
                let event = if pressed == ButtonState::Pressed {
                    state.pointing.pressed = Some(serial);
                    let at = state.pointing.at;
                    Event::Pressed {
                        button,
                        clicks: state.pointing.clicks.press(button, time, at),
                        held: state.typing.held(),
                    }
                } else {
                    Event::Released(button)
                };
                tell(&mut state.news, event);
            }
            wl_pointer::Event::Axis {
                axis: which, value, ..
            } => {
                state.pointing.turned.way[axis(which)] += value as f32;
                // Old compositors do not say when that is all.
                if pointer.version() < 5 {
                    state.turn();
                }
            }
            wl_pointer::Event::AxisSource {
                axis_source: WEnum::Value(source),
            } => {
                state.pointing.turned.fingers =
                    matches!(source, AxisSource::Finger | AxisSource::Continuous);
            }
            wl_pointer::Event::AxisDiscrete {
                axis: which,
                discrete,
            } => {
                let notches = &mut state.pointing.turned.notches[axis(which)];
                *notches = Some(notches.unwrap_or(0.0) + discrete as f32);
            }
            wl_pointer::Event::AxisValue120 {
                axis: which,
                value120,
            } => {
                let notches = &mut state.pointing.turned.notches[axis(which)];
                *notches = Some(notches.unwrap_or(0.0) + value120 as f32 / 120.0);
            }
            wl_pointer::Event::Frame => state.turn(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheels_go_by_notches_and_fingers_by_distance() {
        let wheel = Turned {
            way: [0.0, 15.0],
            notches: [None, Some(1.0)],
            fingers: false,
        };
        let down = Event::Scrolled {
            dx: 0.0,
            dy: -NOTCH,
            exact: false,
        };
        assert_eq!(wheel.event(), Some(down.clone()));
        let old = Turned {
            way: [0.0, 10.0],
            ..Turned::default()
        };
        assert_eq!(old.event(), Some(down));
        let fingers = Turned {
            way: [3.5, 0.0],
            fingers: true,
            ..Turned::default()
        };
        let along = Event::Scrolled {
            dx: -3.5,
            dy: 0.0,
            exact: true,
        };
        assert_eq!(fingers.event(), Some(along));
        assert_eq!(Turned::default().event(), None);
    }
}
