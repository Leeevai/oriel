//! The pointer and its buttons and wheels.

use super::{super::desktop::Clicks, link::Link, screens::Place, window::Panel};
use oriel_draw::Point;
use oriel_ui::{Button, Event, Modifiers};
use x11rb::protocol::{
    xinput::{
        ButtonPressEvent, ButtonReleaseEvent, ConnectionExt as _, Device, DeviceClassData,
        DeviceId, EnterEvent, EventMask, Fp1616, Fp3232, MotionEvent, PointerEventFlags,
        ScrollType, XIEventMask,
    },
    xproto::{ConnectionExt as _, Window},
};

/// How far one notch of a wheel goes, in logical units.
const NOTCH: f32 = 48.0;
/// After a swipe, whole notches still belong to it for this many milliseconds.
const SWIPE: u32 = 300;

/// A wheel, or two fingers on a touchpad: a number that grows while it turns.
struct Wheel {
    number: u16,
    sideways: bool,
    /// How much the number grows with one notch.
    notch: f64,
    value: f64,
}

pub(crate) struct Pointing {
    /// The pointer that a button was pressed with last.
    pub device: DeviceId,
    wheels: Vec<Wheel>,
    /// How many buttons are held that were pressed over the window.
    held: u32,
    /// Whether the pointer left while a button was held.
    outside: bool,
    clicks: Clicks,
    /// When fingers moved something last.
    swiped: Option<u32>,
}

impl Pointing {
    pub fn new(link: &Link, window: Window) -> Result<Self, String> {
        let version = link
            .conn
            .xinput_xi_query_version(2, 2)
            .map_err(|error| error.to_string())?
            .reply()
            .map_err(|_| "this X server is too old: it has no XInput 2")?;
        if (version.major_version, version.minor_version) < (2, 1) {
            return Err("this X server is too old: it has no XInput 2.1".into());
        }
        let events = XIEventMask::BUTTON_PRESS
            | XIEventMask::BUTTON_RELEASE
            | XIEventMask::MOTION
            | XIEventMask::ENTER
            | XIEventMask::LEAVE
            | XIEventMask::DEVICE_CHANGED;
        select(link, window, events);
        let mut pointing = Self {
            device: 0,
            wheels: Vec::new(),
            held: 0,
            outside: false,
            clicks: Clicks::default(),
            swiped: None,
        };
        pointing.read_wheels(link);
        Ok(pointing)
    }

    /// Reads which wheels there are and how far they were turned. They also turn
    /// while the pointer is over other windows.
    pub fn read_wheels(&mut self, link: &Link) {
        let devices = link.conn.xinput_xi_query_device(Device::ALL_MASTER).ok();
        let devices = devices.and_then(|cookie| cookie.reply().ok());
        let devices = devices.map(|reply| reply.infos).unwrap_or_default();
        self.wheels.clear();
        for device in devices {
            let classes = || device.classes.iter().map(|class| &class.data);
            let value = |number: u16| {
                classes().find_map(|class| match class {
                    DeviceClassData::Valuator(axis) if axis.number == number => {
                        Some(float(axis.value))
                    }
                    _ => None,
                })
            };
            for class in classes() {
                if let DeviceClassData::Scroll(scroll) = class
                    && let Some(value) = value(scroll.number)
                {
                    self.wheels.push(Wheel {
                        number: scroll.number,
                        sideways: scroll.scroll_type == ScrollType::HORIZONTAL,
                        notch: float(scroll.increment),
                        value,
                    });
                }
            }
        }
    }

    pub fn moved(&mut self, event: &MotionEvent, screen: Place) -> Vec<Event> {
        let at = position(screen, event.root_x, event.root_y);
        let mut events = vec![Event::Moved(at)];
        events.extend(self.scrolled(event));
        events
    }

    fn scrolled(&mut self, event: &MotionEvent) -> Option<Event> {
        let (mut dx, mut dy) = (0.0, 0.0);
        let mut values = event.axisvalues.iter().map(|value| float(*value));
        for number in 0..event.valuator_mask.len() * 32 {
            if event.valuator_mask[number / 32] >> (number % 32) & 1 == 0 {
                continue;
            }
            let value = values.next()?;
            let wheel = self
                .wheels
                .iter_mut()
                .find(|wheel| usize::from(wheel.number) == number);
            if let Some(wheel) = wheel
                && wheel.notch != 0.0
            {
                let turned = (value - wheel.value) / wheel.notch;
                wheel.value = value;
                *(if wheel.sideways { &mut dx } else { &mut dy }) -= turned;
            }
        }
        if (dx, dy) == (0.0, 0.0) {
            return None;
        }
        // Wheels turn by whole notches. Fingers do that only by chance.
        let whole = |notches: f64| (notches - notches.round()).abs() < 0.001;
        let fingers = !whole(dx) || !whole(dy);
        if fingers {
            self.swiped = Some(event.time);
        }
        let exact = self
            .swiped
            .is_some_and(|last| event.time.wrapping_sub(last) < SWIPE);
        Some(Event::Scrolled {
            dx: dx as f32 * NOTCH,
            dy: dy as f32 * NOTCH,
            exact,
        })
    }

