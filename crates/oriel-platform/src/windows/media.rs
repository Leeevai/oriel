//! What plays, from the players that tell the system about it.
//!
//! A thread of its own listens to them, and sleeps while nobody says anything.
//! What is to be made of it is decided in `story`.

mod story;

use super::{apps, com::Com};
use crate::{Message, Proxy, covers};
use oriel_core::media::{MediaCommand, MediaState};
use oriel_ui::Cover;
use std::{
    iter,
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use story::{Mark, Seen, Story, Timeline, Told, choose};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::DataReader,
    Win32::System::Com::COINIT_MULTITHREADED,
    core::{HSTRING, Interface, Result, RuntimeType},
};
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

/// How long to wait for the answer of a player. One that hangs never answers.
const PATIENCE: Duration = Duration::from_secs(2);
/// Players say several things in a row when something changes. One look is enough
/// for all of them.
const SETTLE: Duration = Duration::from_millis(15);
/// Artwork with more bytes than this is not read.
const LARGEST: u64 = 32 << 20;

/// Something that the thread hears of.
enum Said {
    /// A player came or went, or another one is in use now.
    Players,
    /// A player has something new to say about its track.
    Song(u32),
    /// A player began, stopped, or went to another position.
    Playback(u32),
    /// The person wants something from the player.
    Wish(MediaCommand),
    /// Nobody wants to know any more.
    Stop,
}

pub(crate) struct Media {
    say: Sender<Said>,
}

impl Media {
    /// Starts to listen. What the players say comes as [`Message::Media`].
    pub fn start(proxy: Proxy, trace: bool) -> Self {
        let (say, heard) = channel();
        let tell = say.clone();
        let work = move || {
            let _com = Com::start(COINIT_MULTITHREADED);
            match Listener::new(tell, trace) {
                Ok(listener) => listener.run(&heard, &proxy),
                Err(error) => eprintln!("oriel: cannot see what plays: {}", error.message()),
            }
            proxy.send(Message::Media {
                state: MediaState::unavailable(),
                cover: None,
            });
        };
        let thread = thread::Builder::new().name("now playing".into());
        thread.spawn(work).ok();
        Self { say }
    }

    pub fn send(&self, command: MediaCommand) {
        self.say.send(Said::Wish(command)).ok();
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        self.say.send(Said::Stop).ok();
    }
}

/// A program that plays something.
struct Player {
    number: u32,
    session: Session,
    /// What the system calls the program, and what people call it.
    id: String,
    name: String,
    playing: bool,
    /// What the system has to be told when nobody listens any more: about the
    /// track, about playback and about the position.
    listening: [i64; 3],
}

impl Player {
    fn new(session: Session, number: u32, say: &Sender<Said>) -> Result<Self> {
        let id = session.SourceAppUserModelId()?.to_string();
        let song = session.MediaPropertiesChanged(&tell(say, move || Said::Song(number)))?;
        let other = move || Said::Playback(number);
        let playback = session.PlaybackInfoChanged(&tell(say, other))?;
        let position = session.TimelinePropertiesChanged(&tell(say, other))?;
        let mut player = Self {
            number,
            session,
            name: apps::name(&id),
            id,
            playing: false,
            listening: [song, playback, position],
        };
        player.look();
        Ok(player)
    }

    /// Looks at whether it plays.
    fn look(&mut self) {
        let status = self.session.GetPlaybackInfo();
        match status.and_then(|info| info.PlaybackStatus()) {
            // It is between two tracks.
            Ok(Status::Changing) => {}
            status => self.playing = status == Ok(Status::Playing),
        }
    }

    /// What it plays, without the artwork.
    fn state(&self, song: &Properties) -> MediaState {
        let text = |text: Result<HSTRING>| text.unwrap_or_default().to_string();
        let artist = text(song.Artist());
        let rate = self.session.GetPlaybackInfo();
        let rate = rate.and_then(|info| info.PlaybackRate()?.Value());
        MediaState {
            available: true,
            playing: self.playing,
            title: text(song.Title()),
            artist: if artist.is_empty() {
                text(song.AlbumArtist())
            } else {
                artist
            },
            album: text(song.AlbumTitle()),
            app_id: self.id.clone(),
            app_name: self.name.clone(),
            rate: rate.ok().filter(|rate| *rate > 0.0).unwrap_or(1.0),
            ..Default::default()
        }
    }

