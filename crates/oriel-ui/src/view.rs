//! What the open panel can show.

use crate::State;
use oriel_core::settings::Page;
use oriel_draw::Icon;

/// What the open panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum View {
    Page(Page),
    Settings,
    /// Says hello after the first start. No icon leads there.
    Welcome,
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
        let is_on = |page: &Page| match page {
            Page::Home => true,
            Page::Shelf => settings.shelf.enabled,
            Page::Clipboard => settings.clipboard.enabled,
            Page::Launcher => settings.launcher.enabled,
            Page::Calendar => settings.calendar.enabled,
            Page::Notes => settings.notes.enabled,
            Page::Stats => settings.stats.enabled,
            Page::Timers => settings.timers.enabled,
            Page::Counters => settings.counters.enabled,
            Page::Translate => settings.translate.enabled,
            Page::Mirror => settings.mirror.enabled,
        };
        let (pages, pinned) = (&settings.panel.pages, &settings.panel.pinned);
        let first = pinned.iter().filter(|page| pages.contains(page));
        let others = pages.iter().filter(|page| !pinned.contains(page));
        let shown = first.chain(others).filter(|page| is_on(page));
        let views = shown.map(|page| Self::Page(*page));
        views.chain([Self::Settings]).collect()
    }

    /// Whether it is a page that somebody pinned.
    pub fn is_pinned(self, state: &State) -> bool {
        matches!(self, Self::Page(page) if state.settings.panel.pinned.contains(&page))
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Page(Page::Home) => Icon::House,
            Self::Page(Page::Shelf) => Icon::Tray,
            Self::Page(Page::Clipboard) => Icon::Clipboard,
            Self::Page(Page::Launcher) => Icon::RocketLaunch,
            Self::Page(Page::Calendar) => Icon::CalendarBlank,
            Self::Page(Page::Notes) => Icon::Notepad,
            Self::Page(Page::Stats) => Icon::ChartBar,
            Self::Page(Page::Timers) => Icon::Timer,
            Self::Page(Page::Counters) => Icon::Target,
            Self::Page(Page::Translate) => Icon::Translate,
            Self::Page(Page::Mirror) => Icon::Webcam,
            Self::Settings => Icon::GearSix,
            Self::Welcome => Icon::Sparkle,
        }
    }

    /// Whether something on it waits for the person.
    pub fn calls(self, state: &State) -> bool {
        let mut countdowns = state.timers.countdowns.iter();
        self == Self::Page(Page::Timers) && countdowns.any(|countdown| countdown.over)
    }

    /// Its name for people.
    pub fn name(self) -> &'static str {
        match self {
            Self::Page(page) => page.label(),
            Self::Settings => "Settings",
            Self::Welcome => "Welcome",
        }
    }

    /// Where it is among the others.
    pub fn place(self, state: &State) -> usize {
        let all = Self::all(state);
        all.iter().position(|view| *view == self).unwrap_or(0)
    }

    /// The one that is `step` further. At the ends, there is none or it goes round.
    pub fn neighbour(self, state: &State, step: isize, round: bool) -> Option<Self> {
        let all = Self::all(state);
        let to = self.place(state) as isize + step;
        let to = if round {
            to.rem_euclid(all.len() as isize)
        } else {
            to
        };
        usize::try_from(to).ok().and_then(|to| all.get(to).copied())
    }

    /// The page that comes first.
    pub fn first(state: &State) -> Self {
        Self::all(state)[0]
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

    #[test]
    fn pinned_pages_come_first() {
        let state = state(|settings| {
            settings.panel.pages = vec![Page::Home, Page::Shelf, Page::Notes, Page::Stats];
            // The timers have no icon, so there is nothing to pin.
            settings.panel.pinned = vec![Page::Stats, Page::Timers, Page::Shelf];
        });
        let expected = [Page::Stats, Page::Shelf, Page::Home, Page::Notes].map(View::Page);
        assert_eq!(View::all(&state)[..4], expected);
        assert_eq!(View::first(&state), expected[0]);
        let pinned = expected.map(|view| view.is_pinned(&state));
        assert_eq!(pinned, [true, true, false, false]);
        assert!(!View::Settings.is_pinned(&state));
    }

    #[test]
    fn neighbours_end_or_go_round() {
        let state = state(|settings| settings.panel.pages = vec![Page::Home, Page::Stats]);
        let home = View::Page(Page::Home);
        assert_eq!(
            home.neighbour(&state, 1, false),
            Some(View::Page(Page::Stats))
        );
        assert_eq!(home.neighbour(&state, -1, false), None);
        assert_eq!(home.neighbour(&state, -1, true), Some(View::Settings));
        assert_eq!(View::Settings.neighbour(&state, 1, false), None);
        assert_eq!(View::Settings.neighbour(&state, 1, true), Some(home));
    }
}
