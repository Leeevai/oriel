//! What someone may mean who types a few letters into the launcher.

use crate::{
    calc, fuzzy,
    kind::{self, Kind},
    region::Region,
    settings::{self, Engine, Page},
    themes::Theme,
    units,
    when::{self, Wanted},
};
use serde::{Deserialize, Serialize};
use std::{cmp::Reverse, collections::HashMap, net::Ipv4Addr};

mod own;

/// An installed application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub name: String,
    /// What the system opens it by, such as its path.
    pub path: String,
}

/// Something to choose.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    /// An application, by its place in the list.
    App(usize),
    /// A page of Oriel.
    Page(Page),
    /// The settings of Oriel, one of their sections by its id, or one setting by its key.
    Settings(&'static str),
    /// A theme to use.
    Theme(&'static Theme),
    /// Hiding Oriel, until somebody opens it again.
    Hide,
    /// Ending Oriel.
    Quit,
    /// The result of a calculation, as it is shown and as it is copied, and what has to be
    /// said about it.
    Result {
        shown: String,
        plain: String,
        note: &'static str,
    },
    /// An amount in another unit.
    Converted { shown: String, plain: String },
    /// A countdown to start.
    Countdown(Wanted),
    /// A bookmark.
    Bookmark { name: String, link: String },
    /// A link that was typed.
    Link(String),
    /// Somebody to write a mail to.
    Mail(String),
    /// A search on a website: its name, what is looked for, and the link.
    Search {
        site: String,
        words: String,
        link: String,
    },
    /// Text to translate.
    Translate(String),
}

/// The most things that are offered for one text.
const MOST: usize = 12;

/// Everything there is to choose from.
pub struct Choice<'a> {
    pub apps: &'a [App],
    pub uses: &'a Uses,
    pub settings: &'a settings::Launcher,
    pub pages: &'a [Page],
    /// The time in milliseconds since 1970.
    pub now: u64,
    /// The same for people, and how they write.
    pub here: when::Here,
}

