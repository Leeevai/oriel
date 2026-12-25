//! The screens, and how many pixels a logical unit has on them.

use super::{Globals, State};
use crate::{Display, linux::desktop::News};
use oriel_draw::Size;
use oriel_ui::Screen;
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    globals::GlobalList,
    protocol::{
        wl_output::{self, Mode, Transform, WlOutput},
        wl_registry::WlRegistry,
    },
};
use wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_v1::{self, ZxdgOutputV1};

/// How many pixels there are for 120 logical units. Everything that a compositor
/// can choose is a whole number of these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Scale(pub i32);

impl Scale {
    pub fn factor(self) -> f32 {
        self.0 as f32 / 120.0
    }

    /// The smallest number of logical units that is a whole number of pixels.
    pub fn step(self) -> i32 {
        120 / divisor(self.0, 120)
    }

    /// The pixels of a number of units that [`step`](Self::step) divides.
    pub fn pixels(self, units: i32) -> i32 {
        units * self.0 / 120
    }
}

/// The largest number that divides both.
fn divisor(a: i32, b: i32) -> i32 {
    if b == 0 { a.max(1) } else { divisor(b, a % b) }
}

pub(super) struct Output {
    /// Its number in the list of the compositor.
    pub number: u32,
    pub output: WlOutput,
    logical: Option<ZxdgOutputV1>,
    name: String,
    /// Columns and rows, before it is turned.
    pixels: (i32, i32),
    /// Whether what was wide is high.
    turned: bool,
    /// Frames in 1000 seconds.
    rate: i32,
    /// How large it is in logical units.
    size: Option<(i32, i32)>,
    /// Its scale as a whole number, which may be rounded up.
    whole: i32,
    /// The scale that windows on it were told to have.
    told: Option<Scale>,
    /// Whether all of this is known.
    known: bool,
}

#[derive(Default)]
pub(super) struct Screens {
    pub displays: Vec<Display>,
    outputs: Vec<Output>,
    fractions: bool,
}

impl Screens {
    pub fn new(list: &GlobalList, queue: &QueueHandle<State>, globals: &Globals) -> Self {
        let mut screens = Self {
            fractions: globals.has_fractions(),
            ..Self::default()
        };
        for global in list.contents().clone_list() {
            if global.interface == WlOutput::interface().name {
                let (number, version) = (global.name, global.version);
                screens.add(list.registry(), queue, globals, number, version);
            }
        }
        screens
    }

    pub fn add(
        &mut self,
        registry: &WlRegistry,
        queue: &QueueHandle<State>,
        globals: &Globals,
        number: u32,
        version: u32,
    ) {
        let output: WlOutput = registry.bind(number, version.min(4), queue, number);
        let logical = globals.logical.as_ref();
        self.outputs.push(Output {
            number,
            logical: logical.map(|manager| manager.get_xdg_output(&output, queue, number)),
            output,
            name: String::new(),
            pixels: (0, 0),
            turned: false,
            rate: 0,
            size: None,
            whole: 1,
            told: None,
            known: false,
        });
    }

    /// A screen is gone. Says whether anything changes by that.
    pub fn remove(&mut self, number: u32) -> bool {
        let gone = |output: &Output| output.number == number;
        let Some(place) = self.outputs.iter().position(gone) else {
            return false;
        };
        let output = self.outputs.remove(place);
        if let Some(logical) = output.logical {
            logical.destroy();
        }
        if output.output.version() >= 3 {
            output.output.release();
        }
        self.settle()
    }

    /// The screen that the program calls by this number.
    pub fn get(&self, display: usize) -> Option<&Output> {
        self.outputs
            .iter()
            .filter(|output| output.known)
            .nth(display)
    }

    /// Whether this is still one of the screens.
    pub fn has(&self, output: &WlOutput) -> bool {
        self.outputs.iter().any(|known| known.output == *output)
    }

    /// The number that the program has for a screen.
    pub fn number(&self, output: &WlOutput) -> Option<usize> {
        let mut known = self.outputs.iter().filter(|output| output.known);
        known.position(|known| known.output == *output)
    }

    fn find(&mut self, number: u32) -> Option<&mut Output> {
        self.outputs
            .iter_mut()
            .find(|output| output.number == number)
    }

