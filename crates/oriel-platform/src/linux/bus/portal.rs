//! The portal, where programs ask the desktop for things: how it should look, and
//! shortcuts in Wayland sessions.

use super::{Taste, lock};
use crate::{Message, Proxy, Request, linux::ID};
use futures_util::StreamExt;
use oriel_core::keys::Chord;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use zbus::{
    Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Variant,
    message::{Body, Type::Signal},
};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
const GNOME: &str = "org.gnome.desktop.interface";
const KDE: &str = "org.kde.kdeglobals.KDE";
const APPEARANCE: &str = "org.freedesktop.appearance";

type Options<'a> = HashMap<&'a str, Variant<'a>>;
type Values = HashMap<String, OwnedVariant>;

/// Finds out how the desktop is set up, now and whenever that changes.
pub(crate) async fn watch_taste(conn: Connection, taste: Arc<Mutex<Taste>>) -> zbus::Result<()> {
    let bus = "org.freedesktop.DBus";
    // A desktop without a portal would try to start one, which takes long.
    let there = conn
        .call_method(
            Some(bus),
            "/org/freedesktop/DBus",
            Some(bus),
            "NameHasOwner",
            &PORTAL,
        )
        .await?;
    if !there.body().deserialize::<bool>()? {
        return Ok(());
    }
    let changes = MatchRule::builder()
        .msg_type(Signal)
        .interface(SETTINGS)
        .member("SettingChanged")
        .build()?;
    let mut changes = MessageStream::for_match_rule(changes, &conn, None).await?;
    let spaces = [GNOME, KDE, APPEARANCE];
    let all = conn
        .call_method(Some(PORTAL), PATH, Some(SETTINGS), "ReadAll", &&spaces[..])
        .await?;
    let all: HashMap<String, Values> = all.body().deserialize()?;
    for (space, values) in &all {
        for (key, value) in values {
            lock(&taste).learn(space, key, value);
        }
    }
    while let Some(change) = changes.next().await {
        let change = change?;
        let (space, key, value): (String, String, OwnedVariant) = change.body().deserialize()?;
        lock(&taste).learn(&space, &key, &value);
    }
    Ok(())
}

impl Taste {
    /// Takes in one setting, if it matters here.
    fn learn(&mut self, space: &str, key: &str, value: &Variant<'_>) {
        match (space, key, value) {
            (_, _, Variant::Variant(value)) => self.learn(space, key, value),
            (GNOME, "enable-animations", Variant::Bool(on)) => self.reduce_motion = !on,
            (GNOME, "clock-format", Variant::Str(format)) => {
                self.twelve_hours = Some(format.as_str() == "12h");
            }
            (APPEARANCE, "reduced-motion", Variant::U32(reduce)) => {
                self.reduce_motion = *reduce == 1;
            }
            (APPEARANCE, "contrast", Variant::U32(contrast)) => {
                self.more_contrast = *contrast == 1;
            }
            (APPEARANCE, "color-scheme", Variant::U32(scheme)) => self.light = *scheme == 2,
            (KDE, "AnimationDurationFactor", Variant::Str(factor)) => {
                self.reduce_motion = factor.trim().parse() == Ok(0.0);
            }
            _ => {}
        }
    }
}

/// Registers shortcuts and tells the program when one is pressed.
pub(crate) async fn shortcuts(
    conn: Connection,
    proxy: Proxy,
    wanted: Vec<(Request, Chord)>,
) -> zbus::Result<()> {
    // Desktops only trust programs that they know. This tells them which one it is.
    let registry = Some("org.freedesktop.host.portal.Registry");
    conn.call_method(
        Some(PORTAL),
        PATH,
        registry,
        "Register",
        &(ID, Options::new()),
    )
    .await
    .ok();
    let pressed = MatchRule::builder()
        .msg_type(Signal)
        .interface(SHORTCUTS)
        .member("Activated")
        .build()?;
    let mut pressed = MessageStream::for_match_rule(pressed, &conn, None).await?;
    let options = Options::from([
        ("handle_token", "oriel_session".into()),
        ("session_handle_token", "oriel".into()),
    ]);
    let hint = "oriel: this desktop does not let programs register shortcuts. Its own \
                settings can run \"oriel toggle\" when keys are pressed";
    let created = ask(&conn, "oriel_session", "CreateSession", &(options,)).await;
    let session = created.ok().flatten().and_then(|values| {
        let session = values.get("session_handle")?;
        match &**session {
            Variant::Str(path) => Some(path.to_string()),
            Variant::ObjectPath(path) => Some(path.to_string()),
            _ => None,
        }
    });
    let Some(session) = session else {
        eprintln!("{hint}");
        return Ok(());
    };
    let session = Session {
        conn: conn.clone(),
        path: OwnedObjectPath::try_from(session)?,
    };
    let names: Vec<String> = wanted.iter().map(|(request, _)| name(request)).collect();
    let list: Vec<(&str, Options)> = wanted
        .iter()
        .zip(&names)
        .map(|((_, chord), name)| {
            let about = Options::from([
                ("description", describe(name).into()),
                ("preferred_trigger", trigger(chord).into()),
            ]);
            (name.as_str(), about)
        })
        .collect();
    let options = Options::from([("handle_token", "oriel_bind".into())]);
    let body = (&session.path, list, "", options);
    if ask(&conn, "oriel_bind", "BindShortcuts", &body)
        .await?
        .is_none()
    {
        eprintln!("oriel: the desktop did not register the shortcuts");
    }
    while let Some(press) = pressed.next().await {
        let press = press?;
        let (from, name, _, _): (OwnedObjectPath, String, u64, Values) =
            press.body().deserialize()?;
        let place = names.iter().position(|other| *other == name);
        if let Some(place) = place.filter(|_| from == session.path) {
            proxy.send(Message::Asked(wanted[place].0.clone()));
        }
    }
    Ok(())
}

