//! Calendars that links lead to.
//!
//! Such a link is a secret: whoever has it can read the calendar. So it is only
//! shown to `curl`, which fetches it, and never written down or put where other
//! programs could see it.

use crate::files;
use chrono::NaiveDate;
use oriel_core::calendar::{self, Event};
use oriel_platform::{Folders, Message, Proxy, offset_at};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    io::Write as _,
    ops::Range,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::UNIX_EPOCH,
};

/// The largest calendar that is read, in bytes.
const LARGEST: u64 = 20_000_000;
/// How long to wait for somebody who is still typing a link, in milliseconds.
const SETTLE: u64 = 1500;
/// How soon to try again when something could not be read, in milliseconds. Every
/// time after that, it takes twice as long.
const RETRY: u64 = 60_000;
/// For this long, what was read last is as good as new, in milliseconds. A computer
/// without a connection is nothing to talk about.
const GOOD: u64 = 24 * 60 * 60 * 1000;

/// The links, and how reading them went.
pub struct Feeds {
    /// Where the last answers are kept.
    folder: PathBuf,
    links: Vec<String>,
    /// When to read them, in milliseconds since 1970.
    due: Option<u64>,
    /// Those that have not answered yet.
    waiting: HashSet<String>,
    /// When each was last read.
    good: HashMap<String, u64>,
    /// Why some could not be read the last time.
    errors: HashMap<String, String>,
    /// How many times in a row something could not be read.
    failures: u32,
}

impl Feeds {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            links: Vec::new(),
            due: None,
            waiting: HashSet::new(),
            good: HashMap::new(),
            errors: HashMap::new(),
            failures: 0,
        }
    }

    /// Follows the settings. Returns whether there are other links now.
    pub fn want(&mut self, links: &[String], unix: u64) -> bool {
        if self.links == links {
            return false;
        }
        self.links = links.to_vec();
        self.due = (!links.is_empty()).then_some(unix + SETTLE);
        self.waiting.clear();
        self.good.retain(|link, _| links.contains(link));
        self.errors.retain(|link, _| links.contains(link));
        self.failures = 0;
        if links.is_empty() {
            tidy(&self.folder, links);
        }
        true
    }

    pub fn has(&self, link: &str) -> bool {
        self.links.iter().any(|known| known == link)
    }

    /// When they have to be read next.
    pub fn due(&self) -> Option<u64> {
        self.due
    }

    /// Has them read soon if that was not done for a while, because somebody looks.
    pub fn refresh(&mut self, unix: u64) {
        let is_old = |link: &String| {
            let read = self.good.get(link);
            read.is_none_or(|read| read + 2 * RETRY < unix)
        };
        if self.waiting.is_empty() && self.links.iter().any(is_old) {
            self.due = Some(self.due.map_or(unix, |due| due.min(unix)));
        }
    }

    /// Has all of them read again, because what was made of them is not right any more.
    pub fn read_again(&mut self, unix: u64) {
        self.good.clear();
        self.due = (!self.links.is_empty()).then_some(unix);
    }

    /// Reads them on another thread, if it is time to.
    pub fn read(&mut self, unix: u64, days: &Range<NaiveDate>, proxy: Proxy) {
        if self.due.take_if(|due| *due <= unix).is_none() {
            return;
        }
        let (links, folder, days) = (self.links.clone(), self.folder.clone(), days.clone());
        // What was read before is there at once.
        let known: HashSet<String> = self.good.keys().cloned().collect();
        self.waiting = links.iter().cloned().collect();
        let work = move || {
            tidy(&folder, &links);
            for link in links.iter().filter(|link| !known.contains(*link)) {
                if let Some((kept, events)) = remember(&folder, link, &days) {
                    let (link, events, kept) = (link.clone(), Ok(events), Some(kept));
                    proxy.send(Message::Feed { link, events, kept });
                }
            }
            for link in links {
                let events = answer(&folder, &link, &days);
                let kept = None;
                proxy.send(Message::Feed { link, events, kept });
            }
        };
        std::thread::Builder::new()
            .name("calendars".into())
            .spawn(work)
            .ok();
    }

    /// Takes in how reading a link went. `refresh` is the usual time until the next.
    pub fn heard(&mut self, link: &str, kept: Option<u64>, error: Option<&str>, times: Times) {
        if let Some(kept) = kept {
            self.good.entry(link.to_owned()).or_insert(kept);
            return;
        }
        if !self.waiting.remove(link) {
            return;
        }
        match error {
            Some(error) => {
                self.errors.insert(link.to_owned(), error.to_owned());
            }
            None => {
                self.errors.remove(link);
                self.good.insert(link.to_owned(), times.now);
            }
        }
        if self.waiting.is_empty() {
            let wait = if self.errors.is_empty() {
                self.failures = 0;
                times.refresh
            } else {
                self.failures += 1;
                let doubled = RETRY << (self.failures - 1).min(10);
                doubled.min(times.refresh)
            };
            self.due = Some(times.now + wait);
        }
    }

    /// The links that could not be read for a while, and why, in the order in which
    /// they were given.
    pub fn lost(&self, unix: u64) -> Vec<(String, String)> {
        let lost = self.links.iter().filter_map(|link| {
            let error = self.errors.get(link)?;
            let is_good = self.good.get(link).is_some_and(|read| read + GOOD > unix);
            (!is_good).then(|| (link.clone(), error.clone()))
        });
        lost.collect()
    }
}

