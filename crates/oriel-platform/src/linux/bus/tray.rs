//! The icon in the tray.

use super::{Taste, lock};
use crate::{Message, Proxy, Request, menu};
use ksni::{
    Handle, Icon, ToolTip, TrayMethods,
    menu::{MenuItem, StandardItem},
};
use oriel_draw::Color;
use std::sync::{Arc, Mutex};

pub(crate) struct Tray {
    proxy: Proxy,
    taste: Arc<Mutex<Taste>>,
    /// The icon, while it is there.
    shown: Option<Handle<Item>>,
}

impl Tray {
    pub fn new(proxy: Proxy, taste: Arc<Mutex<Taste>>) -> Self {
        Self {
            proxy,
            taste,
            shown: None,
        }
    }

    /// Shows the icon, or takes it away.
    pub async fn show(&mut self, on: bool) {
        if on == self.shown.is_some() {
            return;
        }
        if let Some(handle) = self.shown.take() {
            handle.shutdown().await;
            return;
        }
        let item = Item {
            proxy: self.proxy.clone(),
            taste: self.taste.clone(),
        };
        // The tray may start later than this program.
        match item.assume_sni_available(true).spawn().await {
            Ok(handle) => self.shown = Some(handle),
            Err(error) => eprintln!("oriel: cannot show an icon in the tray: {error}"),
        }
    }
}

struct Item {
    proxy: Proxy,
    taste: Arc<Mutex<Taste>>,
}

impl Item {
    fn ask(&self, request: Request) {
        self.proxy.send(Message::Asked(request));
    }
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        crate::linux::ID.into()
    }

    fn title(&self) -> String {
        "Oriel".into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        // Only this desktop has light bars when everything else is light.
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let light = desktop.contains("KDE") && lock(&self.taste).light;
        let color = if light { Color::BLACK } else { Color::WHITE };
        let color = color.faded(0.9);
        [22.0, 32.0, 48.0].map(|side| icon(side, color)).into()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "Oriel".into(),
            ..ToolTip::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        self.ask(Request::Toggle);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let items = menu::ITEMS.iter().enumerate();
        let items = items.map(|(place, label)| match label {
            Some(label) => MenuItem::Standard(StandardItem {
                label: (*label).into(),
                activate: Box::new(move |item: &mut Self, _| {
                    if let Some(request) = menu::request(place) {
                        item.ask(request);
                    }
                }),
                ..StandardItem::default()
            }),
            None => MenuItem::Separator,
        });
        items.collect()
    }
}

/// The icon in the way that trays want to have it.
fn icon(side: f32, color: Color) -> Icon {
    let pixels = menu::icon(side / 18.0, color);
    let bytes = pixels.pixels().iter().flat_map(|&pixel| {
        // The colors are not multiplied by how solid the pixel is.
        let [alpha, colors @ ..] = pixel.to_be_bytes();
        let full = |color: u8| {
            let color = u32::from(color) * 255 / u32::from(alpha.max(1));
            color.min(255) as u8
        };
        let [red, green, blue] = colors.map(full);
        [alpha, red, green, blue]
    });
    Icon {
        width: pixels.width() as i32,
        height: pixels.height() as i32,
        data: bytes.collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_not_darker_where_the_icon_is_thin() {
        let icon = icon(22.0, Color::WHITE.faded(0.5));
        assert_eq!(
            (icon.width, icon.height, icon.data.len()),
            (22, 22, 22 * 22 * 4)
        );
        for pixel in icon.data.chunks(4).filter(|pixel| pixel[0] > 8) {
            assert!(pixel[1] >= 0xF0, "{pixel:?}");
        }
    }
}