/// Shortcuts belong to a session, and end with it.
struct Session {
    conn: Connection,
    path: OwnedObjectPath,
}

impl Drop for Session {
    fn drop(&mut self) {
        let (conn, path) = (self.conn.clone(), self.path.clone());
        let close = async move {
            let interface = Some("org.freedesktop.portal.Session");
            conn.call_method(Some(PORTAL), &path, interface, "Close", &())
                .await
                .ok();
        };
        zruntime::spawn(close).detach();
    }
}

/// Asks the portal for something that takes a while. The answer comes as a signal,
/// and is none if the person or the desktop said no.
async fn ask<B>(
    conn: &Connection,
    token: &str,
    method: &str,
    body: &B,
) -> zbus::Result<Option<Values>>
where
    B: serde::Serialize + zbus::DynamicType,
{
    let own = conn.unique_name().map(|name| name.to_string());
    let own = own.unwrap_or_default();
    let own = own.trim_start_matches(':').replace('.', "_");
    let path = format!("{PATH}/request/{own}/{token}");
    let answer = MatchRule::builder()
        .msg_type(Signal)
        .interface("org.freedesktop.portal.Request")
        .member("Response")
        .path(path)
        .build()?;
    let mut answers = MessageStream::for_match_rule(answer, conn, None).await?;
    conn.call_method(Some(PORTAL), PATH, Some(SHORTCUTS), method, body)
        .await?;
    let Some(answer) = answers.next().await else {
        return Ok(None);
    };
    let answer = answer?;
    let read = |body: Body| body.deserialize::<(u32, Values)>();
    let (code, values) = read(answer.body())?;
    Ok((code == 0).then_some(values))
}

/// What a request is called on the bus, which stays the same forever.
fn name(request: &Request) -> String {
    let text = format!("{request:?}").to_lowercase();
    let words = text.split(|c: char| !c.is_ascii_alphanumeric());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join("-")
}

/// What people read in the settings of the desktop.
fn describe(name: &str) -> String {
    let words = name.replace('-', " ");
    let mut letters = words.chars();
    let first = letters.next().map(|letter| letter.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

/// Keys in the way that desktops agreed on.
fn trigger(chord: &Chord) -> String {
    let held = [
        (chord.control, "CTRL+"),
        (chord.alt, "ALT+"),
        (chord.shift, "SHIFT+"),
        (chord.command, "LOGO+"),
    ];
    let mut text: String = held
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
    text += match chord.key.as_str() {
        "Space" => "space",
        "Enter" => "Return",
        "Backspace" => "BackSpace",
        "PageUp" => "Page_Up",
        "PageDown" => "Page_Down",
        "`" => "grave",
        "-" => "minus",
        "=" => "equal",
        "[" => "bracketleft",
        "]" => "bracketright",
        "\\" => "backslash",
        ";" => "semicolon",
        "'" => "apostrophe",
        "," => "comma",
        "." => "period",
        "/" => "slash",
        letter if letter.chars().count() == 1 => return text + &letter.to_lowercase(),
        other => other,
    };
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use oriel_core::media::MediaCommand;
    use oriel_ui::View;

    #[test]
    fn keys_are_written_for_the_desktop() {
        let trigger = |text| trigger(&Chord::parse(text).unwrap());
        assert_eq!(trigger("Ctrl+Shift+Space"), "CTRL+SHIFT+space");
        assert_eq!(trigger("Super+Alt+V"), "ALT+LOGO+v");
        assert_eq!(trigger("F9"), "F9");
        assert_eq!(trigger("Ctrl+PageUp"), "CTRL+Page_Up");
        assert_eq!(trigger("Alt+/"), "ALT+slash");
    }

    #[test]
    fn requests_have_names() {
        assert_eq!(name(&Request::Toggle), "toggle");
        let next = Request::Media(MediaCommand::Next);
        assert_eq!(name(&next), "media-next");
        assert_eq!(name(&Request::Show(View::Settings)), "show-settings");
        assert_eq!(describe("media-next"), "Media next");
    }

    #[test]
    fn settings_of_different_desktops_are_understood() {
        let mut taste = Taste::default();
        taste.learn(GNOME, "clock-format", &"12h".into());
        taste.learn(GNOME, "enable-animations", &false.into());
        taste.learn(APPEARANCE, "color-scheme", &2_u32.into());
        taste.learn(APPEARANCE, "contrast", &1_u32.into());
        let expected = Taste {
            twelve_hours: Some(true),
            reduce_motion: true,
            more_contrast: true,
            light: true,
        };
        assert_eq!(taste, expected);
        taste.learn(KDE, "AnimationDurationFactor", &"0.5".into());
        assert!(!taste.reduce_motion);
        taste.learn(KDE, "AnimationDurationFactor", &"0".into());
        assert!(taste.reduce_motion);
        taste.learn(GNOME, "font-name", &"Cantarell 11".into());
    }
}
