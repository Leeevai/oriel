//! The now-playing model shared with the frontend.

use serde::{Deserialize, Serialize};

/// Everything the UI needs to draw the player.
///
/// `elapsed` is the position at `timestamp` (unix milliseconds). The UI and
/// [`MediaState::elapsed_at`] interpolate from there, so the backend never
/// has to poll the player for the position.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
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
    /// Identifier of the current artwork, if any. The bytes travel separately
    /// as an [`Artwork`] so that state updates stay small.
    pub artwork_id: Option<String>,
    /// Identifier of the current track, used to detect track changes.
    pub track_id: String,
}

/// Artwork bytes for the track identified by `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artwork {
    pub id: String,
    /// MIME type, e.g. `image/jpeg`.
    pub mime: String,
    /// Base64-encoded image bytes.
    pub data: String,
}

impl Artwork {
    /// The artwork as a `data:` URL the frontend can hand straight to an `<img>`.
    pub fn data_url(&self) -> String {
        format!("data:{};base64,{}", self.mime, self.data)
    }
}

/// A transport command sent from the UI to the current player.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "camelCase")]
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

    /// Whether `other` describes the same track as `self`.
    pub fn same_track(&self, other: &MediaState) -> bool {
        if !self.track_id.is_empty() || !other.track_id.is_empty() {
            return self.track_id == other.track_id;
        }
        self.title == other.title && self.artist == other.artist && self.album == other.album
    }

    /// Whether there is anything worth showing: a player with a title.
    pub fn has_content(&self) -> bool {
        self.available && !self.title.trim().is_empty()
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
            track_id: "t1".into(),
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
    fn same_track_prefers_identifiers() {
        let a = playing();
        let mut b = playing();
        b.title = "Other".into();
        assert!(a.same_track(&b));
        b.track_id = "t2".into();
        assert!(!a.same_track(&b));
        let mut c = playing();
        c.track_id.clear();
        let mut d = c.clone();
        assert!(c.same_track(&d));
        d.artist = "Someone".into();
        assert!(!c.same_track(&d));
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
    fn serializes_in_camel_case() {
        let json = serde_json::to_string(&playing()).unwrap();
        assert!(json.contains("\"appId\""));
        assert!(json.contains("\"artworkId\":null"));
        let back: MediaState = serde_json::from_str(&json).unwrap();
        assert_eq!(back, playing());
    }

    #[test]
    fn commands_are_tagged() {
        let json = serde_json::to_string(&MediaCommand::Seek { position: 12.5 }).unwrap();
        assert_eq!(json, r#"{"command":"seek","position":12.5}"#);
        let toggle: MediaCommand = serde_json::from_str(r#"{"command":"toggle"}"#).unwrap();
        assert_eq!(toggle, MediaCommand::Toggle);
    }

    #[test]
    fn artwork_builds_a_data_url() {
        let art = Artwork {
            id: "x".into(),
            mime: "image/png".into(),
            data: "AAAA".into(),
        };
        assert_eq!(art.data_url(), "data:image/png;base64,AAAA");
    }
}
