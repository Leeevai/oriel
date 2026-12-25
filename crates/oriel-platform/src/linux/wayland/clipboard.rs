//! The clipboard of Wayland. Usually only the window that has the keyboard can see
//! it, but there is a protocol for programs that look after it. It exists twice,
//! under an old name and under a new one.

use super::{
    drag::{pipe, read, write},
    front::Front,
    hear,
};
use crate::{
    Clip, MOST_STYLES, Message, Proxy,
    linux::{
        clipboard::{MOST, Order},
        entries, formats,
        mail::Inbox,
        x11,
    },
};
use std::{
    collections::HashMap,
    os::fd::{AsFd, OwnedFd},
    sync::PoisonError,
    time::Duration,
};
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::{self, ExtDataControlOfferV1},
    ext_data_control_source_v1::{self, ExtDataControlSourceV1},
};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_offer_v1::{self, ZwlrDataControlOfferV1},
    zwlr_data_control_source_v1::{self, ZwlrDataControlSourceV1},
};

/// How long another program has to hand over the next part of something.
const PATIENCE: Duration = Duration::from_secs(1);
/// A type that nobody else knows, on everything that is copied here.
const OWN: &str = "application/x-oriel";

enum Manager {
    Old(ZwlrDataControlManagerV1),
    New(ExtDataControlManagerV1),
}

enum Device {
    Old(ZwlrDataControlDeviceV1),
    New(ExtDataControlDeviceV1),
}

/// Something that can be read by whoever wants to.
#[derive(PartialEq)]
enum Offer {
    Old(ZwlrDataControlOfferV1),
    New(ExtDataControlOfferV1),
}

/// Something that others can read here.
#[derive(PartialEq)]
enum Source {
    Old(ZwlrDataControlSourceV1),
    New(ExtDataControlSourceV1),
}

struct Keeper {
    manager: Manager,
    device: Option<Device>,
    /// What is offered, and in which types.
    offers: Vec<(Offer, Vec<String>)>,
    /// Whether something was copied that nobody has looked at yet.
    copied: bool,
    /// What was copied here, while it is on the clipboard.
    ours: Option<(Source, Clip)>,
}

/// Looks after the clipboard until the program ends. `front` is the window that
/// things are copied in.
pub(crate) fn keep(orders: &Inbox<Order>, proxy: &Proxy, front: &Front) -> Result<(), String> {
    let Some((conn, mut queue, mut keeper)) = connect() else {
        // At least programs that use X11 can be heard then.
        return x11::clipboard::keep(orders, proxy);
    };
    let mut watches = false;
    // What programs are called.
    let mut names = HashMap::new();
    loop {
        hear(&conn, &mut queue, &mut keeper)?;
        let order = orders.next();
        let idle = order.is_none();
        match order {
            Some(Order::Watch(on)) => {
                // What is on it already was not copied now.
                (watches, keeper.copied) = (on, false);
            }
            Some(Order::Copy(clip)) => keeper.copy(&queue.handle(), clip),
            Some(Order::Paste(answer)) => {
                answer.send(keeper.text(&conn)).ok();
            }
            Some(Order::End) => return Ok(()),
            None => {}
        }
        if std::mem::take(&mut keeper.copied) && watches {
            let id = front.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if let Some((clip, concealed)) = keeper.read(&conn, formats::best) {
                let name = names.entry(id).or_insert_with_key(|id| {
                    let entry = entries::find(&entries::data_folders(), id);
                    entry.map_or_else(|| id.clone(), |entry| entry.name)
                });
                proxy.send(Message::Clipboard {
                    clip,
                    app: Some(name.clone()).filter(|name| !name.is_empty()),
                    concealed,
                });
            }
        }
        if idle {
            conn.flush().ok();
            orders.wait(queue.as_fd(), None)?;
        }
    }
}