    pub fn pressed(&mut self, event: &ButtonPressEvent, screen: Place) -> Vec<Event> {
        let at = position(screen, event.root_x, event.root_y);
        let Some(button) = button(event.detail) else {
            return self.notch(event).into_iter().collect();
        };
        self.device = event.deviceid;
        self.held += 1;
        let clicks = self.clicks.press(button, event.time, at);
        let held = modifiers(event.mods.effective);
        let press = Event::Pressed {
            button,
            clicks,
            held,
        };
        vec![Event::Moved(at), press]
    }

    /// Wheels that have no number to read press buttons.
    fn notch(&self, event: &ButtonPressEvent) -> Option<Event> {
        let emulated = u32::from(event.flags) & u32::from(PointerEventFlags::POINTER_EMULATED);
        if emulated != 0 && !self.wheels.is_empty() {
            return None;
        }
        let (dx, dy) = match event.detail {
            4 => (0.0, NOTCH),
            5 => (0.0, -NOTCH),
            6 => (NOTCH, 0.0),
            7 => (-NOTCH, 0.0),
            _ => return None,
        };
        let exact = false;
        Some(Event::Scrolled { dx, dy, exact })
    }

    pub fn released(&mut self, event: &ButtonReleaseEvent) -> Vec<Event> {
        let Some(button) = button(event.detail) else {
            return Vec::new();
        };
        self.held = self.held.saturating_sub(1);
        let mut events = vec![Event::Released(button)];
        if self.held == 0 && std::mem::take(&mut self.outside) {
            events.push(Event::Left);
        }
        events
    }

    pub fn entered(&mut self, link: &Link, event: &EnterEvent, screen: Place) -> Event {
        self.outside = false;
        self.read_wheels(link);
        Event::Moved(position(screen, event.root_x, event.root_y))
    }

    /// While a button is held, the window still has the pointer.
    pub fn left(&mut self) -> Option<Event> {
        self.outside = self.held > 0;
        (!self.outside).then_some(Event::Left)
    }

    /// The buttons are watched by something else now, such as a drag.
    pub fn let_go(&mut self) {
        (self.held, self.outside) = (0, false);
    }
}

/// Asks for events of all pointers on a window.
fn select(link: &Link, window: Window, events: XIEventMask) {
    let mask = EventMask {
        deviceid: Device::ALL_MASTER.into(),
        mask: vec![events],
    };
    link.conn.xinput_xi_select_events(window, &[mask]).ok();
}

/// Tells of presses anywhere on the screen, or stops doing so.
pub(crate) fn watch_presses(link: &Link, on: bool) {
    let events = if on {
        XIEventMask::RAW_BUTTON_PRESS | XIEventMask::RAW_TOUCH_BEGIN
    } else {
        XIEventMask::from(0_u32)
    };
    select(link, link.root, events);
}

/// Whether the pointer is somewhere else than on the panel.
pub(crate) fn is_outside(link: &Link, panel: &Panel) -> bool {
    let pointer = link.conn.query_pointer(link.root).ok();
    let pointer = pointer.and_then(|cookie| cookie.reply().ok());
    pointer.is_some_and(|at| !panel.covers(at.root_x.into(), at.root_y.into()))
}

fn button(number: u32) -> Option<Button> {
    match number {
        1 => Some(Button::Primary),
        3 => Some(Button::Secondary),
        _ => None,
    }
}

/// The keys in a set of bits, which X11 has used since the beginning.
pub(crate) fn modifiers(bits: u32) -> Modifiers {
    Modifiers {
        shift: bits & 1 != 0,
        control: bits & 1 << 2 != 0,
        alt: bits & 1 << 3 != 0,
        command: bits & 1 << 6 != 0,
    }
}

/// A place on all screens together, from the top left of one of them.
fn position(screen: Place, x: Fp1616, y: Fp1616) -> Point {
    let x = x as f32 / 65536.0;
    let y = y as f32 / 65536.0;
    Point::new(
        (x - screen.x as f32) / screen.scale,
        (y - screen.y as f32) / screen.scale,
    )
}

