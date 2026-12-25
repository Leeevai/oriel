//! Files that are dragged onto the panel, and from it to other programs.

use super::{Globals, State, buffers::Buffer};
use crate::{
    Clip, Message,
    linux::{
        desktop::{News, tell},
        dragged, formats,
        mail::doze,
    },
};
use oriel_draw::Point;
use oriel_ui::Event;
use rustix::pipe::{PipeFlags, pipe_with};
use std::{
    fs::File,
    io::{ErrorKind, Read, Write},
    os::fd::AsFd,
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Dispatch, QueueHandle, event_created_child,
    protocol::{
        wl_data_device::{self, WlDataDevice},
        wl_data_device_manager::DndAction,
        wl_data_offer::{self, WlDataOffer},
        wl_data_source::{self, WlDataSource},
        wl_surface::WlSurface,
    },
};

/// How long a program has to say which files it dragged here.
const PATIENCE: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct Dragging {
    pub device: Option<WlDataDevice>,
    /// What programs offer, and in which types.
    offers: Vec<(WlDataOffer, Vec<String>)>,
    /// What is held over the panel, and whether it can be dropped there.
    over: Option<(WlDataOffer, bool)>,
    /// What is dragged from here.
    own: Option<Own>,
}

/// Files that are on their way to another program.
struct Own {
    source: WlDataSource,
    files: Clip,
    /// The picture beside the pointer.
    picture: Option<(WlSurface, Buffer)>,
}

impl Dragging {
    /// Lets the pointer carry files. Says whether that is possible.
    pub fn start(
        &mut self,
        globals: &Globals,
        queue: &QueueHandle<State>,
        from: &WlSurface,
        serial: u32,
        paths: &[String],
        scale: f32,
    ) -> bool {
        let (Some(device), Some(manager)) = (&self.device, &globals.data) else {
            return false;
        };
        let files = Clip::Files(paths.to_vec());
        let source = manager.create_data_source(queue, ());
        for kind in formats::offered(&files) {
            source.offer(kind.into());
        }
        source.set_actions(DndAction::Copy);
        let picture = picture(globals, queue, paths.len(), scale);
        let surface = picture.as_ref().map(|(surface, _)| surface);
        device.start_drag(Some(&source), from, surface, serial);
        if let Some((surface, buffer)) = &picture {
            surface.attach(Some(&buffer.buffer), 0, 0);
            surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
            surface.commit();
        }
        self.own = Some(Own {
            source,
            files,
            picture,
        });
        true
    }

    /// Forgets an offer.
    fn drop_offer(&mut self, offer: &WlDataOffer) {
        self.offers.retain(|(other, _)| other != offer);
        offer.destroy();
    }
}

/// The picture of some files, on a surface of its own.
fn picture(
    globals: &Globals,
    queue: &QueueHandle<State>,
    count: usize,
    scale: f32,
) -> Option<(WlSurface, Buffer)> {
    let scale = scale.ceil();
    let pixels = dragged::picture(count, scale);
    let mut buffer = Buffer::new(globals, queue, pixels.width(), pixels.height())?;
    buffer.pixels().copy_from_slice(pixels.pixels());
    let surface = globals.compositor.create_surface(queue, ());
    surface.set_buffer_scale(scale as i32);
    Some((surface, buffer))
}

impl Drop for Own {
    fn drop(&mut self) {
        self.source.destroy();
        if let Some((surface, _)) = &self.picture {
            surface.destroy();
        }
    }
}

/// Reads what another program writes until it is done.
pub(super) fn read(mut file: File, most: usize, patience: Duration) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut part = vec![0; 64 << 10];
    let mut heard = Instant::now();
    loop {
        match file.read(&mut part) {
            Ok(0) => return Some(bytes),
            Ok(count) => {
                bytes.extend(&part[..count]);
                heard = Instant::now();
                if bytes.len() > most {
                    return None;
                }
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                let left = patience.checked_sub(heard.elapsed())?;
                doze(&[file.as_fd()], Some(left)).ok()?;
            }
            Err(_) => return None,
        }
    }
}