fn connect() -> Option<(Connection, EventQueue<Keeper>, Keeper)> {
    let conn = Connection::connect_to_env().ok()?;
    let (list, mut queue) = registry_queue_init::<Keeper>(&conn).ok()?;
    let handle = queue.handle();
    let seat: WlSeat = list.bind(&handle, 1..=1, ()).ok()?;
    // The first version of the old one does not tell what is merely selected
    // somewhere, which changes all the time.
    let old = list.bind(&handle, 1..=1, ()).map(Manager::Old);
    let new = || list.bind(&handle, 1..=1, ()).map(Manager::New);
    let manager = old.or_else(|_| new()).ok()?;
    let mut keeper = Keeper {
        device: Some(manager.device(&seat, &handle)),
        manager,
        offers: Vec::new(),
        copied: false,
        ours: None,
    };
    queue.roundtrip(&mut keeper).ok()?;
    keeper.copied = false;
    Some((conn, queue, keeper))
}

impl Keeper {
    /// Puts something on the clipboard.
    fn copy(&mut self, queue: &QueueHandle<Self>, clip: Clip) {
        let Some(device) = &self.device else { return };
        let source = self.manager.source(queue);
        for kind in formats::offered(&clip) {
            source.offer(kind);
        }
        source.offer(OWN);
        device.select(&source);
        self.ours = Some((source, clip));
    }

    /// The text on the clipboard.
    fn text(&self, conn: &Connection) -> Option<String> {
        let clip = match &self.ours {
            Some((_, clip)) => clip.clone(),
            None => self.read(conn, formats::best_text)?.0,
        };
        match clip {
            Clip::Text(text) => Some(text.plain),
            Clip::Files(paths) => Some(paths.join("\n")),
            Clip::Image { .. } => None,
        }
    }

    /// Reads the clipboard in the best type, and says whether it is a secret.
    fn read(
        &self,
        conn: &Connection,
        best: fn(&[&str]) -> Option<&'static str>,
    ) -> Option<(Clip, bool)> {
        let (offer, kinds) = self.offers.last()?;
        let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
        let fetch = |kind: &str, most: usize| {
            let (from, to) = pipe()?;
            offer.receive(kind, &to.into());
            conn.flush().ok()?;
            read(from, most, PATIENCE)
        };
        let kind = best(&kinds)?;
        let mut clip = formats::read(kind, fetch(kind, MOST)?)?;
        if let Clip::Text(text) = &mut clip {
            for kind in formats::styles(&kinds) {
                let bytes = fetch(kind, MOST_STYLES).unwrap_or_default();
                text.add_styles(kind, bytes);
            }
        }
        Some((clip, formats::is_secret(&kinds)))
    }

    /// Something else is on the clipboard, or nothing is.
    fn select(&mut self, offer: Option<Offer>) {
        self.offers.retain(|(other, _)| {
            let stays = Some(other) == offer.as_ref();
            if !stays {
                other.destroy();
            }
            stays
        });
        let kinds = self.offers.last().map(|(_, kinds)| kinds);
        self.copied = kinds.is_some_and(|kinds| kinds.iter().all(|kind| kind != OWN));
    }

    /// Something is offered that does not matter.
    fn forget(&mut self, offer: &Offer) {
        self.offers.retain(|(other, _)| other != offer);
        offer.destroy();
    }

    fn add(&mut self, offer: &Offer, kind: String) {
        let mut offers = self.offers.iter_mut();
        if let Some((_, kinds)) = offers.find(|(other, _)| other == offer) {
            kinds.push(kind);
        }
    }

    /// Another program reads what was copied here.
    fn hand_over(&self, source: &Source, kind: &str, to: OwnedFd) {
        if let Some((_, clip)) = self.ours.as_ref().filter(|(ours, _)| ours == source) {
            let bytes = formats::write(clip, kind).unwrap_or_default();
            write(to.into(), bytes.into_owned());
        }
    }

    /// Nobody can read something any more.
    fn end(&mut self, source: &Source) {
        if self.ours.as_ref().is_some_and(|(ours, _)| ours == source) {
            self.ours = None;
        }
        source.destroy();
    }
}

