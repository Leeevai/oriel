//! Screen readers. They have a bus of their own, which this program only goes to while the
//! desktop says that somebody is there. What is on the pages is written down for them only
//! while one of them wants to hear about it, or has just asked.

use super::{
    Watch, atspi,
    atspi::{Answer, Page},
    has_owner, listen, lock,
};
use crate::{Message, Proxy};
use futures_util::{StreamExt, stream::select};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use zbus::{
    Connection, MatchRule, MessageStream, OwnedVariant, Variant,
    connection::Builder,
    message::Type::{MethodCall, Signal},
    wire::StructureBuilder,
};
use zruntime::mpmc;

/// Who knows whether there are screen readers.
const STATUS: (&str, &str) = ("org.a11y.Bus", "/org/a11y/bus");
/// Who knows all programs and all screen readers.
const REGISTRY: &str = "org.a11y.atspi.Registry";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// How long somebody listens after a question, if they do not say so.
const LISTENS: Duration = Duration::from_secs(120);

/// Whether somebody reads.
#[derive(Default)]
pub(crate) struct Reading {
    /// Whether anybody wants to hear about news.
    hears: AtomicBool,
    /// When somebody asked last.
    asked: Mutex<Option<Instant>>,
}

impl Reading {
    pub fn is_on(&self) -> bool {
        let just_now = |asked: Instant| asked.elapsed() < LISTENS;
        self.hears.load(Ordering::Relaxed) || lock(&self.asked).is_some_and(just_now)
    }

    fn end(&self) {
        self.hears.store(false, Ordering::Relaxed);
        *lock(&self.asked) = None;
    }
}

/// What the program and this side of it share.
#[derive(Clone)]
pub(super) struct Desk {
    pub proxy: Proxy,
    pub reading: Arc<Reading>,
    pub pages: mpmc::Receiver<Page>,
}

/// Goes to the bus of the screen readers whenever there are any.
pub(super) async fn watch(conn: Connection, desk: Desk) -> zbus::Result<()> {
    let status = MatchRule::builder()
        .msg_type(Signal)
        .interface(PROPERTIES)
        .member("PropertiesChanged")
        .path(STATUS.1);
    let status = MessageStream::for_match_rule(status.build()?, &conn, None).await?;
    let mut news = select(status, owners(&conn, STATUS.0).await?);
    let mut serves: Option<Watch> = None;
    loop {
        let on = is_on(&conn).await;
        if on != serves.is_some() {
            serves = on.then(|| listen(serve(conn.clone(), desk.clone())));
            if !on {
                desk.reading.end();
            }
        }
        if news.next().await.is_none() {
            return Ok(());
        }
    }
}