    /// The compositor says how many pixels windows on a screen should have. Says
    /// whether that is new.
    pub fn tell(&mut self, number: u32, scale: Scale) -> bool {
        let Some(output) = self.find(number) else {
            return false;
        };
        output.told = Some(scale);
        self.settle()
    }

    /// Describes the screens for the program. Says whether they are different.
    fn settle(&mut self) -> bool {
        let known = self.outputs.iter().filter(|output| output.known);
        let displays = known.enumerate().map(|(place, output)| {
            let scale = output.scale(self.fractions).factor();
            let (w, h) = output.logical_size(self.fractions);
            let name = match output.name.as_str() {
                "" => format!("Screen {}", place + 1),
                name => name.to_owned(),
            };
            Display {
                name,
                screen: Screen {
                    size: Size::new(w as f32, h as f32),
                    scale,
                    notch: None,
                },
                // Nobody says which one is the main one, but one has to be.
                main: place == 0,
            }
        });
        let displays: Vec<_> = displays.collect();
        let different = displays != self.displays;
        self.displays = displays;
        different
    }

    pub fn scale_of(&self, output: &Output) -> Scale {
        output.scale(self.fractions)
    }
}

impl Output {
    /// Columns and rows as one sees them.
    fn seen(&self) -> (i32, i32) {
        let (columns, rows) = self.pixels;
        if self.turned {
            (rows, columns)
        } else {
            (columns, rows)
        }
    }

    fn scale(&self, fractions: bool) -> Scale {
        if !fractions {
            return Scale(self.whole.max(1) * 120);
        }
        let guessed = || {
            let (width, _) = self.size.filter(|(width, _)| *width > 0)?;
            let times = f64::from(self.seen().0) / f64::from(width);
            Some(Scale((times * 120.0).round() as i32)).filter(|scale| scale.0 >= 60)
        };
        let whole = Scale(self.whole.max(1) * 120);
        self.told.or_else(guessed).unwrap_or(whole)
    }

    fn logical_size(&self, fractions: bool) -> (i32, i32) {
        self.size.unwrap_or_else(|| {
            let factor = self.scale(fractions).factor();
            let (columns, rows) = self.seen();
            let units = |pixels: i32| (pixels as f32 / factor).round() as i32;
            (units(columns), units(rows))
        })
    }

    /// How long it shows a frame, in seconds.
    pub fn period(&self) -> f64 {
        if self.rate > 1000 {
            1000.0 / f64::from(self.rate)
        } else {
            1.0 / 60.0
        }
    }
}

impl Dispatch<WlOutput, u32> for State {
    fn event(
        state: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        number: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(output) = state.screens.find(*number) else {
            return;
        };
        match event {
            wl_output::Event::Geometry {
                transform: WEnum::Value(transform),
                ..
            } => {
                output.turned = matches!(
                    transform,
                    Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270
                );
            }
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                refresh,
            } if flags.contains(Mode::Current) => {
                (output.pixels, output.rate) = ((width, height), refresh);
            }
            wl_output::Event::Scale { factor } => output.whole = factor,
            wl_output::Event::Name { name } => output.name = name,
            wl_output::Event::Done => {
                output.known = true;
                // Its scale may be another one now, and windows will be told again.
                output.told = None;
                if state.screens.settle() {
                    state.news.push(News::Displays);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<ZxdgOutputV1, u32> for State {
    fn event(
        state: &mut Self,
        logical: &ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        number: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(output) = state.screens.find(*number) else {
            return;
        };
        match event {
            zxdg_output_v1::Event::LogicalSize { width, height } => {
                output.size = Some((width, height));
            }
            zxdg_output_v1::Event::Name { name } if output.name.is_empty() => output.name = name,
            // Later versions leave this to the screen itself.
            zxdg_output_v1::Event::Done if logical.version() < 3 => {
                if state.screens.settle() {
                    state.news.push(News::Displays);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_and_units_meet_at_every_step() {
        for (scale, step, pixels) in [
            (120, 1, 1),
            (240, 1, 2),
            (150, 4, 5),
            (180, 2, 3),
            (210, 4, 7),
            (132, 10, 11),
            (130, 12, 13),
        ] {
            let scale = Scale(scale);
            assert_eq!((scale.step(), scale.pixels(step)), (step, pixels));
        }
    }
}