impl Manager {
    fn device(&self, seat: &WlSeat, queue: &QueueHandle<Keeper>) -> Device {
        match self {
            Self::Old(manager) => Device::Old(manager.get_data_device(seat, queue, ())),
            Self::New(manager) => Device::New(manager.get_data_device(seat, queue, ())),
        }
    }

    fn source(&self, queue: &QueueHandle<Keeper>) -> Source {
        match self {
            Self::Old(manager) => Source::Old(manager.create_data_source(queue, ())),
            Self::New(manager) => Source::New(manager.create_data_source(queue, ())),
        }
    }
}

impl Device {
    fn select(&self, source: &Source) {
        match (self, source) {
            (Self::Old(device), Source::Old(source)) => device.set_selection(Some(source)),
            (Self::New(device), Source::New(source)) => device.set_selection(Some(source)),
            _ => unreachable!("both come from one manager"),
        }
    }
}

impl Offer {
    fn receive(&self, kind: &str, to: &OwnedFd) {
        match self {
            Self::Old(offer) => offer.receive(kind.into(), to.as_fd()),
            Self::New(offer) => offer.receive(kind.into(), to.as_fd()),
        }
    }

    fn destroy(&self) {
        match self {
            Self::Old(offer) => offer.destroy(),
            Self::New(offer) => offer.destroy(),
        }
    }
}

impl Source {
    fn offer(&self, kind: &str) {
        match self {
            Self::Old(source) => source.offer(kind.into()),
            Self::New(source) => source.offer(kind.into()),
        }
    }

    fn destroy(&self) {
        match self {
            Self::Old(source) => source.destroy(),
            Self::New(source) => source.destroy(),
        }
    }
}

/// Both protocols say the same.
macro_rules! listen {
    (
        $age:ident, $manager:ty,
        $device:ident $device_type:ty, $offer:ident $offer_type:ty, $source:ident $source_type:ty
    ) => {
        delegate_noop!(Keeper: $manager);

        impl Dispatch<$device_type, ()> for Keeper {
            fn event(
                keeper: &mut Self,
                _: &$device_type,
                event: $device::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                use $device::Event;
                match event {
                    Event::DataOffer { id } => keeper.offers.push((Offer::$age(id), Vec::new())),
                    Event::Selection { id } => keeper.select(id.map(Offer::$age)),
                    Event::PrimarySelection { id: Some(id) } => keeper.forget(&Offer::$age(id)),
                    Event::Finished => keeper.device = None,
                    _ => {}
                }
            }

            event_created_child!(Keeper, $device_type, [
                $device::EVT_DATA_OFFER_OPCODE => ($offer_type, ()),
            ]);
        }

        impl Dispatch<$offer_type, ()> for Keeper {
            fn event(
                keeper: &mut Self,
                offer: &$offer_type,
                event: $offer::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let $offer::Event::Offer { mime_type } = event {
                    keeper.add(&Offer::$age(offer.clone()), mime_type);
                }
            }
        }

        impl Dispatch<$source_type, ()> for Keeper {
            fn event(
                keeper: &mut Self,
                source: &$source_type,
                event: $source::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                let source = Source::$age(source.clone());
                match event {
                    $source::Event::Send { mime_type, fd } => {
                        keeper.hand_over(&source, &mime_type, fd);
                    }
                    $source::Event::Cancelled => keeper.end(&source),
                    _ => {}
                }
            }
        }
    };
}

listen!(
    Old, ZwlrDataControlManagerV1,
    zwlr_data_control_device_v1 ZwlrDataControlDeviceV1,
    zwlr_data_control_offer_v1 ZwlrDataControlOfferV1,
    zwlr_data_control_source_v1 ZwlrDataControlSourceV1
);
listen!(
    New, ExtDataControlManagerV1,
    ext_data_control_device_v1 ExtDataControlDeviceV1,
    ext_data_control_offer_v1 ExtDataControlOfferV1,
    ext_data_control_source_v1 ExtDataControlSourceV1
);

delegate_noop!(Keeper: ignore WlSeat);

impl Dispatch<WlRegistry, GlobalListContents> for Keeper {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
