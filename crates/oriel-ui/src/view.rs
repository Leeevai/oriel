//! What the open panel can show.

use crate::State;
use oriel_core::settings::Page;
use oriel_draw::Icon;

/// What the open panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum View {
    Page(Page),
    Settings,
}

impl Default for View {
    fn default() -> Self {
        Self::Page(Page::default())
    }
}

impl View {
    /// Everything that can be shown, in the order of the icons.
    pub fn all(state: &State) -> Vec<Self> {
        let settings = &state.settings;
        let shown = settings.panel.pages.iter().filter(|page| match page {
            Page::Home => true,
            Page::Shelf => settings.shelf.enabled,
            Page::Clipboard => settings.clipboard.enabled,
            Page::Stats => settings.stats.enabled,
        });
        let pages = shown.map(|page| Self::Page(*page));
        pages.chain([Self::Settings]).collect()
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Page(Page::Home) => Icon::House,
            Self::Page(Page::Shelf) => Icon::Tray,
            Self::Page(Page::Clipboard) => Icon::CopySimple,
            Self::Page(Page::Stats) => Icon::ChartBar,
            Self::Settings => Icon::GearSix,
        }
    }

    /// Its name for people.
    pub fn name(self) -> &'static str {
        match self {
            Self::Page(page) => page.label(),
            Self::Settings => "Settings",
        }
    }

    /// Where it is among the others.
    pub fn place(self, state: &State) -> usize {
        let all = Self::all(state);
        all.iter().position(|view| *view == self).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Screen;
    use oriel_core::settings::Settings;
    use oriel_draw::Size;

    fn state(change: impl FnOnce(&mut Settings)) -> State {
        let mut settings = Settings::default();
        change(&mut settings);
        let size = Size { w: 800.0, h: 600.0 };
        State::new(
            settings,
            Screen {
                size,
                scale: 1.0,
                notch: None,
            },
        )
    }

    #[test]
    fn pages_follow_the_settings() {
        let state = state(|settings| {
            settings.panel.pages = vec![Page::Stats, Page::Shelf, Page::Home];
            settings.shelf.enabled = false;
        });
        let expected = [
            View::Page(Page::Stats),
            View::Page(Page::Home),
            View::Settings,
        ];
        assert_eq!(View::all(&state), expected);
    }
}
