//! What to make of what players say.
//!
//! They say it in parts, late, or not at all. A title often comes before its
//! artwork, and until then the artwork of the last track is still there. The
//! position is only told once in a while.

use oriel_core::media::MediaState;
use std::hash::{DefaultHasher, Hash, Hasher};

/// When to look for artwork again after a new track, in milliseconds. Many
/// players have it later than the title, and not all of them say when.
const LOOKS: [u64; 4] = [200, 500, 1200, 3000];
/// How long a player may have no title, in milliseconds. Some have none for a
/// moment between two tracks.
const GAP: u64 = 500;
/// How often in a row a player that does not answer is asked again, and how long
/// after the last time, in milliseconds.
const TRIES: u32 = 5;
const AGAIN: u64 = 1000;
/// How far the position can be from where it was expected, in seconds, before it
/// is told again.
const DRIFT: f64 = 0.5;
/// Milliseconds from 1601, where the time of the system starts, to 1970.
const UNTIL_1970: i64 = 11_644_473_600_000;
/// Parts of a second that the system counts in.
const TICKS: f64 = 10_000_000.0;

/// What to tell the program: what plays, and the artwork if it is known.
pub(super) type Told = (MediaState, Option<Mark>);

/// What tells one artwork from another: its length, and a number made of its bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Mark(usize, u64);

impl Mark {
    pub fn of(bytes: &[u8]) -> Self {
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        Self(bytes.len(), hasher.finish())
    }
}

/// What a player says about the position, as the system has it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Timeline {
    pub start: i64,
    pub end: i64,
    pub position: i64,
    /// When the position was like this.
    pub updated: i64,
}

/// What a player says at one moment.
#[derive(Clone)]
pub(super) struct Seen {
    /// What it plays, without a position.
    pub state: MediaState,
    pub timeline: Timeline,
    /// The artwork, if it was looked at and there is some.
    pub artwork: Option<Mark>,
}

/// What was told so far, and what is still missing.
#[derive(Default)]
pub(super) struct Story {
    told: MediaState,
    /// The artwork of this track, once it is known.
    artwork: Option<Mark>,
    /// The last track before this one that had artwork.
    before: Option<(MediaState, Mark)>,
    timeline: Timeline,
    /// Where the person moved the track, and when.
    moved: Option<(f64, u64)>,
    /// When this track began to be told.
    since: u64,
    /// When a player was asked last.
    heard: u64,
    /// How often in a row it did not answer.
    silent: u32,
    /// Since when it has no title.
    blank: Option<u64>,
}

impl Story {
    /// Whether the artwork of what plays has to be looked at.
    pub fn wants_artwork(&self, state: &MediaState) -> bool {
        self.is_other(state) || self.artwork.is_none()
    }

    fn is_other(&self, state: &MediaState) -> bool {
        state.app_id != self.told.app_id || !state.same_track(&self.told)
    }

    /// There is no player any more.
    pub fn end(&mut self) -> Option<Told> {
        let was_there = std::mem::take(self).told.available;
        was_there.then(|| (MediaState::unavailable(), None))
    }

    /// Takes in what a player says at `now`, in unix milliseconds, or that it does
    /// not answer. Returns what is worth telling.
    pub fn hear(&mut self, seen: Option<Seen>, now: u64) -> Option<Told> {
        self.heard = now;
        let Some(Seen {
            mut state,
            timeline,
            artwork,
        }) = seen
        else {
            self.silent += 1;
            // Whether it still has no title, nobody knows.
            self.blank = None;
            return None;
        };
        self.silent = 0;
        let same_player = state.app_id == self.told.app_id;
        if !state.has_content() && self.told.has_content() && same_player {
            let since = *self.blank.get_or_insert(now);
            if now.saturating_sub(since) < GAP {
                return None;
            }
        }
        self.blank = None;
        if self.is_other(&state) {
            let last = self.artwork.take();
            if let Some(last) = last {
                self.before = Some((self.told.clone(), last));
            }
            self.since = now;
        }
        let new_artwork = artwork.is_some_and(|mark| self.take_artwork(&state, mark, now));
        self.locate(&mut state, timeline, now);
        if !new_artwork && !differs(&self.told, &state, now) {
            return None;
        }
        self.told = state.clone();
        Some((state, self.artwork))
    }