/// Two ends of a pipe. Reading from it does not wait, writing to it does.
pub(super) fn pipe() -> Option<(File, File)> {
    let (from, to) = pipe_with(PipeFlags::CLOEXEC).ok()?;
    let flags = rustix::fs::fcntl_getfl(&from).ok()?;
    rustix::fs::fcntl_setfl(&from, flags | rustix::fs::OFlags::NONBLOCK).ok()?;
    Some((from.into(), to.into()))
}

/// Hands something over to another program, which may take its time.
pub(super) fn write(mut file: File, bytes: Vec<u8>) {
    let work = move || file.write_all(&bytes).ok();
    std::thread::Builder::new()
        .name("handover".into())
        .spawn(work)
        .ok();
}

impl State {
    /// Where files are held on the screen.
    fn files_at(&mut self, x: f64, y: f64) {
        let (left, top) = self.panel.origin();
        let at = Point::new(left + x as f32, top + y as f32);
        if let Some((_, true)) = self.dragging.over {
            tell(&mut self.news, Event::FilesOver(at));
        }
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        conn: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::DataOffer { id } => {
                state.dragging.offers.push((id, Vec::new()));
            }
            wl_data_device::Event::Enter {
                serial,
                surface,
                x,
                y,
                id: Some(offer),
            } => {
                let known = state.dragging.offers.iter().find(|(id, _)| *id == offer);
                let files =
                    known.is_some_and(|(_, kinds)| kinds.iter().any(|kind| kind == formats::FILES));
                // What comes from here is here already.
                let takes = files && state.dragging.own.is_none() && state.is_panel(&surface);
                if takes {
                    offer.accept(serial, Some(formats::FILES.into()));
                    offer.set_actions(DndAction::Copy, DndAction::Copy);
                } else {
                    offer.accept(serial, None);
                }
                // The drag would end if it was forgotten before it leaves.
                state.dragging.over = Some((offer, takes));
                state.files_at(x, y);
            }
            wl_data_device::Event::Motion { x, y, .. } => state.files_at(x, y),
            wl_data_device::Event::Leave => {
                if let Some((offer, takes)) = state.dragging.over.take() {
                    state.dragging.drop_offer(&offer);
                    if takes {
                        tell(&mut state.news, Event::FilesLeft);
                    }
                }
            }
            wl_data_device::Event::Drop => {
                let Some((offer, takes)) = state.dragging.over.take() else {
                    return;
                };
                if !takes {
                    state.dragging.drop_offer(&offer);
                    return;
                }
                let list = pipe().and_then(|(from, to)| {
                    offer.receive(formats::FILES.into(), to.as_fd());
                    drop(to);
                    conn.flush().ok()?;
                    read(from, 16 << 20, PATIENCE)
                });
                let list = String::from_utf8(list.unwrap_or_default());
                let paths = formats::paths(&list.unwrap_or_default());
                if paths.is_empty() {
                    tell(&mut state.news, Event::FilesLeft);
                } else {
                    offer.finish();
                    tell(&mut state.news, Event::FilesDropped(paths));
                }
                state.dragging.drop_offer(&offer);
            }
            // The clipboard has a thread of its own.
            wl_data_device::Event::Selection { id: Some(offer) } => {
                state.dragging.drop_offer(&offer);
            }
            _ => {}
        }
    }

    event_created_child!(State, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);
}

impl Dispatch<WlDataOffer, ()> for State {
    fn event(
        state: &mut Self,
        offer: &WlDataOffer,
        event: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            let mut offers = state.dragging.offers.iter_mut();
            if let Some((_, kinds)) = offers.find(|(other, _)| other == offer) {
                kinds.push(mime_type);
            }
        }
    }
}

impl Dispatch<WlDataSource, ()> for State {
    fn event(
        state: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let own = state.dragging.own.as_ref();
        let Some(own) = own.filter(|own| own.source == *source) else {
            return;
        };
        match event {
            wl_data_source::Event::Send { mime_type, fd } => {
                let bytes = formats::write(&own.files, &mime_type);
                write(fd.into(), bytes.unwrap_or_default().into_owned());
            }
            wl_data_source::Event::DndFinished => {
                if let Clip::Files(files) = &own.files {
                    let taken = Message::Taken(files.clone());
                    state.news.push(News::Message(taken));
                }
                state.dragging.own = None;
            }
            wl_data_source::Event::Cancelled => state.dragging.own = None,
            _ => {}
        }
    }
}
