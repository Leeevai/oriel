//! Shortcuts that work in every application.

use super::layout;
use crate::{Message, Proxy, Request};
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{HotKey, HotKeyParseError},
};
use oriel_core::keys::Chord;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

pub(crate) struct Shortcuts {
    manager: GlobalHotKeyManager,
    registered: Vec<HotKey>,
    /// What each registered shortcut asks for.
    requests: Arc<Mutex<HashMap<u32, Request>>>,
}

impl Shortcuts {
    pub fn new(proxy: Proxy) -> Result<Self, String> {
        let manager = GlobalHotKeyManager::new().map_err(|error| error.to_string())?;
        let requests: Arc<Mutex<HashMap<u32, Request>>> = Arc::default();
        let known = requests.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state != HotKeyState::Pressed {
                return;
            }
            let request = known
                .lock()
                .ok()
                .and_then(|map| map.get(&event.id).cloned());
            if let Some(request) = request {
                proxy.send(Message::Asked(request));
            }
        }));
        Ok(Self {
            manager,
            registered: Vec::new(),
            requests,
        })
    }

    /// Registers these in place of the earlier ones. Returns the keys that could not be.
    pub fn set(&mut self, wanted: &[(Request, String)]) -> Vec<String> {
        self.manager.unregister_all(&self.registered).ok();
        self.registered.clear();
        let (mut map, mut failed) = (HashMap::new(), Vec::new());
        for (request, keys) in wanted {
            if keys.trim().is_empty() {
                continue;
            }
            let registered = hotkey(keys)
                .map_err(|error| error.to_string())
                .and_then(|hotkey| {
                    self.manager
                        .register(hotkey)
                        .map(|()| hotkey)
                        .map_err(|error| error.to_string())
                });
            match registered {
                Ok(hotkey) => {
                    map.insert(hotkey.id(), request.clone());
                    self.registered.push(hotkey);
                }
                Err(error) => {
                    eprintln!("oriel: cannot register the shortcut {keys}: {error}");
                    failed.push(keys.clone());
                }
            }
        }
        if let Ok(mut known) = self.requests.lock() {
            *known = map;
        }
        failed
    }
}

/// The keys as the system registers them: by their place on an American keyboard.
fn hotkey(keys: &str) -> Result<HotKey, HotKeyParseError> {
    let mut chord = match Chord::parse(keys) {
        Some(chord) => chord,
        None => return keys.parse(),
    };
    let mut letters = chord.key.chars();
    if let (Some(letter), None) = (letters.next(), letters.next())
        && let Some(place) = layout::place_of(letter)
    {
        chord.key = place.into();
    }
    chord.to_string().parse()
}

impl Drop for Shortcuts {
    fn drop(&mut self) {
        self.manager.unregister_all(&self.registered).ok();
    }
}