    /// What it says about the position.
    fn timeline(&self) -> Result<Timeline> {
        let said = self.session.GetTimelineProperties()?;
        Ok(Timeline {
            start: said.StartTime()?.Duration,
            end: said.EndTime()?.Duration,
            position: said.Position()?.Duration,
            updated: said.LastUpdatedTime()?.UniversalTime,
        })
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // It may be gone already.
        let [song, playback, position] = self.listening;
        self.session.RemoveMediaPropertiesChanged(song).ok();
        self.session.RemovePlaybackInfoChanged(playback).ok();
        self.session.RemoveTimelinePropertiesChanged(position).ok();
    }
}

/// Passes on that something happened.
fn tell<S: RuntimeType + 'static, T: RuntimeType + 'static>(
    say: &Sender<Said>,
    what: impl Fn() -> Said + Send + 'static,
) -> TypedEventHandler<S, T> {
    let say = say.clone();
    TypedEventHandler::new(move |_, _| {
        say.send(what()).ok();
        Ok(())
    })
}

/// Everything that the thread knows.
struct Listener {
    manager: Manager,
    /// What the system has to be told when nobody listens any more: about the
    /// players, and about the one that is in use.
    listening: [i64; 2],
    say: Sender<Said>,
    players: Vec<Player>,
    /// How many players there were.
    count: u32,
    /// The number of the player that the panel shows.
    shown: Option<u32>,
    story: Story,
    /// What the last artwork looks like, if it is a picture.
    cover: Option<(Mark, Option<Arc<Cover>>)>,
    trace: bool,
}

impl Listener {
    fn new(say: Sender<Said>, trace: bool) -> Result<Self> {
        let manager = Manager::RequestAsync()?.join()?;
        let players = manager.SessionsChanged(&tell(&say, || Said::Players))?;
        let current = manager.CurrentSessionChanged(&tell(&say, || Said::Players))?;
        Ok(Self {
            manager,
            listening: [players, current],
            say,
            players: Vec::new(),
            count: 0,
            shown: None,
            story: Story::default(),
            cover: None,
            trace,
        })
    }

