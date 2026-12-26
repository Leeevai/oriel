//! Asking GitHub which version is the newest, for whoever wants to know.
//!
//! The question is the same for everybody, and says nothing about who asks. Nothing is
//! downloaded.

use crate::{disk::Disk, web};
use oriel_core::versions::{self, Lost};
use oriel_platform::{Message, Proxy};
use std::{fs, path::PathBuf};

/// Where GitHub leads to the newest release.
const NEWEST: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
/// How long an answer is good for, in milliseconds.
const GOOD: u64 = 24 * 60 * 60 * 1000;
/// How soon to try again when nobody could be reached, in milliseconds.
const RETRY: u64 = 60 * 60 * 1000;
/// A computer that has just started has enough to do, for so many milliseconds. Whoever
/// tries the switch may switch it off again at once.
const SETTLE: u64 = 60_000;
const SWITCHED: u64 = 1000;

/// When to ask, and when that was done last.
pub struct Updates {
    /// Where the last answer is kept, so that another start does not ask again.
    file: PathBuf,
    disk: Disk,
    /// The version in that file at the start.
    known: Option<String>,
    /// Whether it is asked every day. Before the start, nobody has said.
    daily: Option<bool>,
    /// When to ask next, in milliseconds since 1970.
    due: Option<u64>,
    /// When there was an answer last.
    answered: Option<u64>,
    is_waiting: bool,
}

impl Updates {
    pub fn new(file: PathBuf, disk: &Disk) -> Self {
        Self {
            file,
            disk: disk.clone(),
            known: None,
            daily: None,
            due: None,
            answered: None,
            is_waiting: false,
        }
    }

    /// Follows the setting. Returns whether that is different now.
    pub fn want(&mut self, daily: bool, unix: u64) -> bool {
        let before = self.daily.replace(daily);
        if before == Some(daily) {
            return false;
        }
        if !daily {
            self.due = None;
            self.is_waiting = false;
            self.known = None;
            let file = self.file.clone();
            self.disk.later(move || {
                fs::remove_file(file).ok();
            });
            return before.is_some();
        }
        if before.is_none() {
            (self.answered, self.known) = self.kept().unzip();
        }
        let first = unix + if before.is_none() { SETTLE } else { SWITCHED };
        // The clock may have been wrong at the time.
        let next = self.answered.map(|then| then.min(unix) + GOOD);
        self.due = Some(next.unwrap_or_default().max(first));
        true
    }

    /// The version that was the newest before the start, if it is asked every day.
    pub fn known(&self) -> Option<String> {
        self.known.clone()
    }

    /// The last answer in the file: when it came, and the version.
    fn kept(&self) -> Option<(u64, String)> {
        let text = fs::read_to_string(&self.file).ok()?;
        let (answered, newest) = text.trim().split_once(' ')?;
        Some((answered.parse().ok()?, newest.to_owned()))
    }

    /// When to ask next.
    pub fn due(&self) -> Option<u64> {
        self.due
    }

    /// Asks on another thread, unless there is a question already.
    pub fn ask(&mut self, proxy: Proxy) {
        if self.begin() {
            let ask = move || proxy.send(Message::Newest(newest()));
            let thread = std::thread::Builder::new().name("versions".into());
            self.is_waiting = thread.spawn(ask).is_ok();
        }
    }

    /// Begins to wait for an answer. Returns whether somebody has to ask for it.
    pub fn begin(&mut self) -> bool {
        self.due = None;
        !std::mem::replace(&mut self.is_waiting, true)
    }

    /// Takes in what came of it. Returns whether anybody still wants to know.
    pub fn heard(&mut self, newest: &Result<String, Lost>, unix: u64) -> bool {
        if !std::mem::take(&mut self.is_waiting) {
            return false;
        }
        let reached = !matches!(newest, Err(Lost::Unreached(_)));
        if reached {
            self.answered = Some(unix);
        }
        if self.daily == Some(true) {
            self.due = Some(unix + if reached { GOOD } else { RETRY });
            if let Ok(newest) = newest {
                let text = format!("{unix} {newest}\n");
                self.disk.write(&self.file, text, || {});
            }
        }
        true
    }
}

/// What brings this Oriel up to date in a terminal. Packages have their own ways, and
/// so has everything on Windows.
pub fn command() -> Option<&'static str> {
    const INSTALLER: &str =
        "curl -fsSL https://raw.githubusercontent.com/Leeevai/oriel/main/packaging/install.sh | sh";
    let replaces = if cfg!(target_os = "macos") {
        true
    } else if cfg!(target_os = "linux") {
        // It only puts something there.
        let home = std::env::home_dir().map(|home| home.join(".local/bin/oriel"));
        oriel_platform::program().is_ok_and(|program| Some(program) == home)
    } else {
        false
    };
    replaces.then_some(INSTALLER)
}

