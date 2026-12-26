//! The camera, as a mirror.

use super::{nothing, nothing_above};
use crate::{Action, Camera, Id, Pointer, State, Ui, motion::FRAME, panel::Panel, widgets::Tone};
use oriel_core::settings::MirrorShape;
use oriel_draw::{Color, Icon, Picture, Rect};
use std::f32::consts::PI;

pub(crate) const HEIGHT: f32 = 236.0;
const RADIUS: f32 = 16.0;
/// How much wider than high a photo is.
const PHOTO: f32 = 1.5;
/// A button on the picture, and the space around all of them.
const BUTTON: f32 = 28.0;
const MARGIN: f32 = 10.0;
/// How long the first picture takes to come into sight, in seconds.
const APPEAR: f32 = 0.35;
/// Where people decide which programs can use the camera.
const PRIVACY: Option<&str> = if cfg!(target_os = "macos") {
    Some("x-apple.systempreferences:com.apple.preference.security?Privacy_Camera")
} else if cfg!(windows) {
    Some("ms-settings:privacy-webcam")
} else {
    None
};

/// How large the pictures of the camera have to be, and which one is shown.
#[derive(Default)]
pub(crate) struct Glass {
    /// The width and the height, in pixels.
    pub size: (usize, usize),
    shown: Option<Picture>,
}

pub(crate) fn draw(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let shape = state.settings.mirror.shape;
    let place = frame(area, shape);
    let radius = if shape == MirrorShape::Round {
        place.h / 2.0
    } else {
        RADIUS
    };
    // It is not always at the same place between two pixels.
    let pixels = ui.canvas.pixels(place);
    panel.local.glass.size = (pixels.width() + 2, pixels.height() + 2);
    let picture = match &state.camera {
        Camera::On(picture) => Some(picture),
        _ => None,
    };
    if !ui.is_painting() && picture != panel.local.glass.shown.as_ref() {
        panel.local.glass.shown = picture.cloned();
        ui.redraw(place);
    }
    ui.canvas.rounded(place, radius, ui.look.card);
    let Some(picture) = picture else {
        explain(ui, place, state, panel);
        return;
    };
    let clear = ui.ease_from(Id::new("mirror"), 0.0, 1.0, APPEAR, place);
    ui.faded(clear, |ui| ui.canvas.film(place, radius, picture));
    controls(ui, place, state, panel);
}

/// Where the picture is.
fn frame(area: Rect, shape: MirrorShape) -> Rect {
    match shape {
        MirrorShape::Wide => area,
        MirrorShape::Photo => area.centered((area.h * PHOTO).min(area.w), area.h),
        MirrorShape::Round => {
            let side = area.h.min(area.w);
            area.centered(side, side)
        }
    }
}

/// Says why there is no picture, and what can be done about it.
fn explain(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let settings = PRIVACY.map(|link| ("Open the settings", Action::OpenLink(link.into())));
    let again = Some(("Try again", Action::Camera(true)));
    let (icon, title, hint, button) = match state.camera {
        Camera::Off | Camera::On(_) => (
            Icon::Webcam,
            "Look at yourself",
            "The camera is only on while you do",
            Some(("Turn on the camera", Action::Camera(true))),
        ),
        Camera::Starting => (Icon::Webcam, "One moment", "The camera turns on", None),
        Camera::Asking => (
            Icon::Webcam,
            "May Oriel use the camera?",
            "Your system asks you that right now",
            None,
        ),
        Camera::Denied => (
            Icon::WebcamSlash,
            "Oriel may not use the camera",
            if cfg!(target_os = "macos") {
                "You can change that in the settings of macOS"
            } else if cfg!(windows) {
                "You can change that in the settings of Windows"
            } else {
                "Your user may have to be in the group \"video\""
            },
            settings.or(again),
        ),
        Camera::Missing => (
            Icon::WebcamSlash,
            "There is no camera",
            "Connect one, and try again",
            again,
        ),
        Camera::Broken => (
            Icon::WebcamSlash,
            "The camera shows nothing",
            "Another app may be using it",
            again,
        ),
    };
    let (words, mut rows) = nothing_above(ui, area, 14.0 + 28.0, title, hint);
    if state.camera == Camera::Starting {
        // It breathes, so that nobody thinks that nothing happens.
        let beat = (ui.now() % 1.6 / 1.6) as f32;
        let opacity = if ui.look.pace > 0.0 {
            ui.redraw_at(ui.now() + 2.0 * FRAME, words);
            0.6 + 0.4 * (beat * 2.0 * PI).cos()
        } else {
            1.0
        };
        ui.faded(opacity, |ui| nothing(ui, words, icon, title, hint));
    } else {
        nothing(ui, words, icon, title, hint);
    }
    if let Some((label, action)) = button {
        let place = rows.cut_bottom(28.0).centered(ui.button_width(label), 28.0);
        if ui.button("camera", place, label, Tone::Accent) {
            panel.act(action);
        }
    }
}

