//! What programs on Linux tell each other over D-Bus: what plays, that the
//! computer sleeps, how things should look. A thread of its own listens to that.

mod atspi;
mod media;
mod portal;
mod reader;
mod session;
mod tray;

use super::files;
use crate::{Proxy, Request};
pub(crate) use atspi::Page;
use media::Players;
use oriel_core::{keys::Chord, media::MediaCommand};
use reader::{Desk, Reading};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tray::Tray;
use zbus::Connection;
use zruntime::{Shared, Task, mpmc};

/// Something to do on the bus.
pub(crate) enum Order {
    WatchMedia {
        on: bool,
        trace: bool,
    },
    Media(MediaCommand),
    /// Brings the player to the front that has this identifier.
    Raise(String),
    /// Shows a file in the file manager.
    Reveal(String),
    /// Shows the icon in the tray, or takes it away.
    Tray(bool),
    /// Registers shortcuts with the desktop.
    Shortcuts(Vec<(Request, Chord)>),
}

/// How the desktop is set up, as far as it says so.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Taste {
    pub twelve_hours: Option<bool>,
    pub reduce_motion: bool,
    pub more_contrast: bool,
    /// Whether things are dark on light.
    pub light: bool,
}

pub(crate) struct Bus {
    orders: mpmc::Sender<Order>,
    taste: Arc<Mutex<Taste>>,
    /// Whether screen readers want to know what is there, and where that goes.
    reading: Arc<Reading>,
    pages: mpmc::Sender<Page>,
}

impl Bus {
    pub fn new(proxy: Proxy) -> Self {
        let (orders, inbox) = mpmc::unbounded();
        let taste = Arc::new(Mutex::new(Taste::default()));
        let (pages, read) = mpmc::unbounded();
        let desk = Desk {
            proxy,
            reading: Arc::default(),
            pages: read,
        };
        let (known, reading) = (taste.clone(), desk.reading.clone());
        let work = move || {
            if let Err(error) = zruntime::block_on(work(&inbox, &known, &desk)) {
                eprintln!("oriel: cannot talk to other programs: {error}");
            }
        };
        let thread = std::thread::Builder::new().name("bus".into());
        thread.spawn(work).ok();
        Self {
            orders,
            taste,
            reading,
            pages,
        }
    }

    pub fn send(&self, order: Order) {
        self.orders.try_send(order).ok();
    }

    pub fn taste(&self) -> Taste {
        *lock(&self.taste)
    }

    /// Whether a screen reader listens.
    pub fn is_read(&self) -> bool {
        self.reading.is_on()
    }

    /// Has screen readers find this in the window.
    pub fn read_out(&self, page: Page) {
        self.pages.try_send(page).ok();
    }
}

/// What two threads share. Nothing that could panic happens while it is locked.
fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A task that ends when it is dropped.
type Watch = Task<(), Shared>;

/// Runs a task that listens to something, and says so if that does not work.
fn listen(work: impl Future<Output = zbus::Result<()>> + Send + 'static) -> Watch {
    zruntime::spawn(async move {
        if let Err(error) = work.await {
            eprintln!("oriel: cannot listen on the bus: {error}");
        }
    })
}

/// Does what is asked for, until nobody asks any more.
async fn work(
    orders: &mpmc::Receiver<Order>,
    taste: &Arc<Mutex<Taste>>,
    desk: &Desk,
) -> zbus::Result<()> {
    let proxy = &desk.proxy;
    let conn = Connection::session().await?;
    let players = Players::new(conn.clone());
    let mut plays: Option<Watch> = None;
    let mut keys: Option<Watch> = None;
    let mut icon = Tray::new(proxy.clone(), taste.clone());
    let _session = [
        listen(session::watch(conn.clone(), proxy.clone())),
        listen(portal::watch_taste(conn.clone(), taste.clone())),
        listen(reader::watch(conn.clone(), desk.clone())),
    ];
    while let Ok(order) = orders.recv().await {
        match order {
            Order::WatchMedia { on: false, .. } => plays = None,
            Order::WatchMedia { on: true, trace } => {
                if plays.is_none() {
                    let watch = players.clone().watch(proxy.clone(), trace);
                    plays = Some(listen(watch));
                }
            }
            Order::Media(command) => players.tell(command).await,
            Order::Raise(id) => players.raise(&id).await,
            Order::Reveal(path) => reveal(&conn, &path).await,
            Order::Tray(on) => icon.show(on).await,
            Order::Shortcuts(wanted) => {
                // Letting go of the session lets go of the shortcuts in it.
                drop(keys.take());
                if !wanted.is_empty() {
                    let watch = portal::shortcuts(conn.clone(), proxy.clone(), wanted);
                    keys = Some(listen(watch));
                }
            }
        }
    }
    Ok(())
}

/// Whether somebody on the bus has this name.
async fn has_owner(conn: &Connection, name: &str) -> zbus::Result<bool> {
    let (bus, path) = ("org.freedesktop.DBus", "/org/freedesktop/DBus");
    let there = conn
        .call_method(Some(bus), path, Some(bus), "NameHasOwner", &name)
        .await?;
    there.body().deserialize()
}

/// Shows a file in the file manager, or at least the folder it is in.
async fn reveal(conn: &Connection, path: &str) {
    const NAME: &str = "org.freedesktop.FileManager1";
    let uris = [super::formats::uri(path)];
    let shown = conn
        .call_method(
            Some(NAME),
            "/org/freedesktop/FileManager1",
            Some(NAME),
            "ShowItems",
            &(&uris[..], ""),
        )
        .await;
    if shown.is_err()
        && let Some(folder) = std::path::Path::new(path).parent()
    {
        files::open(&folder.to_string_lossy(), None);
    }
}
