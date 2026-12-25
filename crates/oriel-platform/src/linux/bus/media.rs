//! Players, which all say what they play in the same way: MPRIS.

use super::lock;
use crate::{Message, Proxy, linux::formats};
use futures_util::{StreamExt, stream::select};
use oriel_core::media::{MediaCommand, MediaState};
use std::{
    collections::HashMap,
    fs,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use zbus::{
    Connection, MatchRule, MessageStream, ObjectPath, OwnedVariant, Variant, message::Type::Signal,
};

/// What the names of all players begin with.
const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const ABOUT: &str = "org.mpris.MediaPlayer2";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// Stands for whichever player was used last. That one is here itself.
const DOUBLE: &str = "org.mpris.MediaPlayer2.playerctld";
/// The largest picture that is read, in bytes.
const MOST: u64 = 16 << 20;

type Properties = HashMap<String, OwnedVariant>;

/// The players that run, for everybody who has something to do with them.
#[derive(Clone)]
pub(crate) struct Players {
    conn: Connection,
    known: Arc<Mutex<Vec<Player>>>,
}

#[derive(Clone, Default)]
struct Player {
    /// Its name on the bus.
    name: String,
    /// Who has that name now, which is what signals come from.
    owner: String,
    /// What it is called, and what its application is.
    title: String,
    app: String,
    state: MediaState,
    /// The place of its artwork, and the track as it calls it.
    artwork: String,
    track: String,
    /// Counts up. The highest number did something last.
    turn: u64,
}

impl Players {
    pub fn new(conn: Connection) -> Self {
        Self {
            conn,
            known: Arc::default(),
        }
    }

    /// Tells the program what plays, now and whenever that changes.
    pub async fn watch(self, proxy: Proxy, trace: bool) -> zbus::Result<()> {
        let conn = &self.conn;
        let signals = |interface: &'static str, member: &'static str| {
            MatchRule::builder()
                .msg_type(Signal)
                .interface(interface)
                .member(member)
        };
        let changed = signals(PROPERTIES, "PropertiesChanged").path(PATH);
        let sought = signals(PLAYER, "Seeked").path(PATH);
        let named = signals("org.freedesktop.DBus", "NameOwnerChanged")
            .sender("org.freedesktop.DBus")
            .arg0ns("org.mpris.MediaPlayer2");
        // This comes first, so that nothing is missed that happens in between.
        let changed = MessageStream::for_match_rule(changed.build()?, conn, None).await?;
        let sought = MessageStream::for_match_rule(sought.build()?, conn, None).await?;
        let named = MessageStream::for_match_rule(named.build()?, conn, None).await?;
        let mut news = select(named, select(changed, sought));

        lock(&self.known).clear();
        let (bus, path) = ("org.freedesktop.DBus", "/org/freedesktop/DBus");
        let names = conn
            .call_method(Some(bus), path, Some(bus), "ListNames", &())
            .await?;
        let names: Vec<String> = names.body().deserialize()?;
        for name in names {
            self.appeared(name).await;
        }
        let mut shown = Shown {
            proxy,
            trace,
            last: None,
            picture: None,
        };
        shown.show(self.current()).await;
        while let Some(message) = news.next().await {
            let message = message?;
            let header = message.header();
            let member = header.member().map(|member| member.as_str());
            if member == Some("NameOwnerChanged") {
                let (name, _, new): (String, String, String) = message.body().deserialize()?;
                lock(&self.known).retain(|player| player.name != name);
                if !new.is_empty() {
                    self.appeared(name).await;
                }
            } else {
                let owner = header.sender().map(|sender| sender.to_string());
                self.changed(&owner.unwrap_or_default()).await;
            }
            shown.show(self.current()).await;
        }
        Ok(())
    }

    /// The player that matters: one that plays, or else the one used last.
    fn current(&self) -> Option<Player> {
        let known = lock(&self.known);
        let worth = known
            .iter()
            .filter(|player| player.state.has_content() || player.state.playing);
        worth
            .max_by_key(|player| (player.state.playing, player.turn))
            .cloned()
    }

    /// Asks for all properties of one interface.
    async fn properties(&self, name: &str, interface: &str) -> zbus::Result<Properties> {
        let reply = self
            .conn
            .call_method(Some(name), PATH, Some(PROPERTIES), "GetAll", &interface)
            .await?;
        reply.body().deserialize()
    }

    /// There is another name on the bus.
    async fn appeared(&self, name: String) {
        if !name.starts_with(PREFIX) || name == DOUBLE {
            return;
        }
        let bus = "org.freedesktop.DBus";
        let owner = self
            .conn
            .call_method(
                Some(bus),
                "/org/freedesktop/DBus",
                Some(bus),
                "GetNameOwner",
                &name.as_str(),
            )
            .await;
        let owner = owner.and_then(|reply| reply.body().deserialize::<String>());
        let Ok(owner) = owner else {
            return;
        };
        let about = self.properties(&name, ABOUT).await.unwrap_or_default();
        let text = |key: &str| about.get(key).and_then(|value| text(value));
        let own = name[PREFIX.len()..].split(".instance").next();
        let player = Player {
            title: text("Identity").unwrap_or_default(),
            app: text("DesktopEntry")
                .filter(|entry| !entry.is_empty())
                .unwrap_or_else(|| own.unwrap_or_default().to_owned()),
            owner: owner.clone(),
            name,
            ..Player::default()
        };
        lock(&self.known).push(player);
        self.changed(&owner).await;
    }

    /// Something about a player is different now.
    async fn changed(&self, owner: &str) {
        let of_owner = |player: &&mut Player| player.owner == owner;
        let name = {
            let mut known = lock(&self.known);
            let player = known.iter_mut().find(of_owner);
            player.map(|player| player.name.clone())
        };
        let Some(name) = name else {
            return;
        };
        // All of it is asked for, since the position is never told by itself.
        let Ok(properties) = self.properties(&name, PLAYER).await else {
            return;
        };
        let mut known = lock(&self.known);
        let turn = known.iter().map(|player| player.turn).max().unwrap_or(0);
        if let Some(player) = known.iter_mut().find(of_owner) {
            let before = player.state.clone();
            player.read(&properties);
            let begins = player.state.playing && !before.playing;
            if begins || !before.same_track(&player.state) {
                player.turn = turn + 1;
            }
        }
    }

    /// Tells the current player something.
    pub async fn tell(&self, command: MediaCommand) {
        let Some(player) = self.current() else {
            return;
        };
        let method = match command {
            MediaCommand::Play => "Play",
            MediaCommand::Pause => "Pause",
            MediaCommand::Toggle => "PlayPause",
            MediaCommand::Next => "Next",
            MediaCommand::Previous => "Previous",
            MediaCommand::Seek { position } => {
                return self.seek(&player, position).await;
            }
        };
        let name = player.name.as_str();
        self.conn
            .call_method(Some(name), PATH, Some(PLAYER), method, &())
            .await
            .ok();
    }

    async fn seek(&self, player: &Player, position: f64) {
        let name = player.name.as_str();
        let to = (position.max(0.0) * 1e6) as i64;
        if let Ok(track) = ObjectPath::try_from(player.track.as_str()) {
            let method = "SetPosition";
            let set = self
                .conn
                .call_method(Some(name), PATH, Some(PLAYER), method, &(track, to))
                .await;
            if set.is_ok() {
                return;
            }
        }
        // Some do not name their tracks, but they can go on or back by some time.
        let now = player.state.elapsed_at(unix());
        let by = to - (now.unwrap_or(0.0) * 1e6) as i64;
        self.conn
            .call_method(Some(name), PATH, Some(PLAYER), "Seek", &by)
            .await
            .ok();
    }

    /// Brings a player to the front, by the identifier of its application.
    pub async fn raise(&self, app: &str) {
        let name = {
            let known = lock(&self.known);
            let player = known.iter().find(|player| player.app == app);
            player.map(|player| player.name.clone())
        };
        if let Some(name) = name {
            let name = name.as_str();
            self.conn
                .call_method(Some(name), PATH, Some(ABOUT), "Raise", &())
                .await
                .ok();
        }
    }
}

impl Player {
    /// Takes over what the player says about itself.
    fn read(&mut self, properties: &Properties) {
        let metadata = properties.get("Metadata").and_then(|value| {
            let value = value.try_clone().ok()?;
            Properties::try_from(value).ok()
        });
        let metadata = metadata.unwrap_or_default();
        let word = |key: &str| metadata.get(key).and_then(|value| text(value));
        let status = properties.get("PlaybackStatus");
        let status = status.and_then(|value| text(value)).unwrap_or_default();
        let time = |value: Option<&OwnedVariant>| {
            let time = value.and_then(|value| number(value))?;
            Some(time / 1e6).filter(|time| *time >= 0.0)
        };
        let title = word("xesam:title").filter(|title| !title.is_empty());
        let file = word("xesam:url").and_then(|link| {
            let path = formats::path(&link)?;
            Some(path.rsplit('/').next()?.to_owned())
        });
        let rate = properties.get("Rate").and_then(|value| number(value));
        self.state = MediaState {
            available: true,
            playing: status == "Playing",
            title: title.or(file).unwrap_or_default(),
            artist: word("xesam:artist").unwrap_or_default(),
            album: word("xesam:album").unwrap_or_default(),
            app_id: self.app.clone(),
            app_name: self.title.clone(),
            duration: time(metadata.get("mpris:length")).filter(|length| *length > 0.0),
            elapsed: time(properties.get("Position")),
            timestamp: Some(unix()),
            rate: rate.filter(|rate| *rate > 0.0).unwrap_or(1.0),
        };
        self.artwork = word("mpris:artUrl").unwrap_or_default();
        self.track = word("mpris:trackid").unwrap_or_default();
    }
}

/// Where a picture comes from: its link, and what it belongs to, since files can
/// have the same name for every track.
type Origin = [String; 3];

/// What the program knows already.
struct Shown {
    proxy: Proxy,
    trace: bool,
    last: Option<Player>,
    /// The artwork that was read last.
    picture: Option<(Origin, Option<Arc<[u8]>>)>,
}

impl Shown {
    async fn show(&mut self, player: Option<Player>) {
        let Some(player) = player else {
            if self.last.take().is_some() {
                let state = MediaState::unavailable();
                let artwork = None;
                self.proxy.send(Message::Media { state, artwork });
            }
            return;
        };
        let origin = [
            player.artwork.clone(),
            player.state.title.clone(),
            player.state.album.clone(),
        ];
        let known = self
            .picture
            .as_ref()
            .filter(|(other, _)| *other == origin)
            .map(|(_, bytes)| bytes.clone());
        let tell = |artwork| {
            let state = player.state.clone();
            self.proxy.send(Message::Media { state, artwork });
        };
        if let Some(artwork) = known {
            tell(artwork);
        } else {
            // The words do not wait for the picture.
            tell(None);
            let link = player.artwork.clone();
            let trace = self.trace;
            let read = zruntime::unblock(move || read_picture(&link, trace)).await;
            let bytes: Option<Arc<[u8]>> = read.map(Into::into);
            if bytes.is_some() {
                tell(bytes.clone());
            }
            self.picture = Some((origin, bytes));
        }
        self.last = Some(player);
    }
}

/// Reads a picture from wherever a player says that it is.
fn read_picture(link: &str, trace: bool) -> Option<Vec<u8>> {
    if link.is_empty() {
        return None;
    }
    let bytes = if let Some(data) = link.strip_prefix("data:") {
        let (about, data) = data.split_once(',')?;
        about.ends_with(";base64").then(|| base64(data))?
    } else if link.starts_with("http://") || link.starts_with("https://") {
        download(link)
    } else {
        let path = formats::path(link).unwrap_or_else(|| link.to_owned());
        let small = fs::metadata(&path).is_ok_and(|about| about.len() <= MOST);
        small.then(|| fs::read(&path).ok())?
    };
    if trace {
        let length = bytes.as_ref().map_or(0, Vec::len);
        let shown: String = link.chars().take(80).collect();
        eprintln!("oriel: {length} bytes of artwork from {shown}");
    }
    bytes.filter(|bytes| !bytes.is_empty())
}

/// Gets something from a server, with a program that every desktop has.
fn download(link: &str) -> Option<Vec<u8>> {
    let most = MOST.to_string();
    let curl = [
        "--disable",
        "--silent",
        "--fail",
        "--location",
        "--globoff",
        "--proto",
        "=http,https",
        "--max-time",
        "20",
        "--max-filesize",
        &most,
        "--url",
        link,
    ];
    let wget = ["--quiet", "--timeout=20", "--output-document=-", "--", link];
    let run = |program: &str, options: &[&str]| {
        let output = Command::new(program)
            .args(options)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        output.ok()
    };
    let output = run("curl", &curl).or_else(|| run("wget", &wget))?;
    output.status.success().then_some(output.stdout)
}

/// The bytes that are written down with 64 different letters.
fn base64(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0_u32, 0);
    for letter in text.bytes() {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    Some(bytes)
}

/// The words in a value. Several of them are listed.
fn text(value: &Variant<'_>) -> Option<String> {
    match value {
        Variant::Str(text) => Some(text.to_string()),
        Variant::ObjectPath(path) => Some(path.to_string()),
        Variant::Variant(value) => text(value),
        Variant::Array(list) => {
            let words = list.iter().filter_map(text).filter(|word| !word.is_empty());
            Some(words.collect::<Vec<_>>().join(", "))
        }
        _ => None,
    }
}

/// Players do not agree on the type of numbers.
fn number(value: &Variant<'_>) -> Option<f64> {
    Some(match value {
        Variant::U8(number) => f64::from(*number),
        Variant::I16(number) => f64::from(*number),
        Variant::U16(number) => f64::from(*number),
        Variant::I32(number) => f64::from(*number),
        Variant::U32(number) => f64::from(*number),
        Variant::I64(number) => *number as f64,
        Variant::U64(number) => *number as f64,
        Variant::F64(number) => *number,
        Variant::Variant(value) => number(value)?,
        _ => return None,
    })
}

/// Milliseconds since 1970.
fn unix() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(value: impl Into<Variant<'static>>) -> OwnedVariant {
        OwnedVariant::try_from(value.into()).unwrap()
    }

    #[test]
    fn a_player_is_understood() {
        let metadata: HashMap<&str, Variant<'_>> = HashMap::from([
            ("xesam:title", "Song".into()),
            ("xesam:artist", vec!["One", "Two"].into()),
            ("xesam:album", "Album".into()),
            ("mpris:length", 200_500_000_i64.into()),
            ("mpris:artUrl", "file:///tmp/a%20b.png".into()),
            ("mpris:trackid", "/org/track/1".into()),
        ]);
        let properties = Properties::from([
            ("PlaybackStatus".into(), owned("Playing")),
            ("Position".into(), owned(50_000_000_i64)),
            ("Rate".into(), owned(1.0)),
            ("Metadata".into(), owned(metadata)),
        ]);
        let mut player = Player {
            app: "spotify".into(),
            title: "Spotify".into(),
            ..Player::default()
        };
        player.read(&properties);
        let state = &player.state;
        assert!(state.playing && state.available);
        assert_eq!((&*state.title, &*state.album), ("Song", "Album"));
        assert_eq!(state.artist, "One, Two");
        assert_eq!((state.duration, state.elapsed), (Some(200.5), Some(50.0)));
        assert_eq!((&*state.app_id, &*state.app_name), ("spotify", "Spotify"));
        assert_eq!(player.track, "/org/track/1");
        // One that says nothing at all is not a reason to give up.
        player.read(&Properties::new());
        assert!(!player.state.has_content());
        assert_eq!(player.state.rate, 1.0);
    }

    #[test]
    fn a_track_without_a_title_is_called_like_its_file() {
        let link = "file:///music/01%20Intro.ogg";
        let metadata: HashMap<&str, Variant<'_>> = HashMap::from([("xesam:url", link.into())]);
        let mut player = Player::default();
        player.read(&Properties::from([("Metadata".into(), owned(metadata))]));
        assert_eq!(player.state.title, "01 Intro.ogg");
    }

    #[test]
    fn pictures_can_be_part_of_the_link() {
        assert_eq!(base64("aGVsbG8="), Some(b"hello".to_vec()));
        assert_eq!(base64("aGVs\nbG8"), Some(b"hello".to_vec()));
        assert_eq!(base64("a{b"), None);
        let link = "data:image/png;base64,iVBORw0KGgo=";
        let png = b"\x89PNG\r\n\x1a\n".to_vec();
        assert_eq!(read_picture(link, false), Some(png));
        assert_eq!(read_picture("data:text/plain,hello", false), None);
        assert_eq!(read_picture("", false), None);
        assert_eq!(read_picture("file:///not/there.png", false), None);
    }
}
