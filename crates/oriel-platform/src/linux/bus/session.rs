//! Whether somebody sits in front of the computer, and whether it is plugged in.

use crate::{Message, Proxy, SystemEvent};
use futures_util::{StreamExt, stream::select_all};
use std::collections::HashMap;
use zbus::{Connection, MatchRule, MessageStream, OwnedVariant, Variant, message::Type::Signal};

/// Whoever dims and locks the screens says so with the same signal everywhere.
const SCREENS: [&str; 6] = [
    "org.freedesktop.ScreenSaver",
    "org.gnome.ScreenSaver",
    "org.cinnamon.ScreenSaver",
    "org.mate.ScreenSaver",
    "org.xfce.ScreenSaver",
    "org.kde.screensaver",
];

/// Who knows about the charger.
const POWER: &str = "/org/freedesktop/UPower";

/// Tells the program when the computer sleeps or is locked, when it is in use again, and
/// when the charger comes or goes.
pub(crate) async fn watch(conn: Connection, proxy: Proxy) -> zbus::Result<()> {
    let signal = || MatchRule::builder().msg_type(Signal);
    let mut news = Vec::new();
    for interface in SCREENS {
        let rule = signal().interface(interface).member("ActiveChanged");
        news.push(MessageStream::for_match_rule(rule.build()?, &conn, None).await?);
    }
    // Not every system has somebody who knows about sleep.
    let system = Connection::system().await.ok();
    if let Some(system) = &system {
        let sleep = signal()
            .interface("org.freedesktop.login1.Manager")
            .member("PrepareForSleep");
        let lock = signal()
            .interface("org.freedesktop.DBus.Properties")
            .member("PropertiesChanged")
            .path_namespace("/org/freedesktop/login1/session")
            .arg(0, "org.freedesktop.login1.Session");
        let power = signal()
            .interface("org.freedesktop.DBus.Properties")
            .member("PropertiesChanged")
            .path(POWER)
            .arg(0, "org.freedesktop.UPower");
        for rule in [sleep.build()?, lock.build()?, power.build()?] {
            news.push(MessageStream::for_match_rule(rule, system, None).await?);
        }
    }
    let own = match &system {
        Some(system) => own_session(system).await.unwrap_or_default(),
        None => String::new(),
    };
    let mut news = select_all(news);
    let mut state = State::default();
    while let Some(message) = news.next().await {
        let message = message?;
        let header = message.header();
        let body = message.body();
        let before = state.rests();
        match header.member().map(|member| member.as_str()) {
            Some("ActiveChanged") => state.dark = body.deserialize()?,
            Some("PrepareForSleep") => state.asleep = body.deserialize()?,
            Some("PropertiesChanged") => {
                let path = header.path().map(|path| path.as_str());
                if path != Some(own.as_str()) && path != Some(POWER) {
                    continue;
                }
                let (_, changed, _): (String, HashMap<String, OwnedVariant>, Vec<String>) =
                    body.deserialize()?;
                if changed.contains_key("OnBattery") {
                    proxy.send(Message::System(SystemEvent::Power));
                }
                if let Some(Variant::Bool(locked)) = changed.get("LockedHint").map(|value| &**value)
                {
                    state.locked = *locked;
                }
            }
            _ => {}
        }
        if state.rests() != before {
            let event = if state.rests() {
                SystemEvent::Resting
            } else {
                SystemEvent::Active
            };
            proxy.send(Message::System(event));
        }
    }
    Ok(())
}

#[derive(Default)]
struct State {
    dark: bool,
    locked: bool,
    asleep: bool,
}

impl State {
    fn rests(&self) -> bool {
        self.dark || self.locked || self.asleep
    }
}

/// Where the session of this person is among all of them.
async fn own_session(system: &Connection) -> zbus::Result<String> {
    let (name, path) = ("org.freedesktop.login1", "/org/freedesktop/login1");
    let manager = Some("org.freedesktop.login1.Manager");
    let id = std::env::var("XDG_SESSION_ID").unwrap_or_else(|_| "auto".into());
    let session = system
        .call_method(Some(name), path, manager, "GetSession", &id.as_str())
        .await?;
    let session: zbus::OwnedObjectPath = session.body().deserialize()?;
    Ok(session.to_string())
}