    fn run(mut self, heard: &Receiver<Said>, proxy: &Proxy) {
        self.find();
        self.look(None, true, proxy);
        loop {
            let said = match self.story.due() {
                Some(time) => {
                    let wait = Duration::from_millis(time.saturating_sub(unix()));
                    heard.recv_timeout(wait)
                }
                None => heard.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match said {
                Ok(said) => {
                    if !self.hear(said, heard, proxy) {
                        return;
                    }
                }
                Err(RecvTimeoutError::Timeout) => self.look(None, true, proxy),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Takes in everything that was said by now. Returns whether to go on.
    fn hear(&mut self, first: Said, heard: &Receiver<Said>, proxy: &Proxy) -> bool {
        if !matches!(first, Said::Wish(_) | Said::Stop) {
            thread::sleep(SETTLE);
        }
        let (mut started, mut song) = (None, false);
        for said in iter::once(first).chain(heard.try_iter()) {
            match said {
                Said::Players => started = self.find().or(started),
                Said::Song(number) => song |= self.shown == Some(number),
                Said::Playback(number) => {
                    let player = self.players.iter_mut().find(|one| one.number == number);
                    if let Some(player) = player {
                        let before = player.playing;
                        player.look();
                        if player.playing && !before {
                            started = Some(number);
                        }
                    }
                }
                Said::Wish(command) => self.obey(command),
                Said::Stop => return false,
            }
        }
        self.look(started, song, proxy);
        true
    }

    /// Finds the players that there are now. Returns the number of a new one that
    /// plays already, as browsers do.
    fn find(&mut self) -> Option<u32> {
        let sessions = self.manager.GetSessions().ok()?;
        let mut before = std::mem::take(&mut self.players);
        let mut started = None;
        for session in sessions {
            let known = before.iter().position(|player| player.session == session);
            if let Some(place) = known {
                self.players.push(before.swap_remove(place));
                continue;
            }
            self.count += 1;
            match Player::new(session, self.count, &self.say) {
                Ok(player) => {
                    let is_new = before.iter().all(|one| one.id != player.id);
                    if is_new && player.playing {
                        started = Some(player.number);
                    }
                    self.players.push(player);
                }
                Err(error) => eprintln!("oriel: cannot hear a player: {}", error.message()),
            }
        }
        // The same program may be there in another way now.
        if let Some(gone) = before.iter().find(|one| self.shown == Some(one.number)) {
            let again = self.players.iter().find(|player| player.id == gone.id);
            self.shown = again.map(|player| player.number);
        }
        if self.trace {
            let names: Vec<_> = self.players.iter().map(|player| &player.id).collect();
            eprintln!("oriel: the players are {names:?}");
        }
        started
    }

    /// Looks at what the player says now, and passes on what is new. With `song`,
    /// this may be artwork too.
    fn look(&mut self, started: Option<u32>, song: bool, proxy: &Proxy) {
        let current = self.manager.GetCurrentSession().ok();
        let current = self
            .players
            .iter()
            .find(|player| current.as_ref() == Some(&player.session))
            .map(|player| player.number);
        let all: Vec<_> = self
            .players
            .iter()
            .map(|player| (player.number, player.playing))
            .collect();
        let shown = choose(&all, current, started, self.shown);
        let other = std::mem::replace(&mut self.shown, shown) != shown;
        let now = unix();
        let player = self
            .players
            .iter()
            .find(|player| Some(player.number) == shown);
        let Some(player) = player else {
            let told = self.story.end();
            self.tell(told, None, proxy);
            self.cover = None;
            return;
        };
        let Some(song_now) = wait(player.session.TryGetMediaPropertiesAsync()) else {
            self.story.hear(None, now);
            return;
        };
        let mut seen = Seen {
            state: player.state(&song_now),
            timeline: player.timeline().unwrap_or_default(),
            artwork: None,
        };
        let wants = song || other || self.story.wants_artwork(&seen.state);
        // The words do not wait for the picture.
        let told = self.story.hear(Some(seen.clone()), now);
        self.tell(told, None, proxy);
        if let Some(bytes) = wants.then(|| artwork(&song_now)).flatten() {
            seen.artwork = Some(Mark::of(&bytes));
            let told = self.story.hear(Some(seen), now);
            self.tell(told, Some(&bytes), proxy);
        }
    }

    /// Passes on what is new. `bytes` are the artwork that was looked at.
    fn tell(&mut self, told: Option<Told>, bytes: Option<&[u8]>, proxy: &Proxy) {
        let Some((state, artwork)) = told else {
            return;
        };
        let known = self.cover.as_ref().map(|(mark, _)| *mark);
        if let (Some(mark), Some(bytes)) = (artwork, bytes)
            && known != artwork
        {
            let read = if state.app_id.to_lowercase().contains("spotify") {
                covers::read_framed
            } else {
                covers::read
            };
            self.cover = Some((mark, read(bytes, self.trace)));
        }
        let cover = self
            .cover
            .as_ref()
            .filter(|(mark, _)| artwork == Some(*mark));
        let cover = cover.and_then(|(_, cover)| cover.clone());
        proxy.send(Message::Media { state, cover });
    }

    /// Passes on to the player what the person wants from it.
    fn obey(&mut self, command: MediaCommand) {
        let player = self
            .players
            .iter()
            .find(|player| Some(player.number) == self.shown);
        let Some(player) = player else {
            return;
        };
        let session = &player.session;
        let done = |asked| wait(asked) == Some(true);
        match command {
            MediaCommand::Play => done(session.TryPlayAsync()),
            MediaCommand::Pause => done(session.TryPauseAsync()),
            // Not every player knows how to do either.
            MediaCommand::Toggle => {
                done(session.TryTogglePlayPauseAsync())
                    || done(if player.playing {
                        session.TryPauseAsync()
                    } else {
                        session.TryPlayAsync()
                    })
            }
            MediaCommand::Next => done(session.TrySkipNextAsync()),
            MediaCommand::Previous => done(session.TrySkipPreviousAsync()),
            MediaCommand::Seek { position } => {
                let start = player.timeline().map_or(0, |timeline| timeline.start);
                let place = start + story::ticks(position);
                let done = done(session.TryChangePlaybackPositionAsync(place));
                if done {
                    self.story.move_to(position, unix());
                }
                done
            }
        };
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let [players, current] = self.listening;
        self.manager.RemoveSessionsChanged(players).ok();
        self.manager.RemoveCurrentSessionChanged(current).ok();
    }
}

/// The artwork as the player sent it.
fn artwork(song: &Properties) -> Option<Vec<u8>> {
    let stream = wait(song.Thumbnail().ok()?.OpenReadAsync())?;
    let size = stream.Size().ok().filter(|size| *size <= LARGEST)? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let load: IAsyncOperation<u32> = reader.LoadAsync(size).ok()?.cast().ok()?;
    let read = wait(Ok(load))?;
    let mut bytes = vec![0; read as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes).filter(|bytes| !bytes.is_empty())
}

/// Waits for an answer, but not for ever.
fn wait<T: RuntimeType + 'static>(asked: Result<IAsyncOperation<T>>) -> Option<T> {
    let asked = asked.ok()?;
    let (done, answer) = channel();
    let handler = AsyncOperationCompletedHandler::new(move |_, _| {
        done.send(()).ok();
        Ok(())
    });
    asked.SetCompleted(&handler).ok()?;
    answer.recv_timeout(PATIENCE).ok()?;
    asked.GetResults().ok()
}

/// Milliseconds since 1970.
fn unix() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as u64)
}