/// What can be done with the picture. The buttons are there while the pointer is.
fn controls(ui: &mut Ui, area: Rect, state: &State, panel: &mut Panel) {
    let settings = &state.settings.mirror;
    let over = ui.interact(Id::new("mirror controls"), area).hovered;
    let next = (state.cameras.len() > 1).then(|| {
        let at = state.cameras.iter().position(|name| *name == state.used);
        &state.cameras[at.map_or(0, |at| (at + 1) % state.cameras.len())]
    });
    let mut buttons = vec![(
        Icon::FlipHorizontal,
        "Swap left and right",
        Action::Set("mirror.flipped", (!settings.flipped).into()),
    )];
    buttons.extend(next.map(|name| {
        let action = Action::Set("mirror.camera", name.as_str().into());
        (Icon::CameraRotate, "Another camera", action)
    }));
    buttons.push((Icon::Power, "Turn off", Action::Camera(false)));
    let row = Rect::new(
        area.center().x - BUTTON * buttons.len() as f32 / 2.0,
        area.bottom() - MARGIN - BUTTON,
        BUTTON * buttons.len() as f32,
        BUTTON,
    );
    let ids: Vec<_> = (0..buttons.len())
        .map(|at| Id::new(("glass", at)))
        .collect();
    let focused = ui.memory.focus.is_some_and(|id| ids.contains(&id));
    let shown = ui.ease_bool(Id::new("glass"), over || focused, row.inset(-4.0));
    let mut rest = row;
    ui.faded(shown, |ui| {
        ui.canvas
            .rounded(row.inset(-3.0), BUTTON / 2.0 + 3.0, Color::BLACK.faded(0.5));
        for ((icon, name, action), id) in buttons.into_iter().zip(ids) {
            if on_picture(ui, id, rest.cut_left(BUTTON), icon, name) {
                panel.actions.push(action);
            }
        }
    });
}