impl Choice<'_> {
    /// What fits, the best one first.
    pub fn find(&self, text: &str) -> Vec<Hit> {
        let text = text.trim();
        if text.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        if self.settings.calculate {
            hits.extend(results(text, self.here.region));
            hits.extend(converted(text, self.here.region));
        }
        // A keyword before some words searches on the website of a bookmark.
        let marks: Vec<Bookmark> = self.bookmarks().collect();
        if let Some((keyword, words)) = text.split_once(char::is_whitespace) {
            let mark = marks.iter().find(|mark| mark.is_called(keyword));
            hits.extend(mark.and_then(|mark| mark.search(words.trim())));
        }
        let mut translate = None;
        if self.pages.contains(&Page::Translate) {
            translate = words_to_translate(text);
            if translate.is_none() && hits.is_empty() && is_phrase(text) {
                // Nobody said so, but it could be meant.
                translate = Some(text);
            } else {
                hits.extend(translate.take().map(|words| Hit::Translate(words.into())));
            }
        }
        let link = is_link(text).then(|| Hit::Link(with_scheme(text)));
        let (link, file) = match is_file(text) {
            true => (None, link),
            false => (link, None),
        };
        hits.extend(link);
        if kind::is_email(text) {
            hits.push(Hit::Mail(text.trim_start_matches("mailto:").into()));
        }
        hits.extend(self.names(text, &marks));
        let is_converted = hits.iter().any(|hit| matches!(hit, Hit::Converted { .. }));
        // `1 h in min` is no countdown with the name `in min`, but `5 m` can be both.
        let countdown = when::read_exact(text, self.here);
        if let Some(wanted) = countdown.filter(|wanted| !is_converted || wanted.name.is_empty()) {
            hits.push(Hit::Countdown(wanted));
            translate = None;
        }
        hits.truncate(MOST - 2);
        hits.extend(search(self.settings.engine, text));
        hits.extend(file);
        hits.extend(translate.map(|words| Hit::Translate(words.into())));
        hits
    }

    /// Applications, bookmarks, pages and settings with a name like `text`.
    fn names(&self, text: &str, marks: &[Bookmark]) -> Vec<Hit> {
        let mut found: Vec<(i32, Hit)> = Vec::new();
        for (index, app) in self.apps.iter().enumerate() {
            if let Some(score) = fuzzy::score(text, &app.name) {
                let uses = self.uses.score(&app.path, self.now);
                // What is used all the time wins against a name that fits a bit better.
                let bonus = (uses.min(20.0) * 2.0) as i32;
                found.push((score + bonus, Hit::App(index)));
            }
        }
        for mark in marks {
            if let Some(score) = fuzzy::score(text, mark.name) {
                found.push((score, mark.open()));
            }
        }
        for page in self.pages {
            if let Some(score) = fuzzy::score(text, page.label()) {
                // An application with such a name is meant more often.
                found.push((score - 12, Hit::Page(*page)));
            }
        }
        found.extend(own::find(text));
        found.sort_by_key(|(score, _)| Reverse(*score));
        // Letters that are all over a name mean nothing if another one fits well.
        let best = found.first().map_or(0, |(score, _)| *score);
        found.retain(|(score, _)| *score * 3 >= best);
        found.into_iter().map(|(_, hit)| hit).collect()
    }

    /// The applications to show before anything is typed: those that were pinned,
    /// then those that are used most.
    pub fn often(&self, most: usize) -> Vec<usize> {
        let place = |name: &String| {
            let mut apps = self.apps.iter();
            apps.position(|app| app.name.eq_ignore_ascii_case(name))
        };
        let mut chosen: Vec<usize> = self.settings.pinned.iter().filter_map(place).collect();
        let mut used: Vec<(f32, usize)> = (0..self.apps.len())
            .filter(|index| !chosen.contains(index))
            .map(|index| (self.uses.score(&self.apps[index].path, self.now), index))
            .filter(|(score, _)| *score > 0.1)
            .collect();
        used.sort_by(|a, b| b.0.total_cmp(&a.0));
        chosen.extend(used.into_iter().map(|(_, index)| index));
        chosen.truncate(most);
        chosen
    }

    fn bookmarks(&self) -> impl Iterator<Item = Bookmark<'_>> {
        self.settings
            .bookmarks
            .iter()
            .filter_map(|text| Bookmark::read(text))
    }
}

/// A bookmark, as people write it: a name and a link, such as `Mail mail.example.org`.
/// In a link with `%s`, that stands for words to look for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bookmark<'a> {
    pub name: &'a str,
    pub link: &'a str,
}

impl<'a> Bookmark<'a> {
    pub fn read(text: &'a str) -> Option<Self> {
        let text = text.trim();
        let (name, link) = match text.rsplit_once(char::is_whitespace) {
            Some((name, link)) => (name.trim(), link),
            None => (kind::link_parts(text).0, text),
        };
        let real = is_link(link) || link.contains("://");
        (real && !name.is_empty()).then_some(Self { name, link })
    }

    fn is_called(&self, name: &str) -> bool {
        self.name.to_lowercase() == name.to_lowercase()
    }

    fn open(&self) -> Hit {
        // Without words, a search leads to the website itself.
        let link = match self.link.contains("%s") {
            true => {
                let scheme = self.link.find("://").map_or(0, |at| at + 3);
                let end = self.link[scheme..].find('/');
                &self.link[..end.map_or(self.link.len(), |at| scheme + at)]
            }
            false => self.link,
        };
        Hit::Bookmark {
            name: self.name.into(),
            link: with_scheme(link),
        }
    }

    fn search(&self, words: &str) -> Option<Hit> {
        let fits = self.link.contains("%s") && !words.is_empty();
        fits.then(|| Hit::Search {
            site: self.name.into(),
            words: words.into(),
            link: with_scheme(self.link).replace("%s", &encoded(words)),
        })
    }
}