    /// Takes in artwork, unless it still seems to be that of the last track. Returns
    /// whether it is new.
    fn take_artwork(&mut self, state: &MediaState, artwork: Mark, now: u64) -> bool {
        if self.artwork == Some(artwork) {
            return false;
        }
        let old = self.before.as_ref().filter(|(_, old)| *old == artwork);
        let doubt = old.map_or(0, |(before, _)| doubt(before, state));
        if now.saturating_sub(self.since) < doubt {
            return false;
        }
        self.artwork = Some(artwork);
        true
    }

    /// Finds out where the track is at.
    fn locate(&mut self, state: &mut MediaState, timeline: Timeline, now: u64) {
        let length = (timeline.end - timeline.start) as f64 / TICKS;
        state.duration = (length > 0.0).then_some(length);
        let moved = self.moved.take();
        if timeline != self.timeline {
            self.timeline = timeline;
            if length <= 0.0 && timeline.position == 0 {
                return;
            }
            let updated = timeline.updated / 10_000 - UNTIL_1970;
            // Some do not say when that was.
            let known = u64::try_from(updated).is_ok_and(|updated| updated > 0);
            state.elapsed = Some((timeline.position - timeline.start) as f64 / TICKS);
            state.timestamp = Some(if known { now.min(updated as u64) } else { now });
        } else if let Some((position, time)) = moved {
            (state.elapsed, state.timestamp) = (Some(position), Some(time));
        } else if state.playing == self.told.playing && state.rate == self.told.rate {
            (state.elapsed, state.timestamp) = (self.told.elapsed, self.told.timestamp);
        } else {
            // It stopped or went on without saying where. That is where it was
            // expected to be by now.
            state.elapsed = self.told.elapsed_at(now);
            state.timestamp = state.elapsed.map(|_| now);
        }
    }

    /// The person moved the track to another position, in seconds. Not every player
    /// says that it is there.
    pub fn move_to(&mut self, position: f64, now: u64) {
        self.moved = Some((position, now));
    }

    /// When to look again, even if nobody says anything.
    pub fn due(&self) -> Option<u64> {
        // It may only have been busy.
        let again = (1..=TRIES).contains(&self.silent);
        let again = again.then_some(self.heard + AGAIN);
        let gap = self.blank.map(|since| since + GAP);
        let next = |look: &u64| self.since + look;
        let look = LOOKS.iter().map(next).find(|look| *look > self.heard);
        // Without a title, there is nothing to look for.
        let look = look.filter(|_| self.told.has_content() && self.artwork.is_none());
        again.into_iter().chain(gap).chain(look).min()
    }
}

/// For how long artwork that is the same as that of the last track may be a
/// leftover from it, in milliseconds.
fn doubt(before: &MediaState, now: &MediaState) -> u64 {
    let same = |one: &str, other: &str| !one.is_empty() && one == other;
    if same(&before.album, &now.album) {
        0
    } else if same(&before.artist, &now.artist) {
        LOOKS[1]
    } else {
        LOOKS[3]
    }
}

/// Whether the program should hear of this. It counts on by itself, so a position
/// that is where it was expected is not worth a word.
fn differs(told: &MediaState, state: &MediaState, now: u64) -> bool {
    let rest = |state: &MediaState| MediaState {
        elapsed: None,
        timestamp: None,
        ..state.clone()
    };
    let moved = match (told.elapsed_at(now), state.elapsed_at(now)) {
        (Some(told), Some(position)) => (told - position).abs() > DRIFT,
        (told, position) => told.is_some() != position.is_some(),
    };
    moved || rest(told) != rest(state)
}

/// Which player to show: the one that the system would control, unless it is
/// silent and another one begins. One that is only paused stays.
pub(super) fn choose(
    players: &[(u32, bool)],
    current: Option<u32>,
    started: Option<u32>,
    shown: Option<u32>,
) -> Option<u32> {
    let is_there = |number: &u32| players.iter().any(|(one, _)| one == number);
    let plays = |number: &u32| players.contains(&(*number, true));
    let any = players.iter().find(|(_, plays)| *plays);
    current
        .filter(plays)
        .or(started.filter(plays))
        .or(shown.filter(is_there))
        .or(any.map(|(number, _)| *number))
        .or(current.filter(is_there))
        .or(players.first().map(|(number, _)| *number))
}

