//! What is playing.

use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A track and where it is at.
///
/// `elapsed` is the position at `timestamp`. [`MediaState::elapsed_at`] goes on
/// from there, so nothing has to ask the player for the position all the time.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaState {
    /// Whether any player is known to the system right now.
    pub available: bool,
    /// Whether playback is running.
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Bundle identifier, MPRIS bus name or application user model id.
    pub app_id: String,
    /// Human-readable name of the player, when known.
    pub app_name: String,
    /// Track length in seconds, when known.
    pub duration: Option<f64>,
    /// Position in seconds at `timestamp`, when known.
    pub elapsed: Option<f64>,
    /// Unix time in milliseconds at which `elapsed` was sampled.
    pub timestamp: Option<u64>,
    /// Playback rate; `1.0` is normal speed.
    pub rate: f64,
}

/// Something to tell the player.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum MediaCommand {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    /// Seek to an absolute position in seconds.
    Seek {
        position: f64,
    },
}

impl MediaState {
    /// A state with no player available.
    pub fn unavailable() -> Self {
        Self::default()
    }

    /// The playback position at `now_ms`, extrapolated from the last sample
    /// when playing and clamped to the track length when known.
    pub fn elapsed_at(&self, now_ms: u64) -> Option<f64> {
        let elapsed = self.elapsed?;
        let position = if self.playing {
            let sampled = self.timestamp.unwrap_or(now_ms);
            let delta_s = now_ms.saturating_sub(sampled) as f64 / 1000.0;
            let rate = if self.rate > 0.0 { self.rate } else { 1.0 };
            elapsed + delta_s * rate
        } else {
            elapsed
        };
        let position = position.max(0.0);
        Some(match self.duration {
            Some(duration) if duration > 0.0 => position.min(duration),
            _ => position,
        })
    }

    /// Progress through the track at `now_ms` in `0.0..=1.0`, when the length is known.
    pub fn progress_at(&self, now_ms: u64) -> Option<f64> {
        let duration = self.duration.filter(|d| *d > 0.0)?;
        let elapsed = self.elapsed_at(now_ms)?;
        Some((elapsed / duration).clamp(0.0, 1.0))
    }

    /// Whether both are about the same track. Players may fill in the artist and
    /// the album a moment after the title.
    pub fn same_track(&self, other: &MediaState) -> bool {
        let agree = |one: &str, other: &str| one == other || one.is_empty() || other.is_empty();
        self.title == other.title
            && agree(&self.artist, &other.artist)
            && agree(&self.album, &other.album)
    }

    /// Whether there is anything worth showing: a player with a title.
    pub fn has_content(&self) -> bool {
        self.available && !self.title.trim().is_empty()
    }
}

/// How long the artwork of the last track stays while that of the next one is
/// on its way, in milliseconds.
const GRACE: u64 = 700;

/// What is playing, put together from reports that come in parts.
///
/// Players tell about a new track first and send its artwork a moment later, or
/// never. Until then the old artwork stays for a moment, so that it does not
/// flicker, but never for longer: it would belong to the wrong track.
#[derive(Debug, Default)]
pub struct NowPlaying {
    state: MediaState,
    artwork: Option<Arc<[u8]>>,
    /// Until when the artwork of the last track is shown.
    borrowed: Option<u64>,
}

/// What a report changed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Changes {
    /// Another track is playing now.
    pub track: bool,
    /// There is other artwork, or none any more.
    pub artwork: bool,
    /// Anything at all.
    pub any: bool,
}

impl NowPlaying {
    pub fn state(&self) -> &MediaState {
        &self.state
    }

    /// The artwork as the player sent it, such as a JPEG file.
    pub fn artwork(&self) -> Option<&Arc<[u8]>> {
        self.artwork.as_ref()
    }

    /// Takes in what a player says at `now`, in unix milliseconds. Without
    /// `artwork`, nothing is known about it yet.
    pub fn report(&mut self, state: MediaState, artwork: Option<Arc<[u8]>>, now: u64) -> Changes {
        let same = self.state.same_track(&state);
        let had = self.artwork.is_some();
        let new_artwork = match artwork {
            Some(new) => {
                let differs = self.artwork.as_ref() != Some(&new);
                self.artwork = Some(new);
                self.borrowed = None;
                differs
            }
            None if !state.has_content() => {
                self.artwork = None;
                self.borrowed = None;
                had
            }
            None => {
                if !same && had {
                    self.borrowed = Some(now + GRACE);
                }
                false
            }
        };
        let changes = Changes {
            track: !same && state.has_content(),
            artwork: new_artwork,
            any: new_artwork || self.state != state,
        };
        self.state = state;
        changes
    }

    /// When to call [`settle`](Self::settle), if at all.
    pub fn due(&self) -> Option<u64> {
        self.borrowed
    }