/// What comes after "translate", if somebody writes that.
fn words_to_translate(text: &str) -> Option<&str> {
    let (verb, words) = text.split_once(char::is_whitespace)?;
    verb.eq_ignore_ascii_case("translate")
        .then_some(words.trim())
}

/// Whether it has several words, and not only a name with a number.
fn is_phrase(text: &str) -> bool {
    let words = text.split_whitespace();
    let words = words.filter(|word| word.chars().any(char::is_alphabetic));
    words.count() > 1
}

fn results(text: &str, region: Region) -> impl Iterator<Item = Hit> {
    let answers = calc::answers(text, region).into_iter();
    answers.map(move |answer| Hit::Result {
        shown: region.number(&answer.digits),
        plain: region.plain(&answer.digits),
        note: answer.note,
    })
}

fn converted(text: &str, region: Region) -> Option<Hit> {
    let converted = units::convert(text, region)?;
    let unit = converted.unit;
    let gap = if unit == "°" { "" } else { " " };
    Some(Hit::Converted {
        shown: region.number(&units::show(converted.value)) + gap + unit,
        plain: region.plain(&calc::show(converted.value)),
    })
}

fn search(engine: Engine, words: &str) -> Option<Hit> {
    let link = match engine {
        Engine::Google => "https://www.google.com/search?q=",
        Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
        Engine::Bing => "https://www.bing.com/search?q=",
        Engine::Brave => "https://search.brave.com/search?q=",
        Engine::Ecosia => "https://www.ecosia.org/search?q=",
        Engine::Startpage => "https://www.startpage.com/do/search?q=",
        Engine::Qwant => "https://www.qwant.com/?q=",
        Engine::Kagi => "https://kagi.com/search?q=",
        Engine::Perplexity => "https://www.perplexity.ai/search?q=",
        Engine::Wikipedia => "https://en.wikipedia.org/w/index.php?search=",
        Engine::None => return None,
    };
    Some(Hit::Search {
        site: engine.label().into(),
        words: words.into(),
        link: format!("{link}{}", encoded(words)),
    })
}

/// Whether a browser can open this. A host alone is enough here, as it is in the
/// address bar of a browser.
fn is_link(text: &str) -> bool {
    // No website has a name that ends like this.
    const FILES: &[&str] = &[
        "avi", "bak", "bat", "conf", "cpp", "css", "csv", "dll", "dmg", "doc", "docx", "epub",
        "exe", "gif", "gz", "html", "ini", "iso", "jpeg", "jpg", "js", "json", "jsx", "key",
        "lock", "log", "mkv", "pdf", "php", "plist", "png", "ppt", "pptx", "rar", "rtf", "sql",
        "svg", "swift", "tar", "toml", "ts", "tsx", "txt", "xls", "xlsx", "yaml",
    ];
    let host = host(text);
    let ending = host.rsplit('.').next().unwrap_or_default().to_lowercase();
    if FILES.contains(&&*ending) {
        return false;
    }
    let own = host == "localhost" && text != host || is_address(host);
    let bare = !text.contains(char::is_whitespace) && (kind::is_host(host) || own);
    bare || Kind::of_text(text) == Kind::Link
}

/// Whether this is the name of a file, and hardly ever a website: `main.rs` is, but
/// `www.example.rs` is not.
fn is_file(text: &str) -> bool {
    // These are the endings of websites, too.
    const FILES: [&str; 6] = ["md", "mov", "py", "rs", "sh", "zip"];
    let ending = text
        .split_once('.')
        .map(|(_, ending)| ending.to_lowercase());
    ending.is_some_and(|ending| FILES.contains(&&*ending))
}

/// The name of the computer that a link without a scheme begins with.
fn host(link: &str) -> &str {
    link.split(['/', ':', '?']).next().unwrap_or_default()
}