/// The time, and how long until links are read again, both in milliseconds.
#[derive(Clone, Copy)]
pub struct Times {
    pub now: u64,
    pub refresh: u64,
}

/// Where the last answer of a link is kept. Its name says nothing about the link.
fn place(folder: &Path, link: &str) -> PathBuf {
    folder.join(format!("{:016x}.ics", files::digest(link.as_bytes())))
}

/// Removes the answers of links that are gone.
fn tidy(folder: &Path, links: &[String]) {
    let wanted: HashSet<PathBuf> = links.iter().map(|link| place(folder, link)).collect();
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        if !wanted.contains(&file.path()) {
            fs::remove_file(file.path()).ok();
        }
    }
}

/// What a link said the last time, and when that was.
fn remember(folder: &Path, link: &str, days: &Range<NaiveDate>) -> Option<(u64, Vec<Event>)> {
    let path = place(folder, link);
    let changed = fs::metadata(&path).ok()?.modified().ok()?;
    let since = changed.duration_since(UNIX_EPOCH).ok()?;
    Some((since.as_millis() as u64, read_file(&path, days).ok()?))
}

/// What a link says now.
fn answer(folder: &Path, link: &str, days: &Range<NaiveDate>) -> Result<Vec<Event>, String> {
    let address = match find(link)? {
        Source::File(path) => return read_file(&path, days),
        Source::Web(address) => address,
    };
    files::make_folder(folder).map_err(|error| error.to_string())?;
    let kept = place(folder, link);
    let fresh = kept.with_extension("new");
    let result = fetch(&address, &fresh)
        .and_then(|()| read_file(&fresh, days))
        .and_then(|events| {
            fs::rename(&fresh, &kept).map_err(|error| error.to_string())?;
            Ok(events)
        });
    fs::remove_file(&fresh).ok();
    result
}

#[derive(Debug, PartialEq)]
enum Source {
    Web(String),
    File(PathBuf),
}

/// What a link means. Calendar applications have a scheme of their own for them.
fn find(link: &str) -> Result<Source, String> {
    let link = link.trim();
    if link.chars().any(char::is_control) {
        return Err("The link has signs that no link can have".into());
    }
    let (scheme, rest) = link.split_once("://").unwrap_or(("", link));
    match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" => Ok(Source::Web(link.to_owned())),
        "webcal" | "webcals" => Ok(Source::Web(format!("https://{rest}"))),
        "" if rest.starts_with(['/', '~']) || Path::new(rest).is_absolute() => {
            Ok(Source::File(Folders::expand(rest)))
        }
        _ => Err("This is neither a link nor the path of a file".into()),
    }
}

fn read_file(path: &Path, days: &Range<NaiveDate>) -> Result<Vec<Event>, String> {
    let size = fs::metadata(path).map_err(|error| error.to_string())?.len();
    if size > LARGEST {
        return Err("The calendar is too large".into());
    }
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    if !text.contains("BEGIN:VCALENDAR") {
        return Err("There is no calendar behind the link".into());
    }
    Ok(calendar::read(&text, days, &offset_at))
}

/// Has `curl` fetch something into a file. Every system that Oriel runs on has it,
/// and it knows better than anybody how to talk to servers.
fn fetch(address: &str, to: &Path) -> Result<(), String> {
    let mut curl = Command::new("curl");
    // Anyone can see the arguments of a program, so they come in another way.
    curl.args(["--disable", "--config", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// Without a console window.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        curl.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = curl.spawn().map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => "The program curl is needed to read links".into(),
        _ => error.to_string(),
    })?;
    if let Some(mut orders) = child.stdin.take() {
        let written = orders.write_all(orders_for(address, to).as_bytes());
        written.map_err(|error| error.to_string())?;
    }
    let done = child.wait_with_output();
    let done = done.map_err(|error| error.to_string())?;
    if done.status.success() {
        return Ok(());
    }
    Err(reason(&String::from_utf8_lossy(&done.stderr)))
}