/// Seconds as the system counts them.
pub(super) fn ticks(seconds: f64) -> i64 {
    (seconds * TICKS) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 1_700_000_000_000;

    fn track(title: &str, artist: &str, album: &str) -> MediaState {
        MediaState {
            available: true,
            playing: true,
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            app_id: "Player.exe".into(),
            rate: 1.0,
            ..Default::default()
        }
    }

    /// The position in seconds at a time, for a track of 200 seconds.
    fn at(position: i64, time: u64) -> Timeline {
        Timeline {
            start: 0,
            end: ticks(200.0),
            position: position * ticks(1.0),
            updated: (time as i64 + UNTIL_1970) * 10_000,
        }
    }

    fn seen(state: &MediaState, timeline: Timeline, artwork: &[u8]) -> Option<Seen> {
        Some(Seen {
            state: state.clone(),
            timeline,
            artwork: (!artwork.is_empty()).then(|| Mark::of(artwork)),
        })
    }

    /// Tells of a track that was heard with its artwork, before others.
    fn begun(state: &MediaState) -> Story {
        let mut story = Story::default();
        let told = story.hear(seen(state, at(0, START), b"old"), START);
        assert_eq!(told.unwrap().1, Some(Mark::of(b"old")));
        assert_eq!(story.due(), None, "nothing is missing");
        story
    }

    #[test]
    fn a_new_track_never_has_the_artwork_of_the_last_one() {
        let mut story = begun(&track("One", "Somebody", "First"));
        let (next, now) = (track("Two", "Other", "Second"), START + 1000);
        // The player has the title first, and still the old artwork.
        let told = story.hear(seen(&next, at(0, now), b"old"), now).unwrap();
        assert_eq!((told.0.title.as_str(), told.1), ("Two", None));
        assert!(story.wants_artwork(&next));
        assert_eq!(story.hear(seen(&next, at(0, now), b"old"), now + 200), None);
        let told = story.hear(seen(&next, at(0, now), b"new"), now + 700);
        assert_eq!(told.unwrap().1, Some(Mark::of(b"new")));
        // It is known now, and does not have to be looked at again.
        assert!(!story.wants_artwork(&next));
    }

    #[test]
    fn late_artwork_is_looked_for_but_not_for_ever() {
        let mut story = Story::default();
        assert_eq!(story.due(), None);
        let state = track("One", "Somebody", "First");
        let told = story.hear(seen(&state, at(0, START), b""), START);
        assert_eq!(told.unwrap().1, None);
        for look in LOOKS {
            assert_eq!(story.due(), Some(START + look));
            assert_eq!(
                story.hear(seen(&state, at(0, START), b""), START + look),
                None
            );
        }
        assert_eq!(story.due(), None, "nobody has to wake up any more");
    }

    #[test]
    fn tracks_can_have_the_same_artwork() {
        let first = track("One", "Somebody", "First");
        for (next, wait) in [
            (track("Two", "Somebody", "First"), 0),
            (track("Two", "Somebody", ""), LOOKS[1]),
            (track("Two", "Other", ""), LOOKS[3]),
        ] {
            let mut story = begun(&first);
            let mut told = story.hear(seen(&next, at(0, START), b"old"), START);
            if wait > 0 {
                assert_eq!(told.unwrap().1, None);
                let early = START + wait - 1;
                assert_eq!(story.hear(seen(&next, at(0, START), b"old"), early), None);
                told = story.hear(seen(&next, at(0, START), b"old"), START + wait);
            }
            assert_eq!(told.unwrap().1, Some(Mark::of(b"old")));
        }
    }

    #[test]
    fn the_position_is_only_told_when_it_is_a_surprise() {
        let state = track("One", "Somebody", "First");
        let mut story = Story::default();
        let told = story.hear(seen(&state, at(10, START), b"a"), START + 2000);
        assert_eq!(told.unwrap().0.elapsed_at(START + 2000), Some(12.0));
        let now = START + 5000;
        assert_eq!(story.hear(seen(&state, at(15, now), b"a"), now), None);
        let told = story.hear(seen(&state, at(60, now), b"a"), now).unwrap().0;
        assert_eq!((told.elapsed, told.duration), (Some(60.0), Some(200.0)));
    }

    #[test]
    fn a_player_may_stop_without_saying_where() {
        let mut state = track("One", "Somebody", "First");
        let mut story = begun(&state);
        let said = at(0, START);
        state.playing = false;
        let told = story
            .hear(seen(&state, said, b""), START + 30_000)
            .unwrap()
            .0;
        assert_eq!(told.elapsed_at(START + 90_000), Some(30.0));
        state.playing = true;
        let told = story
            .hear(seen(&state, said, b""), START + 90_000)
            .unwrap()
            .0;
        assert_eq!(told.elapsed_at(START + 91_000), Some(31.0));
        // The person goes to another position, and the player does not say so.
        story.move_to(100.0, START + 92_000);
        let told = story
            .hear(seen(&state, said, b""), START + 92_010)
            .unwrap()
            .0;
        assert_eq!(told.elapsed_at(START + 93_000), Some(101.0));
    }

    #[test]
    fn players_without_a_position_have_none() {
        let state = track("Radio", "", "");
        let mut story = Story::default();
        let silent = Timeline::default();
        let told = story.hear(seen(&state, silent, b""), START).unwrap().0;
        assert_eq!((told.duration, told.elapsed), (None, None));
        // One that does not say when it was there is there now.
        let mut vague = at(10, START);
        vague.updated = 0;
        let told = story.hear(seen(&state, vague, b""), START).unwrap().0;
        assert_eq!((told.elapsed, told.timestamp), (Some(10.0), Some(START)));
    }

    #[test]
    fn a_gap_between_two_tracks_is_not_shown() {
        let mut story = begun(&track("One", "Somebody", "First"));
        let (nothing, now) = (track("", "", ""), START + 1000);
        assert_eq!(story.hear(seen(&nothing, at(0, now), b""), now), None);
        assert_eq!(story.due(), Some(now + GAP));
        let next = track("Two", "Somebody", "First");
        let told = story.hear(seen(&next, at(0, now), b"new"), now + 300);
        assert_eq!(told.unwrap().0.title, "Two");
        // A long one is.
        let now = now + 10_000;
        assert_eq!(story.hear(seen(&nothing, at(0, now), b""), now), None);
        let told = story.hear(seen(&nothing, at(0, now), b""), now + GAP);
        assert!(!told.unwrap().0.has_content());
        assert_eq!(story.due(), None);
    }

    #[test]
    fn a_player_that_does_not_answer_is_asked_again_but_not_for_ever() {
        let mut story = begun(&track("One", "Somebody", "First"));
        // It has just ended a track.
        let (nothing, mut now) = (track("", "", ""), START + 1000);
        assert_eq!(story.hear(seen(&nothing, at(0, now), b""), now), None);
        for _ in 0..=TRIES {
            let due = story.due().unwrap();
            assert!(due > now, "it would be asked without a pause");
            now = due;
            assert_eq!(story.hear(None, now), None);
        }
        assert_eq!(story.due(), None, "it hangs");
        let next = track("Two", "Somebody", "First");
        let told = story.hear(seen(&next, at(0, now), b"new"), now);
        assert_eq!(told.unwrap().0.title, "Two");
        assert_eq!(story.due(), None);
    }

    #[test]
    fn the_end_is_told_once() {
        let mut story = begun(&track("One", "Somebody", "First"));
        assert_eq!(story.end(), Some((MediaState::unavailable(), None)));
        assert_eq!(story.end(), None);
        assert_eq!(story.hear(None, START), None, "it did not answer");
    }

    #[test]
    fn the_player_that_is_heard_is_shown() {
        let (on, off) = (true, false);
        assert_eq!(choose(&[], Some(1), None, Some(1)), None);
        // At first, one that plays.
        assert_eq!(choose(&[(1, off), (2, on)], Some(1), None, None), Some(2));
        assert_eq!(choose(&[(1, off), (2, off)], Some(2), None, None), Some(2));
        // The one that is paused can be started again, also while another plays.
        let paused = [(1, off), (2, on)];
        assert_eq!(choose(&paused, Some(1), None, Some(1)), Some(1));
        assert_eq!(choose(&paused, Some(1), Some(2), Some(1)), Some(2));
        // The system knows best which one is in use.
        assert_eq!(choose(&[(1, on), (2, on)], Some(2), None, Some(1)), Some(2));
        assert_eq!(choose(&[(2, off)], None, None, Some(1)), Some(2));
    }
}