    /// Lets go of the artwork of the last track once it was there for long
    /// enough. Returns whether that happened.
    pub fn settle(&mut self, now: u64) -> bool {
        let late = self.borrowed.is_some_and(|until| now >= until);
        if late {
            self.borrowed = None;
            self.artwork = None;
        }
        late
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing() -> MediaState {
        MediaState {
            available: true,
            playing: true,
            title: "Song".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            duration: Some(200.0),
            elapsed: Some(50.0),
            timestamp: Some(1_000_000),
            rate: 1.0,
            ..Default::default()
        }
    }

    #[test]
    fn elapsed_extrapolates_while_playing() {
        let state = playing();
        assert_eq!(state.elapsed_at(1_000_000), Some(50.0));
        assert_eq!(state.elapsed_at(1_010_000), Some(60.0));
    }

    #[test]
    fn elapsed_respects_playback_rate() {
        let state = MediaState {
            rate: 2.0,
            ..playing()
        };
        assert_eq!(state.elapsed_at(1_010_000), Some(70.0));
    }

    #[test]
    fn elapsed_is_frozen_while_paused() {
        let state = MediaState {
            playing: false,
            ..playing()
        };
        assert_eq!(state.elapsed_at(1_500_000), Some(50.0));
    }

    #[test]
    fn elapsed_is_clamped_to_duration() {
        let state = playing();
        assert_eq!(state.elapsed_at(1_000_000 + 10_000_000), Some(200.0));
    }

    #[test]
    fn elapsed_handles_missing_pieces() {
        let state = MediaState {
            elapsed: None,
            ..playing()
        };
        assert_eq!(state.elapsed_at(1_000_000), None);
        let state = MediaState {
            timestamp: None,
            ..playing()
        };
        assert_eq!(state.elapsed_at(5_000_000), Some(50.0));
        let state = MediaState {
            duration: None,
            ..playing()
        };
        assert_eq!(state.elapsed_at(1_000_000 + 10_000_000), Some(10_050.0));
        let state = MediaState {
            rate: 0.0,
            ..playing()
        };
        assert_eq!(state.elapsed_at(1_001_000), Some(51.0));
    }

    #[test]
    fn progress_is_a_fraction() {
        let state = playing();
        assert_eq!(state.progress_at(1_000_000), Some(0.25));
        assert_eq!(state.progress_at(1_000_000 + 10_000_000), Some(1.0));
        let state = MediaState {
            duration: Some(0.0),
            ..playing()
        };
        assert_eq!(state.progress_at(1_000_000), None);
    }

    #[test]
    fn a_track_may_be_filled_in_later() {
        let song = playing();
        let early = MediaState {
            artist: String::new(),
            album: String::new(),
            ..playing()
        };
        assert!(early.same_track(&song) && song.same_track(&early));
        for other in [
            MediaState {
                title: "Other".into(),
                ..playing()
            },
            MediaState {
                artist: "Someone".into(),
                ..playing()
            },
        ] {
            assert!(!song.same_track(&other));
        }
    }

    #[test]
    fn has_content_needs_a_title() {
        assert!(playing().has_content());
        assert!(
            !MediaState {
                title: "  ".into(),
                ..playing()
            }
            .has_content()
        );
        assert!(!MediaState::unavailable().has_content());
    }

    #[test]
    fn can_be_sent_as_json() {
        let json = serde_json::to_string(&playing()).unwrap();
        assert_eq!(
            serde_json::from_str::<MediaState>(&json).unwrap(),
            playing()
        );
        let little: MediaState = serde_json::from_str(r#"{"title":"Song"}"#).unwrap();
        assert_eq!(little.title, "Song");
    }

    #[test]
    fn commands_are_tagged() {
        let json = serde_json::to_string(&MediaCommand::Seek { position: 12.5 }).unwrap();
        assert_eq!(json, r#"{"command":"seek","position":12.5}"#);
        let toggle: MediaCommand = serde_json::from_str(r#"{"command":"toggle"}"#).unwrap();
        assert_eq!(toggle, MediaCommand::Toggle);
    }

    fn song(title: &str) -> MediaState {
        MediaState {
            title: title.into(),
            album: String::new(),
            ..playing()
        }
    }

    fn picture(byte: u8) -> Option<Arc<[u8]>> {
        Some(vec![byte; 4].into())
    }

    fn shown(playing: &NowPlaying) -> Option<u8> {
        playing.artwork().map(|bytes| bytes[0])
    }

    #[test]
    fn artwork_that_comes_later_replaces_the_old_one() {
        let mut playing = NowPlaying::default();
        let first = playing.report(song("One"), picture(1), 0);
        assert!(first.track && first.artwork && first.any);
        let second = playing.report(song("Two"), None, 10_000);
        assert!(second.track && !second.artwork);
        assert_eq!(shown(&playing), Some(1), "it stays for a moment");
        assert!(!playing.settle(10_100));
        let third = playing.report(song("Two"), picture(2), 10_200);
        assert!(!third.track && third.artwork);
        assert_eq!(shown(&playing), Some(2));
        assert_eq!(playing.due(), None);
    }

    #[test]
    fn a_track_without_artwork_does_not_keep_the_old_one() {
        let mut playing = NowPlaying::default();
        playing.report(song("One"), picture(1), 0);
        playing.report(song("Two"), None, 10_000);
        assert_eq!(playing.due(), Some(10_000 + GRACE));
        assert!(playing.settle(10_000 + GRACE));
        assert_eq!(shown(&playing), None);
        assert!(!playing.settle(99_999), "only once");
    }

    #[test]
    fn reports_about_the_same_track_keep_its_artwork() {
        let mut playing = NowPlaying::default();
        playing.report(song("One"), picture(1), 0);
        let paused = MediaState {
            playing: false,
            ..song("One")
        };
        let changes = playing.report(paused.clone(), None, 500);
        assert!(changes.any && !changes.track && !changes.artwork);
        assert_eq!((shown(&playing), playing.due()), (Some(1), None));
        assert_eq!(playing.report(paused, picture(1), 600), Changes::default());
    }

    #[test]
    fn nothing_playing_has_no_artwork() {
        let mut playing = NowPlaying::default();
        playing.report(song("One"), picture(1), 0);
        let changes = playing.report(MediaState::unavailable(), None, 500);
        assert!(changes.artwork && !changes.track);
        assert_eq!(shown(&playing), None);
    }
}