/// Says whenever a name on a bus goes to another program, or to none.
async fn owners(conn: &Connection, name: &'static str) -> zbus::Result<MessageStream> {
    let rule = MatchRule::builder()
        .msg_type(Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg(0, name);
    MessageStream::for_match_rule(rule.build()?, conn, None).await
}

/// Whether the desktop says that programs should talk to screen readers. This does not
/// start anything that does not run yet.
async fn is_on(conn: &Connection) -> bool {
    if !has_owner(conn, STATUS.0).await.unwrap_or_default() {
        return false;
    }
    for name in ["IsEnabled", "ScreenReaderEnabled"] {
        let asked = ("org.a11y.Status", name);
        let answer = conn
            .call_method(Some(STATUS.0), STATUS.1, Some(PROPERTIES), "Get", &asked)
            .await;
        let value = answer.and_then(|answer| answer.body().deserialize::<OwnedVariant>());
        if value.is_ok_and(|value| *value == Variant::Bool(true)) {
            return true;
        }
    }
    false
}

/// What can happen while there are screen readers.
enum News {
    Said(zbus::Result<zbus::Message>),
    /// There is something new to read.
    Page(Page),
    /// Somebody wants to hear about something, or does not any more.
    Listeners,
    /// The registry has come or gone.
    Registry(zbus::Result<zbus::Message>),
}

/// Answers screen readers until this is dropped.
async fn serve(session: Connection, desk: Desk) -> zbus::Result<()> {
    let address = session
        .call_method(Some(STATUS.0), STATUS.1, Some(STATUS.0), "GetAddress", &())
        .await?;
    let address: String = address.body().deserialize()?;
    let conn = Builder::address(address.as_str()).build().await?;
    let name = conn.unique_name().map(ToString::to_string);
    let name = name.unwrap_or_default();
    let calls = MessageStream::from(&conn).map(News::Said);
    let listeners = MatchRule::builder()
        .msg_type(Signal)
        .interface(REGISTRY)
        .path("/org/a11y/atspi/registry");
    let listeners = MessageStream::for_match_rule(listeners.build()?, &conn, None).await?;
    let registry = owners(&conn, REGISTRY).await?.map(News::Registry);
    let pages = desk.pages.clone().map(News::Page);
    let news = select(listeners.map(|_| News::Listeners), registry);
    let mut news = select(calls, select(pages, news));
    let mut server = Server {
        conn,
        name,
        desk,
        page: None,
        waiting: Vec::new(),
        is_lost: false,
    };
    server.enter().await?;
    while let Some(news) = news.next().await {
        match news {
            News::Said(message) => server.hear(message?).await?,
            News::Page(page) => server.turn(page).await?,
            News::Listeners => server.count_listeners().await,
            News::Registry(message) => server.look_for_registry(message?).await?,
        }
    }
    Ok(())
}

struct Server {
    conn: Connection,
    /// What this program is called on the bus.
    name: String,
    desk: Desk,
    /// What is there now, as far as it was read out.
    page: Option<Page>,
    /// Who asked before it was.
    waiting: Vec<zbus::Message>,
    /// Whether the registry is gone. The next one does not know this program.
    is_lost: bool,
}

impl Server {
    /// Has the registry show this program to everybody who looks for one.
    async fn enter(&mut self) -> zbus::Result<()> {
        let own = zbus::ObjectPath::try_from(atspi::ROOT)?;
        let own = (self.name.as_str(), own);
        let socket = Some("org.a11y.atspi.Socket");
        self.conn
            .call_method(Some(REGISTRY), atspi::ROOT, socket, "Embed", &(own,))
            .await?;
        self.count_listeners().await;
        Ok(())
    }

    async fn look_for_registry(&mut self, message: zbus::Message) -> zbus::Result<()> {
        let body = message.body();
        let (_, _, owner): (&str, &str, &str) = body.deserialize()?;
        if owner.is_empty() {
            self.is_lost = true;
        } else if std::mem::take(&mut self.is_lost) {
            self.enter().await?;
        }
        Ok(())
    }

    /// Finds out whether anybody wants to hear about news.
    async fn count_listeners(&mut self) {
        let answer = self
            .conn
            .call_method(
                Some(REGISTRY),
                "/org/a11y/atspi/registry",
                Some(REGISTRY),
                "GetRegisteredEvents",
                &(),
            )
            .await;
        let events = answer.and_then(|all| all.body().deserialize::<Vec<(String, String)>>());
        let hears = events.is_ok_and(|events| !events.is_empty());
        self.wake(|reading| reading.hears.store(hears, Ordering::Relaxed));
    }

    /// Has the program write down what is there, if it did not do so already.
    fn wake(&mut self, change: impl FnOnce(&Reading)) {
        let reading = &self.desk.reading;
        let was_on = reading.is_on();
        change(reading);
        if !was_on && reading.is_on() {
            self.page = None;
            self.desk.proxy.send(Message::Listening);
        }
    }

    /// Takes in what is there now, and says what is new about that.
    async fn turn(&mut self, page: Page) -> zbus::Result<()> {
        let changes = page.changes(self.page.as_ref(), &self.name);
        self.page = Some(page);
        for call in std::mem::take(&mut self.waiting) {
            self.answer(&call).await?;
        }
        for change in changes {
            let more = HashMap::<&str, Variant>::new();
            let body = (change.detail, change.one, change.two, change.any, more);
            let (path, interface) = (change.path, change.interface);
            self.conn
                .emit_signal(None::<&str>, path, interface, change.member, &body)
                .await?;
        }
        Ok(())
    }

    /// Takes in a message from anybody.
    async fn hear(&mut self, message: zbus::Message) -> zbus::Result<()> {
        if message.message_type() != MethodCall {
            return Ok(());
        }
        if atspi::is_question(&message) {
            self.wake(|reading| *lock(&reading.asked) = Some(Instant::now()));
            if self.page.is_none() {
                self.waiting.push(message);
                return Ok(());
            }
        }
        self.answer(&message).await
    }

    async fn answer(&self, call: &zbus::Message) -> zbus::Result<()> {
        let header = call.header();
        let answer = match (header.path(), header.interface(), header.member()) {
            (Some(path), Some(interface), Some(member)) => {
                let nothing = Page::default();
                let page = self.page.as_ref().unwrap_or(&nothing);
                let what = (interface.as_str(), member.as_str());
                page.answer(&self.name, path.as_str(), what, &call.body())
            }
            _ => Answer::Unknown,
        };
        let values = match answer {
            Answer::Said(values) => values,
            Answer::Wished(id, wish) => {
                self.desk.proxy.send(Message::Wished(id, wish));
                match header.interface().map(|interface| interface.as_str()) {
                    // This has no answer.
                    Some(PROPERTIES) => Vec::new(),
                    _ => vec![true.into()],
                }
            }
            Answer::Unknown => {
                let name = "org.freedesktop.DBus.Error.UnknownMethod";
                return self.conn.reply_error(&header, name, &"not here").await;
            }
        };
        if values.is_empty() {
            return self.conn.reply(&header, &()).await;
        }
        let body = values
            .into_iter()
            .fold(StructureBuilder::new(), |body, value| {
                body.append_field(value)
            });
        self.conn.reply(&header, &body.build()?).await
    }
}