fn float(value: Fp3232) -> f64 {
    f64::from(value.integral) + f64::from(value.frac) / 4_294_967_296.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Place = Place {
        x: 1920,
        y: 0,
        width: 3840,
        height: 2160,
        scale: 2.0,
    };

    fn pointing() -> Pointing {
        let wheel = |number, sideways| Wheel {
            number,
            sideways,
            notch: 120.0,
            value: 600.0,
        };
        Pointing {
            device: 2,
            wheels: vec![wheel(2, true), wheel(3, false)],
            held: 0,
            outside: false,
            clicks: Clicks::default(),
            swiped: None,
        }
    }

    fn fp(value: f64) -> Fp3232 {
        let integral = value.floor();
        Fp3232 {
            integral: integral as i32,
            frac: ((value - integral) * 4_294_967_296.0) as u32,
        }
    }

    /// A movement in which some numbers changed.
    fn motion(time: u32, values: &[(usize, f64)]) -> MotionEvent {
        let mask = values
            .iter()
            .fold(0, |mask, (number, _)| mask | 1 << number);
        MotionEvent {
            time,
            root_x: 2020 << 16,
            root_y: 50 << 16,
            valuator_mask: vec![mask],
            axisvalues: values.iter().map(|(_, value)| fp(*value)).collect(),
            ..blank()
        }
    }

    fn blank() -> MotionEvent {
        MotionEvent {
            response_type: 0,
            extension: 0,
            sequence: 0,
            length: 0,
            event_type: 0,
            deviceid: 2,
            time: 0,
            detail: 0,
            root: 1,
            event: 2,
            child: 0,
            root_x: 0,
            root_y: 0,
            event_x: 0,
            event_y: 0,
            sourceid: 2,
            flags: PointerEventFlags::from(0_u32),
            mods: Default::default(),
            group: Default::default(),
            button_mask: Vec::new(),
            valuator_mask: Vec::new(),
            axisvalues: Vec::new(),
        }
    }

    #[test]
    fn positions_are_counted_from_the_screen() {
        let events = pointing().moved(&motion(0, &[(0, 7.0)]), SCREEN);
        assert_eq!(events, [Event::Moved(Point::new(50.0, 25.0))]);
    }

    #[test]
    fn wheels_go_by_notches_and_fingers_by_distances() {
        let mut pointing = pointing();
        let mut scroll = |time, values: &[(usize, f64)]| {
            let events = pointing.moved(&motion(time, values), SCREEN);
            events.into_iter().find_map(|event| match event {
                Event::Scrolled { dx, dy, exact } => Some((dx, dy, exact)),
                _ => None,
            })
        };
        assert_eq!(
            scroll(0, &[(0, 1.0), (3, 720.0)]),
            Some((0.0, -NOTCH, false))
        );
        assert_eq!(scroll(10, &[(3, 480.0)]), Some((0.0, 2.0 * NOTCH, false)));
        assert_eq!(scroll(20, &[(1, 480.0)]), None);
        let half = scroll(1000, &[(2, 630.0), (3, 480.0)]);
        assert_eq!(half, Some((-NOTCH / 4.0, 0.0, true)));
        assert_eq!(scroll(1100, &[(3, 600.0)]), Some((0.0, -NOTCH, true)));
        assert_eq!(scroll(2000, &[(3, 480.0)]), Some((0.0, NOTCH, false)));
    }

    #[test]
    fn a_held_button_keeps_the_pointer() {
        let mut pointing = pointing();
        let press = |detail| ButtonPressEvent { detail, ..blank() };
        let events = pointing.pressed(&press(1), SCREEN);
        assert!(matches!(events[1], Event::Pressed { clicks: 1, .. }));
        assert_eq!(pointing.left(), None);
        let events = pointing.released(&press(1));
        assert_eq!(events, [Event::Released(Button::Primary), Event::Left]);
        assert_eq!(pointing.left(), Some(Event::Left));
    }

    #[test]
    fn wheels_that_press_buttons_work_too() {
        let mut pointing = pointing();
        let mut press = ButtonPressEvent {
            detail: 5,
            ..blank()
        };
        let down = Event::Scrolled {
            dx: 0.0,
            dy: -NOTCH,
            exact: false,
        };
        assert_eq!(pointing.pressed(&press, SCREEN), [down]);
        press.flags = PointerEventFlags::POINTER_EMULATED;
        assert_eq!(pointing.pressed(&press, SCREEN), [], "it was read already");
    }
}