/// A button on a picture. What is behind it can have every colour, so it always looks
/// the same. Returns whether it was clicked.
fn on_picture(ui: &mut Ui, id: Id, area: Rect, icon: Icon, name: &str) -> bool {
    let mut response = ui.interact(id, area);
    ui.focusable(id, area, &mut response);
    ui.point_with(&response, Pointer::Hand);
    let lit = ui.ease_bool(id.part("lit"), response.hovered, area);
    let place = area.inset(1.0);
    ui.canvas
        .rounded(place, place.h / 2.0, Color::WHITE.faded(0.22 * lit));
    ui.focus_ring(&response, place, place.h / 2.0);
    let size = 16.0 * (1.0 - 0.1 * ui.pressed(id, &response, area));
    ui.canvas.icon(
        area.centered(size, size),
        icon,
        ui.look.icons,
        Color::WHITE.faded(0.82 + 0.18 * lit),
    );
    ui.tip(&response, area, name);
    response.clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, Screen, bench::Bench};
    use oriel_core::settings::Settings;
    use oriel_draw::{Pixmap, Size};

    const AREA: Rect = Rect::new(0.0, 0.0, 508.0, HEIGHT);

    fn with(camera: Camera) -> (State, Panel) {
        let screen = Screen {
            size: Size { w: 508.0, h: 400.0 },
            scale: 1.0,
            notch: None,
        };
        let mut state = State::new(Settings::default(), screen);
        state.camera = camera;
        let panel = Panel::new(&state);
        (state, panel)
    }

    fn picture() -> Camera {
        Camera::On(Picture::new(Pixmap::new(510, 238)))
    }

    fn click(state: &State, panel: &mut Panel, x: f32, y: f32) -> Vec<Action> {
        let mut bench = Bench::new(508, 400);
        bench.click(x, y, |ui| draw(ui, AREA, state, panel));
        std::mem::take(&mut panel.actions)
    }

    #[test]
    fn a_button_says_what_can_be_done() {
        let below = HEIGHT / 2.0 + 56.0 - 14.0;
        let on = vec![Action::Camera(true)];
        let settings = PRIVACY.map(|link| vec![Action::OpenLink(link.into()), Action::Close]);
        for (camera, wanted) in [
            (Camera::Off, on.clone()),
            (Camera::Starting, vec![]),
            (Camera::Asking, vec![]),
            (Camera::Missing, on.clone()),
            (Camera::Broken, on.clone()),
            (Camera::Denied, settings.unwrap_or(on)),
        ] {
            let (state, mut panel) = with(camera);
            assert_eq!(click(&state, &mut panel, 254.0, below), wanted);
        }
    }

    #[test]
    fn the_buttons_on_the_picture_change_it() {
        let (mut state, mut panel) = with(picture());
        let row = HEIGHT - MARGIN - BUTTON / 2.0;
        let flip = [Action::Set("mirror.flipped", false.into())];
        let off = [Action::Camera(false)];
        // With one camera, there is no other one.
        assert_eq!(click(&state, &mut panel, 240.0, row), flip);
        assert_eq!(click(&state, &mut panel, 268.0, row), off);
        assert_eq!(click(&state, &mut panel, 254.0, 100.0), []);

        state.cameras = vec!["Front".into(), "Back".into()];
        for (used, next) in [("Front", "Back"), ("Back", "Front"), ("Gone", "Front")] {
            state.used = used.into();
            let other = Action::Set("mirror.camera", next.into());
            assert_eq!(click(&state, &mut panel, 226.0, row), flip);
            assert_eq!(click(&state, &mut panel, 254.0, row), [other]);
            assert_eq!(click(&state, &mut panel, 282.0, row), off);
        }
    }

    #[test]
    fn the_pictures_are_as_large_as_their_place() {
        for (shape, size) in [
            (MirrorShape::Wide, (510, 238)),
            (MirrorShape::Photo, (356, 238)),
            (MirrorShape::Round, (238, 238)),
        ] {
            let (mut state, mut panel) = with(Camera::Starting);
            state.settings.mirror.shape = shape;
            let mut bench = Bench::new(508, 400);
            bench.send(Event::Left, |ui| draw(ui, AREA, &state, &mut panel));
            assert_eq!(panel.local.glass.size, size, "{shape:?}");
        }
    }

    #[test]
    fn a_new_picture_only_needs_its_own_place() {
        let (mut state, mut panel) = with(picture());
        state.settings.mirror.shape = MirrorShape::Round;
        let mut bench = Bench::new(508, 400);
        let mut look = |state: &State| {
            bench.memory.dirty.clear();
            bench.send(Event::Left, |ui| draw(ui, AREA, state, &mut panel));
            let dirty = bench.memory.dirty.clone();
            for _ in 0..2 {
                bench.paint(|ui| draw(ui, AREA, state, &mut panel));
                bench.now += 1.0;
            }
            dirty
        };
        let place = AREA.centered(HEIGHT, HEIGHT).inset(-3.0);
        assert!(look(&state).iter().all(|area| *area == place));
        assert_eq!(look(&state), [], "it is the same one");
        state.camera = picture();
        assert_eq!(look(&state), [place]);
    }
}