/// Whether this is the address of a computer, such as `192.168.1.1`.
fn is_address(host: &str) -> bool {
    host.parse::<Ipv4Addr>().is_ok()
}

/// A link that a browser takes. People also write links like `www.example.org`.
pub fn with_scheme(link: &str) -> String {
    let host = host(link);
    // Hardly anything on this computer or in the same house is encrypted, except for what
    // says so with a port such as 8443.
    let is_near = host == "localhost" || host.ends_with(".local") || is_address(host);
    let after = link[host.len()..].split(['/', '?']).next();
    if link.contains("://") {
        link.into()
    } else if is_near && !after.is_some_and(|port| port.ends_with("443")) {
        format!("http://{link}")
    } else {
        format!("https://{link}")
    }
}

/// Writes text the way it has to be in a link.
fn encoded(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            result.push(char::from(byte));
        } else {
            result += &format!("%{byte:02X}");
        }
    }
    result
}

/// How much is left of a use after some time, in days until it is half.
const HALF: f64 = 14.0;
/// What was used less than this is forgotten.
const FORGOTTEN: f32 = 0.02;

/// What was opened with the launcher. What is used often and what was used
/// lately count more.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Uses(HashMap<String, (f32, u64)>);

impl Uses {
    /// Remembers that something was opened now.
    pub fn count(&mut self, path: &str, now: u64) {
        let score = self.score(path, now) + 1.0;
        self.0.insert(path.into(), (score, now));
        let scores: Vec<String> = self.0.keys().cloned().collect();
        for path in scores {
            if self.score(&path, now) < FORGOTTEN {
                self.0.remove(&path);
            }
        }
    }