/// Asks GitHub. It answers with a link to the release, and that is all that is read.
fn newest() -> Result<String, Lost> {
    let options = web::option("url", NEWEST) + "head\nuser-agent = \"Oriel\"\n";
    let said = web::curl(&options).map_err(Lost::Unreached)?;
    read(&String::from_utf8_lossy(&said))
}

/// The version in the headers of the answer.
fn read(said: &str) -> Result<String, Lost> {
    let mut lines = said.lines().filter_map(|line| line.split_once(':'));
    let link = lines.find(|(name, _)| name.eq_ignore_ascii_case("location"));
    let version = link.and_then(|(_, link)| versions::of_release(link));
    version.ok_or(Lost::Unclear)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: u64 = 1_800_000_000_000;

    fn file(name: &str) -> PathBuf {
        let name = format!("oriel-updates-{}-{name}", std::process::id());
        std::env::temp_dir().join(name).join("newest")
    }

    #[test]
    fn only_the_link_in_the_answer_is_read() {
        let said = "HTTP/2 302 \r\ndate: today\r\nlocation: \
                    https://github.com/Leeevai/oriel/releases/tag/v0.4.1\r\nserver: x\r\n\r\n";
        assert_eq!(read(said), Ok("0.4.1".into()));
        assert_eq!(
            read("HTTP/2 429 \r\nretry-after: 9\r\n"),
            Err(Lost::Unclear)
        );
        assert_eq!(read(""), Err(Lost::Unclear));
    }

    #[test]
    fn it_asks_once_a_day_and_not_again_after_a_start() {
        let file = file("daily");
        let mut updates = Updates::new(file.clone(), &Disk::at_once());
        assert!(updates.want(true, NOON));
        assert!(!updates.want(true, NOON), "nothing is new");
        assert_eq!(updates.due(), Some(NOON + SETTLE), "it was never asked");
        assert!(
            updates.begin() && !updates.begin(),
            "one question is enough"
        );
        assert_eq!(updates.due(), None, "until there is an answer");
        assert!(updates.heard(&Ok("9.0.0".into()), NOON));
        assert_eq!(updates.due(), Some(NOON + GOOD));

        let mut again = Updates::new(file.clone(), &Disk::at_once());
        assert!(again.want(true, NOON + 5));
        assert_eq!(again.due(), Some(NOON + GOOD));
        assert_eq!(again.known().as_deref(), Some("9.0.0"));
        let mut late = Updates::new(file.clone(), &Disk::at_once());
        late.want(true, NOON + 3 * GOOD);
        assert_eq!(late.due(), Some(NOON + 3 * GOOD + SETTLE));
        let mut wrong = Updates::new(file.clone(), &Disk::at_once());
        wrong.want(true, NOON - 9 * GOOD);
        assert_eq!(wrong.due(), Some(NOON - 8 * GOOD), "the clock was put back");
        fs::remove_dir_all(file.parent().unwrap()).ok();
    }

    #[test]
    fn only_without_a_connection_it_tries_again_sooner() {
        let file = file("lost");
        let mut updates = Updates::new(file.clone(), &Disk::at_once());
        updates.want(true, NOON);
        updates.begin();
        updates.heard(&Err(Lost::Unreached("no network".into())), NOON);
        assert_eq!(updates.due(), Some(NOON + RETRY));
        updates.begin();
        updates.heard(&Err(Lost::Unclear), NOON);
        assert_eq!(updates.due(), Some(NOON + GOOD), "GitHub was asked");
        assert!(!file.exists());
    }

    #[test]
    fn switched_off_it_forgets_and_waits_for_nothing() {
        let file = file("off");
        let mut updates = Updates::new(file.clone(), &Disk::at_once());
        assert!(!updates.want(false, NOON), "it is off at first");
        updates.begin();
        assert!(updates.heard(&Ok("9.0.0".into()), NOON), "somebody clicked");
        assert_eq!(updates.due(), None);
        assert!(!file.exists());

        updates.want(true, NOON + 5);
        assert_eq!(updates.due(), Some(NOON + GOOD), "it was asked today");
        updates.begin();
        updates.heard(&Ok("9.0.0".into()), NOON + 6);
        assert!(file.exists());
        updates.begin();
        assert!(updates.want(false, NOON + 7));
        assert_eq!(updates.due(), None);
        assert!(!file.exists());
        assert!(!updates.heard(&Ok("9.0.0".into()), NOON + 8), "too late");
        fs::remove_dir_all(file.parent().unwrap()).ok();
    }
}