/// What `curl` is told.
fn orders_for(address: &str, to: &Path) -> String {
    let quoted = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
    let (address, to) = (quoted(address), quoted(&to.to_string_lossy()));
    // The one that comes with Windows cannot unpack anything.
    let compressed = if cfg!(windows) { "" } else { "compressed\n" };
    format!(
        "url = \"{address}\"\noutput = \"{to}\"\nsilent\nshow-error\nfail\ngloboff\nlocation\n\
         connect-timeout = 15\nmax-time = 60\nmax-filesize = {LARGEST}\n\
         proto = \"=http,https\"\nproto-redir = \"=https\"\n{compressed}"
    )
}

/// The reason in what `curl` says: `curl: (6) Could not resolve host: example.org`.
fn reason(said: &str) -> String {
    let line = said.lines().find(|line| !line.trim().is_empty());
    let line = line.unwrap_or("It could not be read").trim();
    let text = line.strip_prefix("curl: ").unwrap_or(line);
    let text = match text.split_once(") ") {
        Some((number, rest)) if number.starts_with('(') => rest,
        _ => text,
    };
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead as _, BufReader},
        net::TcpListener,
        sync::mpsc::{Receiver, channel},
        time::Duration,
    };

    const TIMES: Times = Times {
        now: 1_000_000,
        refresh: 30 * 60_000,
    };

    fn folder(name: &str) -> PathBuf {
        let name = format!("oriel-feeds-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::remove_dir_all(&folder).ok();
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn days() -> Range<NaiveDate> {
        let day = |month| NaiveDate::from_ymd_opt(2026, month, 1).unwrap();
        day(12)..day(12) + chrono::Days::new(31)
    }

    fn file(title: &str) -> String {
        format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:1\r\nDTSTART:20261225T100000\r\n\
             DTEND:20261225T110000\r\nSUMMARY:{title}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    }

    /// Reads the links that are due, and says what came back and in which order.
    fn read(feeds: &mut Feeds, now: u64) -> Receiver<Message> {
        let (send, receive) = channel();
        let proxy = Proxy::new(move |message| drop(send.send(message)));
        feeds.read(now, &days(), proxy);
        receive
    }

    /// The next answer: whether it was kept from before, and the names of what happens.
    fn next(answers: &Receiver<Message>) -> (bool, Result<Vec<String>, String>) {
        let answer = answers.recv_timeout(Duration::from_secs(60));
        let Ok(Message::Feed { events, kept, .. }) = answer else {
            panic!("{answer:?}");
        };
        let titles = |events: Vec<Event>| events.into_iter().map(|event| event.title).collect();
        (kept.is_some(), events.map(titles))
    }

    #[test]
    fn links_are_read_and_kept() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let link = format!(
            "http://{}/a%20b.ics?key=\"1\"",
            server.local_addr().unwrap()
        );
        let serving = std::thread::spawn(move || {
            let (stream, _) = server.accept().unwrap();
            let mut lines = BufReader::new(&stream).lines();
            let asked = lines.next().unwrap().unwrap();
            while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
            let body = file("From afar");
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}", body.len());
            write!(&stream, "{head}\r\nConnection: close\r\n\r\n{body}").unwrap();
            asked
        });
        let folder = folder("web");
        let mut feeds = Feeds::new(folder.clone());
        assert!(feeds.want(std::slice::from_ref(&link), 0));
        let answers = read(&mut feeds, SETTLE);
        assert_eq!(next(&answers), (false, Ok(vec!["From afar".into()])));
        let asked = serving.join().unwrap();
        assert!(asked.starts_with("GET /a%20b.ics?key="), "{asked}");
        let kept: Vec<_> = fs::read_dir(&folder).unwrap().flatten().collect();
        assert_eq!(kept.len(), 1, "only what was read is left");

        // Without a connection, there is still what was read last.
        let mut later = Feeds::new(folder.clone());
        later.want(std::slice::from_ref(&link), 0);
        let answers = read(&mut later, SETTLE);
        assert_eq!(next(&answers), (true, Ok(vec!["From afar".into()])));
        let (is_kept, failed) = next(&answers);
        assert!(!is_kept && failed.is_err(), "{failed:?}");
        later.want(&[], 0);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn files_are_read_where_they_are() {
        let folder = folder("files");
        let (good, bad) = (folder.join("a.ics"), folder.join("b.ics"));
        fs::write(&good, file("Here")).unwrap();
        fs::write(&bad, "<html>").unwrap();
        let links = [good, bad].map(|path| path.to_string_lossy().into_owned());
        let mut feeds = Feeds::new(folder.join("kept"));
        feeds.want(&links, 0);
        let answers = read(&mut feeds, SETTLE);
        assert_eq!(next(&answers), (false, Ok(vec!["Here".into()])));
        assert!(next(&answers).1.is_err());
        assert!(!folder.join("kept").exists(), "nothing has to be kept");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn links_are_read_again_after_a_while() {
        let links = ["https://a".to_string(), "https://b".to_string()];
        let mut feeds = Feeds::new(PathBuf::from("nowhere"));
        assert!(feeds.want(&links, 500));
        assert_eq!(feeds.due(), Some(500 + SETTLE));
        assert!(!feeds.want(&links, 900), "nothing is different");
        // As if both had been asked.
        let ask = |feeds: &mut Feeds| {
            feeds.due = None;
            feeds.waiting = links.iter().cloned().collect();
        };
        ask(&mut feeds);
        feeds.heard("https://a", None, None, TIMES);
        assert_eq!(feeds.due(), None, "the other one is still to come");
        feeds.heard("https://b", None, None, TIMES);
        assert_eq!(feeds.due(), Some(TIMES.now + TIMES.refresh));
        assert!(feeds.lost(TIMES.now).is_empty());

        // When something goes wrong, it is tried again soon, but less and less.
        for wait in [RETRY, 2 * RETRY, 4 * RETRY] {
            ask(&mut feeds);
            feeds.heard("https://a", None, None, TIMES);
            feeds.heard("https://b", None, Some("no connection"), TIMES);
            assert_eq!(feeds.due(), Some(TIMES.now + wait));
        }
        for _ in 0..70 {
            ask(&mut feeds);
            feeds.heard("https://a", None, None, TIMES);
            feeds.heard("https://b", None, Some("no connection"), TIMES);
        }
        assert_eq!(feeds.due(), Some(TIMES.now + TIMES.refresh));
        assert!(feeds.lost(TIMES.now).is_empty(), "it was read not long ago");
        let lost = feeds.lost(TIMES.now + GOOD);
        assert_eq!(lost, [("https://b".into(), "no connection".into())]);
    }

    #[test]
    fn looking_at_the_calendar_has_it_read() {
        let mut feeds = Feeds::new(PathBuf::from("nowhere"));
        feeds.refresh(0);
        assert_eq!(feeds.due(), None, "there is nothing to read");
        feeds.want(&["https://a".into()], 0);
        feeds.waiting.insert("https://a".into());
        feeds.heard("https://a", None, None, TIMES);
        let usual = feeds.due();
        feeds.refresh(TIMES.now + RETRY);
        assert_eq!(feeds.due(), usual, "it was read a moment ago");
        let later = TIMES.now + 3 * RETRY;
        feeds.refresh(later);
        assert_eq!(feeds.due(), Some(later));
        feeds.read_again(TIMES.now);
        assert_eq!(feeds.due(), Some(TIMES.now));
    }

    #[test]
    fn links_come_in_many_forms() {
        let web = |link: &str| Ok(Source::Web(link.to_string()));
        assert_eq!(find(" https://a.org/x.ics "), web("https://a.org/x.ics"));
        assert_eq!(find("webcal://a.org/x.ics"), web("https://a.org/x.ics"));
        assert_eq!(find("HTTP://a.org/x.ics"), web("HTTP://a.org/x.ics"));
        let path = std::env::temp_dir().join("x.ics");
        let link = path.to_string_lossy();
        assert_eq!(find(&link), Ok(Source::File(path.clone())));
        for link in [
            "",
            "x.ics",
            "ftp://a.org/x.ics",
            "https://a.org/\"\nurl = x",
        ] {
            assert!(find(link).is_err(), "{link:?}");
        }
    }

    #[test]
    fn nothing_in_a_link_is_an_order() {
        let link = r#"https://a.org/x"\"#;
        let orders = orders_for(link, Path::new("/tmp/x"));
        let first = orders.lines().next().unwrap();
        assert_eq!(first, r#"url = "https://a.org/x\"\\""#);
    }

    #[test]
    fn reasons_are_for_people() {
        let said = "curl: (6) Could not resolve host: example.org\n";
        assert_eq!(reason(said), "Could not resolve host: example.org");
        assert_eq!(reason("\n"), "It could not be read");
        assert_eq!(reason("something else"), "something else");
    }
}