    /// How much something is used.
    pub fn score(&self, path: &str, now: u64) -> f32 {
        let Some((score, at)) = self.0.get(path) else {
            return 0.0;
        };
        let days = now.saturating_sub(*at) as f64 / 86_400_000.0;
        score * 0.5_f64.powf(days / HALF) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 86_400_000;

    fn apps(names: &[&str]) -> Vec<App> {
        let app = |name: &&str| App {
            name: name.to_string(),
            path: format!("/Applications/{name}.app"),
        };
        names.iter().map(app).collect()
    }

    /// What is found, in words.
    fn found(text: &str, change: impl FnOnce(&mut settings::Launcher, &mut Uses)) -> Vec<String> {
        let apps = apps(&["Calendar", "Calculator", "Safari", "Music", "Terminal"]);
        let mut settings = settings::Launcher::default();
        let mut uses = Uses::default();
        change(&mut settings, &mut uses);
        let choice = Choice {
            apps: &apps,
            uses: &uses,
            settings: &settings,
            pages: &[Page::Home, Page::Timers, Page::Translate],
            now: 100 * DAY,
            here: when::Here::default(),
        };
        let words = |hit: Hit| match hit {
            Hit::App(index) => apps[index].name.clone(),
            Hit::Page(page) => format!("page {}", page.label()),
            Hit::Settings(place) => format!("setting {place}"),
            Hit::Theme(theme) => format!("theme {}", theme.name),
            Hit::Hide | Hit::Quit => format!("{hit:?}"),
            Hit::Result { plain, .. } => format!("= {plain}"),
            Hit::Converted { shown, .. } => format!("= {shown}"),
            Hit::Countdown(wanted) => format!("{:?} {}", wanted.end, wanted.name),
            Hit::Bookmark { link, .. } | Hit::Link(link) => link,
            Hit::Mail(address) => format!("mail to {address}"),
            Hit::Search { site, link, .. } => format!("{site}: {link}"),
            Hit::Translate(text) => format!("translate {text}"),
        };
        choice.find(text).into_iter().map(words).collect()
    }

    fn plain(text: &str) -> Vec<String> {
        found(text, |settings, _| settings.engine = Engine::None)
    }

    #[test]
    fn applications_are_found_by_their_letters() {
        assert_eq!(plain("saf"), ["Safari"]);
        assert_eq!(plain("term"), ["Terminal"]);
        assert_eq!(plain("tim"), ["page Timers"]);
        assert!(plain("  ").is_empty());
        assert!(plain("xyzzy").is_empty());
    }

    #[test]
    fn settings_come_after_applications_with_such_a_name() {
        assert_eq!(plain("closed width")[0], "setting panel.idle_width");
        assert_eq!(plain("theme snow")[0], "theme Snow");
        assert_eq!(plain("quit"), ["Quit"]);
        assert_eq!(plain("cale")[0], "Calendar");
        let apps = apps(&["System Settings"]);
        let choice = Choice {
            apps: &apps,
            uses: &Uses::default(),
            settings: &settings::Launcher::default(),
            pages: &[],
            now: 0,
            here: when::Here::default(),
        };
        let expected = [Hit::App(0), Hit::Settings("")];
        for text in ["sett", "settings"] {
            assert_eq!(choice.find(text)[..2], expected);
        }
    }

    #[test]
    fn what_is_used_often_comes_first() {
        assert_eq!(plain("cal")[..2], ["Calendar", "Calculator"]);
        let found = found("cal", |settings, uses| {
            settings.engine = Engine::None;
            for day in 95..100 {
                uses.count("/Applications/Calculator.app", day * DAY);
            }
        });
        assert_eq!(found, ["Calculator", "Calendar"]);
    }

    #[test]
    fn results_come_before_everything_else() {
        assert_eq!(plain("1,200 * 3"), ["= 3600"]);
        assert_eq!(plain("10 km in mi"), ["= 6.21 mi"]);
        assert_eq!(plain("4 min tea"), ["After(240000) tea"]);
        assert!(plain("iphone 17").is_empty(), "that is no countdown");
        let off = found("2 + 2", |settings, _| {
            settings.engine = Engine::None;
            settings.calculate = false;
        });
        assert!(off.is_empty());
    }

    #[test]
    fn results_are_written_and_copied_as_numbers_are_here() {
        let german = Region::new(false, ",", ".");
        let expected = Hit::Result {
            shown: "1.486,31".into(),
            plain: "1486,31".into(),
            note: "",
        };
        let found: Vec<Hit> = results("1249 + 19%", german).collect();
        assert_eq!(found, [expected]);
        let expected = Hit::Converted {
            shown: "1.609,3 m".into(),
            plain: "1609,344".into(),
        };
        assert_eq!(converted("1 mi in m", german), Some(expected));
    }

    #[test]
    fn a_countdown_is_not_a_conversion() {
        assert_eq!(plain("1 h in min"), ["= 60 min"]);
        assert_eq!(plain("90 min in h"), ["= 1.5 h"]);
        assert_eq!(plain("5 m"), ["= 16.4 ft", "After(300000) "]);
        assert_eq!(plain("timer 5"), ["After(300000) "]);
        assert_eq!(plain("half an hour"), ["After(1800000) "]);
        let until = ["At(0000-01-01T15:00:00) call"];
        assert_eq!(plain("call at 15:00"), until);
        assert_eq!(plain("call at 3pm"), until);
    }

    #[test]
    fn everything_else_can_be_searched() {
        let link = "Google: https://www.google.com/search?q=caf%C3%A9%20%26%20bar";
        let translate = "translate café & bar";
        assert_eq!(found("café & bar", |_, _| ()), [link, translate]);
        let last = found("saf", |_, _| ()).pop().unwrap();
        assert!(last.starts_with("Google"));
        assert_eq!(plain("example.org/a"), ["https://example.org/a"]);
        assert_eq!(plain("example.org"), ["https://example.org"]);
        assert_eq!(plain("localhost:3000"), ["http://localhost:3000"]);
    }

    #[test]
    fn what_is_near_opens_without_encryption() {
        for (text, link) in [
            ("192.168.1.1", "http://192.168.1.1"),
            ("10.0.0.7:8080/admin", "http://10.0.0.7:8080/admin"),
            ("192.168.1.1:8443", "https://192.168.1.1:8443"),
            ("printer.local/443", "http://printer.local/443"),
            ("local.example.org", "https://local.example.org"),
        ] {
            assert_eq!(plain(text), [link], "{text}");
        }
        for text in ["192.168.1", "1.2.3.400", "1.2.3.4.5"] {
            assert!(plain(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn names_of_files_are_no_websites() {
        for name in ["main.rs", "README.md", "install.sh"] {
            let found = found(name, |_, _| ());
            assert!(found[0].starts_with("Google"), "{name}");
            assert_eq!(found[1..], [format!("https://{name}")], "it could be one");
        }
        assert!(plain("photo.png").is_empty() && plain("jquery.min.js").is_empty());
        for site in ["www.example.rs", "example.rs/a", "example.org"] {
            assert_eq!(plain(site), [format!("https://{site}")]);
        }
    }

    #[test]
    fn mails_go_to_addresses() {
        for text in ["someone@example.org", "mailto:someone@example.org"] {
            assert_eq!(plain(text), ["mail to someone@example.org"]);
        }
        assert!(plain("someone@example").is_empty());
    }

    #[test]
    fn words_can_be_translated() {
        assert_eq!(plain("guten Morgen"), ["translate guten Morgen"]);
        assert_eq!(plain("Translate  Hallo")[0], "translate Hallo");
        assert_eq!(plain("translate")[0], "page Translate");
        let countdown = ["After(240000) tea"];
        assert_eq!(plain("tea 4 min"), countdown, "nobody means that");
    }

    #[test]
    fn bookmarks_can_be_opened_or_searched() {
        let marks = |settings: &mut settings::Launcher, _: &mut Uses| {
            settings.engine = Engine::None;
            settings.bookmarks = vec![
                "My mail mail.example.org".into(),
                "wiki https://wiki.example.org/find?q=%s".into(),
                "https://docs.example.org/start".into(),
                "not a link".into(),
            ];
        };
        assert_eq!(found("my m", marks)[0], "https://mail.example.org");
        assert_eq!(found("docs", marks), ["https://docs.example.org/start"]);
        assert_eq!(found("wiki", marks), ["https://wiki.example.org"]);
        let search = "wiki: https://wiki.example.org/find?q=two%20words";
        assert_eq!(found("Wiki two words", marks)[0], search);
    }

    #[test]
    fn pinned_applications_come_before_used_ones() {
        let apps = apps(&["Calendar", "Mail", "Music", "Safari"]);
        let settings = settings::Launcher {
            pinned: vec!["safari".into(), "Gone".into()],
            ..Default::default()
        };
        let mut uses = Uses::default();
        uses.count("/Applications/Mail.app", 50 * DAY);
        for _ in 0..3 {
            uses.count("/Applications/Music.app", 50 * DAY);
        }
        let mut choice = Choice {
            apps: &apps,
            uses: &uses,
            settings: &settings,
            pages: &[],
            now: 50 * DAY,
            here: when::Here::default(),
        };
        assert_eq!(choice.often(8), [3, 2, 1]);
        assert_eq!(choice.often(2), [3, 2]);
        // After a long time, only the pinned one is left.
        choice.now = 300 * DAY;
        assert_eq!(choice.often(8), [3]);
    }

    #[test]
    fn old_uses_are_forgotten() {
        let mut uses = Uses::default();
        uses.count("old", 0);
        uses.count("new", 14 * DAY);
        assert!((uses.score("old", 14 * DAY) - 0.5).abs() < 1e-3);
        uses.count("new", 200 * DAY);
        assert_eq!(uses.0.len(), 1);
        let text = serde_json::to_string(&uses).unwrap();
        assert_eq!(serde_json::from_str::<Uses>(&text).unwrap(), uses);
    }
}
