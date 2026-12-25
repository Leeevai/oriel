//! Reads calendar files, the kind that ends in `.ics`.

use super::{Event, links, rule::Rule};
use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

/// How far clocks here are ahead of UTC at a time in UTC, in seconds.
pub type Offset<'a> = &'a dyn Fn(NaiveDateTime) -> i32;

/// Finds what happens in some time, also if it happens again and again.
pub fn read(text: &str, range: &Range<NaiveDate>, offset: Offset) -> Vec<Event> {
    let mut file = File::parse(text);
    let entries = std::mem::take(&mut file.entries);
    let here = |when: &When| file.here(when, offset);
    // Single times of something that repeats can be written down on their own.
    let changed: HashSet<(&str, NaiveDateTime)> = entries
        .iter()
        .filter_map(|entry| Some((entry.uid.as_str(), here(entry.replaces.as_ref()?))))
        .collect();
    let from = range.start.and_time(NaiveTime::MIN);
    let to = range.end.and_time(NaiveTime::MIN);
    let mut events = Vec::new();
    for entry in &entries {
        let Some(start) = entry.start.as_ref().filter(|_| !entry.cancelled) else {
            continue;
        };
        let all_day = start.zone == Zone::Day;
        let begin = here(start);
        let end = entry.end.as_ref().map(here);
        let length = end.map(|end| end - begin).or(entry.length);
        let shortest = if all_day {
            TimeDelta::days(1)
        } else {
            TimeDelta::zero()
        };
        let length = length.unwrap_or(shortest).max(shortest);
        let except: HashSet<NaiveDateTime> = entry.except.iter().map(here).collect();
        let is_left_out = |time: NaiveDateTime| {
            let is_changed = || changed.contains(&(entry.uid.as_str(), time));
            except.contains(&time) || entry.replaces.is_none() && is_changed()
        };
        let mut add = |time: NaiveDateTime| {
            let end = time.checked_add_signed(length).unwrap_or(time);
            let is_seen = time < to && (end > from || time >= from);
            if is_seen && !is_left_out(time) {
                events.push(Event {
                    title: entry.title.clone(),
                    start: time,
                    end,
                    all_day,
                    place: entry.place.clone(),
                    link: entry.link(),
                    color: file.color,
                });
            }
        };
        let Some(rule) = &entry.rule else {
            add(begin);
            entry.more.iter().map(here).for_each(&mut add);
            continue;
        };
        let last = rule
            .until
            .as_deref()
            .and_then(|until| When::read(until, ""));
        let time_of = |date: NaiveDate| When {
            time: date.and_time(start.time.time()),
            zone: start.zone.clone(),
        };
        for date in rule.dates(start.time.date()) {
            let time = here(&time_of(date));
            let is_over = last.as_ref().is_some_and(|last| match last.zone {
                Zone::Day => date > last.time.date(),
                _ => time > here(last),
            });
            if is_over || time >= to {
                break;
            }
            add(time);
        }
        entry.more.iter().map(here).for_each(&mut add);
    }
    events
}

/// By which clock a time is meant.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Zone {
    /// None: it is a whole day.
    Day,
    Utc,
    /// The one of whoever reads it.
    Here,
    /// One that the file describes under this name.
    Named(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct When {
    time: NaiveDateTime,
    zone: Zone,
}

impl When {
    /// Reads `20261225`, `20261225T183000` or `20261225T173000Z`.
    fn read(value: &str, zone: &str) -> Option<Self> {
        let value = value.trim();
        let number = |range: Range<usize>| value.get(range)?.parse().ok();
        let date = NaiveDate::from_ymd_opt(
            i32::try_from(number(0..4)?).ok()?,
            number(4..6)?,
            number(6..8)?,
        )?;
        if value.len() == 8 {
            return Some(Self {
                time: date.and_time(NaiveTime::MIN),
                zone: Zone::Day,
            });
        }
        let is_time = value.as_bytes().get(8) == Some(&b'T');
        // A minute can have a second too many, which clocks here do not know.
        let second = number(13..15).unwrap_or(0).min(59);
        let time = date.and_hms_opt(number(9..11)?, number(11..13)?, second)?;
        let zone = match (value.ends_with('Z'), zone) {
            (true, _) => Zone::Utc,
            (false, "") => Zone::Here,
            (false, name) => Zone::Named(name.to_owned()),
        };
        is_time.then_some(Self { time, zone })
    }
}

/// A change of the clocks somewhere.
#[derive(Debug, Default)]
struct Shift {
    /// The first time it was made, on the clock before it.
    start: NaiveDateTime,
    /// How far clocks are ahead of UTC before and after, in seconds.
    from: i32,
    to: i32,
    rule: Option<Rule>,
    more: Vec<NaiveDateTime>,
}

impl Shift {
    /// The last time it was made until `time`.
    fn last(&self, time: NaiveDateTime) -> Option<NaiveDateTime> {
        let start = self.start.date();
        let in_year = |year| self.rule.as_ref()?.in_year(year, start);
        let until = self.rule.as_ref().and_then(|rule| rule.until.as_deref());
        let until = until.and_then(|until| When::read(until, ""));
        let year = chrono::Datelike::year(&time);
        let by_rule = [year - 1, year]
            .into_iter()
            .filter_map(in_year)
            .flatten()
            .map(|date| date.and_time(self.start.time()))
            // The end is in UTC, which is close enough for changes months apart.
            .filter(|at| {
                until
                    .as_ref()
                    .is_none_or(|until| *at <= until.time + TimeDelta::days(1))
            });
        let times = by_rule.chain(self.more.iter().copied()).chain([self.start]);
        times.filter(|at| *at <= time && *at >= self.start).max()
    }
}

/// Something that happens, before anything is worked out.
#[derive(Debug, Default)]
struct Entry {
    uid: String,
    title: String,
    place: String,
    about: String,
    url: String,
    /// Where a call takes place, if the file says so.
    call: String,
    start: Option<When>,
    end: Option<When>,
    length: Option<TimeDelta>,
    rule: Option<Rule>,
    /// More times at which it happens.
    more: Vec<When>,
    except: Vec<When>,
    /// The time that this one replaces, of something that repeats.
    replaces: Option<When>,
    cancelled: bool,
}

impl Entry {
    fn link(&self) -> String {
        if !self.call.is_empty() {
            return self.call.clone();
        }
        let call = [&self.place, &self.url, &self.about]
            .into_iter()
            .find_map(|text| links::call(text));
        call.unwrap_or(&self.url).to_owned()
    }

    fn take(&mut self, line: &Line) {
        let when = || When::read(line.value, line.parameter("TZID").unwrap_or_default());
        let text = || plain(line.value);
        match line.name.as_str() {
            "UID" => self.uid = line.value.to_owned(),
            "SUMMARY" => self.title = text().trim().to_owned(),
            "LOCATION" => self.place = text().trim().to_owned(),
            "DESCRIPTION" => self.about = text(),
            "URL" => self.url = line.value.trim().to_owned(),
            "CONFERENCE" | "X-GOOGLE-CONFERENCE" | "X-MICROSOFT-SKYPETEAMSMEETINGURL" => {
                self.call = line.value.trim().to_owned();
            }
            "DTSTART" => self.start = when(),
            "DTEND" => self.end = when(),
            "DURATION" => self.length = length(line.value),
            "RRULE" => self.rule = Rule::parse(line.value),
            "RDATE" => self.more.extend(line.times()),
            "EXDATE" => self.except.extend(line.times()),
            "RECURRENCE-ID" => self.replaces = when(),
            "STATUS" => self.cancelled = line.value.trim() == "CANCELLED",
            _ => {}
        }
    }
}

#[derive(Default)]
struct File {
    entries: Vec<Entry>,
    zones: HashMap<String, Vec<Shift>>,
    color: Option<[u8; 3]>,
}

impl File {
    fn parse(text: &str) -> Self {
        let mut file = Self::default();
        let mut inside: Vec<String> = Vec::new();
        let mut zone = (String::new(), Vec::new());
        for text in unfold(text) {
            let Some(line) = Line::read(&text) else {
                continue;
            };
            let part = inside.last().map_or("", String::as_str);
            match (part, line.name.as_str()) {
                (_, "BEGIN") => {
                    let name = line.value.trim().to_uppercase();
                    match name.as_str() {
                        "VEVENT" => file.entries.push(Entry::default()),
                        "VTIMEZONE" => zone = Default::default(),
                        "STANDARD" | "DAYLIGHT" => zone.1.push(Shift::default()),
                        _ => {}
                    }
                    inside.push(name);
                }
                (_, "END") => {
                    if part == "VTIMEZONE" {
                        let (name, shifts) = std::mem::take(&mut zone);
                        file.zones.insert(name, shifts);
                    }
                    inside.pop();
                }
                ("VEVENT", _) => {
                    if let Some(entry) = file.entries.last_mut() {
                        entry.take(&line);
                    }
                }
                ("VTIMEZONE", "TZID") => line.value.trim().clone_into(&mut zone.0),
                ("STANDARD" | "DAYLIGHT", name) => {
                    let Some(shift) = zone.1.last_mut() else {
                        continue;
                    };
                    match name {
                        "DTSTART" => {
                            shift.start = When::read(line.value, "").unwrap_or_default().time;
                        }
                        "TZOFFSETFROM" => shift.from = distance(line.value).unwrap_or_default(),
                        "TZOFFSETTO" => shift.to = distance(line.value).unwrap_or_default(),
                        "RRULE" => shift.rule = Rule::parse(line.value),
                        "RDATE" => shift.more.extend(line.times().map(|when| when.time)),
                        _ => {}
                    }
                }
                ("VCALENDAR", "X-APPLE-CALENDAR-COLOR" | "COLOR") => {
                    file.color = color(line.value).or(file.color);
                }
                _ => {}
            }
        }
        file
    }

    /// The time that clocks here show then.
    fn here(&self, when: &When, offset: Offset) -> NaiveDateTime {
        let utc = match &when.zone {
            Zone::Day | Zone::Here => return when.time,
            Zone::Utc => when.time,
            Zone::Named(name) => {
                let shifts = self.zones.get(name).map_or(&[][..], Vec::as_slice);
                let past = shifts
                    .iter()
                    .filter_map(|shift| Some((shift.last(when.time)?, shift.to)));
                let first = || shifts.iter().min_by_key(|shift| shift.start);
                let ahead = past.max_by_key(|(at, _)| *at).map(|(_, to)| to);
                // Without a description, it is taken for the clock here.
                let Some(ahead) = ahead.or_else(|| Some(first()?.from)) else {
                    return when.time;
                };
                when.time - TimeDelta::seconds(ahead.into())
            }
        };
        utc + TimeDelta::seconds(offset(utc).into())
    }
}

impl Default for When {
    fn default() -> Self {
        Self {
            time: NaiveDateTime::default(),
            zone: Zone::Here,
        }
    }
}

/// One line: what it is about, more about that, and what it says.
struct Line<'a> {
    name: String,
    parameters: &'a str,
    value: &'a str,
}

impl<'a> Line<'a> {
    fn read(text: &'a str) -> Option<Self> {
        let mut quoted = false;
        let colon = text.find(|sign| {
            quoted ^= sign == '"';
            sign == ':' && !quoted
        })?;
        let (about, value) = (&text[..colon], &text[colon + 1..]);
        let (name, parameters) = about.split_once(';').unwrap_or((about, ""));
        Some(Self {
            name: name.trim().to_uppercase(),
            parameters,
            value,
        })
    }

    fn parameter(&self, name: &str) -> Option<&'a str> {
        let mut quoted = false;
        let mut parts = self.parameters.split(|sign| {
            quoted ^= sign == '"';
            sign == ';' && !quoted
        });
        parts.find_map(|part| {
            let (known, value) = part.split_once('=')?;
            let is_one = known.trim().eq_ignore_ascii_case(name);
            is_one.then(|| value.trim().trim_matches('"'))
        })
    }

    /// The times in a list of them.
    fn times(&self) -> impl Iterator<Item = When> + use<'a> {
        let zone = self.parameter("TZID").unwrap_or_default();
        let items = self.value.split(',');
        // Of a time and how long it takes, only the time counts.
        items.filter_map(move |item| When::read(item.split('/').next()?, zone))
    }
}

/// Puts lines together again that were cut to be short.
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.to_owned()),
        }
    }
    lines
}

/// Text without the signs that were put into it for the file.
fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut signs = text.chars();
    while let Some(sign) = signs.next() {
        match sign {
            '\\' => match signs.next() {
                Some('n' | 'N') => plain.push('\n'),
                Some(sign) => plain.push(sign),
                None => {}
            },
            sign => plain.push(sign),
        }
    }
    plain
}

/// Reads a length such as `PT1H30M` or `P1D`.
fn length(text: &str) -> Option<TimeDelta> {
    let text = text.trim();
    let (back, text) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.trim_start_matches('+')),
    };
    let mut seconds = 0_i64;
    let mut number = 0_i64;
    for sign in text.strip_prefix('P')?.chars() {
        let unit = match sign {
            '0'..='9' => {
                let digit = i64::from(sign as u8 - b'0');
                number = number.checked_mul(10)?.checked_add(digit)?;
                continue;
            }
            'T' => 0,
            'W' => 7 * 86_400,
            'D' => 86_400,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        seconds = seconds.checked_add(number.checked_mul(unit)?)?;
        number = 0;
    }
    TimeDelta::try_seconds(if back { -seconds } else { seconds })
}

/// Reads how far clocks are ahead, such as `+0100` or `-053000`, in seconds.
fn distance(text: &str) -> Option<i32> {
    let (sign, digits) = text.trim().split_at_checked(1)?;
    let part = |at: usize| digits.get(at..at + 2)?.parse::<i32>().ok();
    let seconds = part(0)? * 3600 + part(2)? * 60 + part(4).unwrap_or(0);
    match sign {
        "+" => Some(seconds),
        "-" => Some(-seconds),
        _ => None,
    }
}

fn color(text: &str) -> Option<[u8; 3]> {
    let digits = text.trim().strip_prefix('#')?;
    let part = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW_YORK: &str = "BEGIN:VTIMEZONE\r\nTZID:America/New_York\r\n\
        BEGIN:DAYLIGHT\r\nTZOFFSETFROM:-0500\r\nTZOFFSETTO:-0400\r\n\
        DTSTART:20070311T020000\r\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU\r\nEND:DAYLIGHT\r\n\
        BEGIN:STANDARD\r\nTZOFFSETFROM:-0400\r\nTZOFFSETTO:-0500\r\n\
        DTSTART:20071104T020000\r\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU\r\nEND:STANDARD\r\n\
        END:VTIMEZONE\r\n";

    /// What a file with these events says for a winter, seen from Paris.
    fn events(events: &str) -> Vec<Event> {
        let text = format!(
            "BEGIN:VCALENDAR\r\nX-APPLE-CALENDAR-COLOR:#1BADF8FF\r\n{NEW_YORK}{events}END:VCALENDAR\r\n"
        );
        let day = |year, month, day| NaiveDate::from_ymd_opt(year, month, day).unwrap();
        read(&text, &(day(2026, 10, 1)..day(2027, 4, 1)), &paris)
    }

    fn paris(utc: NaiveDateTime) -> i32 {
        let winter = NaiveDate::from_ymd_opt(2026, 10, 25).unwrap();
        let summer = NaiveDate::from_ymd_opt(2027, 3, 28).unwrap();
        let is_winter = (winter..summer).contains(&utc.date());
        if is_winter { 3600 } else { 7200 }
    }

    fn starts(events: &[Event]) -> Vec<String> {
        events.iter().map(|event| event.start.to_string()).collect()
    }

    #[test]
    fn an_event_says_what_and_when() {
        let found = events(
            "BEGIN:VEVENT\r\nUID:1\r\nSUMMARY:Dinner\\, with\r\n  friends\r\n\
             DTSTART:20261225T173000Z\r\nDTEND:20261225T190000Z\r\n\
             LOCATION:4 Rue Haute\\nParis\r\nDESCRIPTION:Bring wine\r\n\
             BEGIN:VALARM\r\nDESCRIPTION:No\r\nTRIGGER:-PT5M\r\nEND:VALARM\r\nEND:VEVENT\r\n",
        );
        let [dinner] = found.as_slice() else {
            panic!("{found:?}");
        };
        assert_eq!(dinner.title, "Dinner, with friends");
        assert_eq!(dinner.place, "4 Rue Haute\nParis");
        assert_eq!(dinner.start.to_string(), "2026-12-25 18:30:00");
        assert_eq!(dinner.end.to_string(), "2026-12-25 20:00:00");
        assert_eq!(dinner.color, Some([0x1B, 0xAD, 0xF8]));
        assert!(!dinner.all_day && !dinner.is_call());
    }

    #[test]
    fn whole_days_last_until_the_next_one() {
        let found = events(
            "BEGIN:VEVENT\nDTSTART;VALUE=DATE:20261224\nDTEND;VALUE=DATE:20261227\nEND:VEVENT\n\
             BEGIN:VEVENT\nDTSTART;VALUE=DATE:20270101\nSUMMARY:New Year\nEND:VEVENT\n",
        );
        assert!(found.iter().all(|event| event.all_day));
        assert_eq!(found[0].end.to_string(), "2026-12-27 00:00:00");
        assert_eq!(found[1].end.to_string(), "2027-01-02 00:00:00");
    }

    #[test]
    fn times_somewhere_else_are_worked_out() {
        // Europe and America change their clocks on different days.
        let found = events(
            "BEGIN:VEVENT\nDTSTART;TZID=America/New_York:20261020T090000\nDURATION:PT45M\n\
             RRULE:FREQ=WEEKLY;UNTIL=20261110T140000Z\nEND:VEVENT\n",
        );
        let expected = [
            "2026-10-20 15:00:00",
            "2026-10-27 14:00:00",
            "2026-11-03 15:00:00",
            "2026-11-10 15:00:00",
        ];
        assert_eq!(starts(&found), expected);
        assert_eq!(found[3].end.to_string(), "2026-11-10 15:45:00");
        // A zone that is not described, or none at all, is the one here.
        let found = events(
            "BEGIN:VEVENT\nDTSTART;TZID=\"Mars: north\":20261225T090000\nEND:VEVENT\n\
             BEGIN:VEVENT\nDTSTART:20261225T100000\nEND:VEVENT\n",
        );
        assert_eq!(
            starts(&found),
            ["2026-12-25 09:00:00", "2026-12-25 10:00:00"]
        );
    }

    #[test]
    fn single_times_can_be_left_out_or_moved() {
        let found = events(
            "BEGIN:VEVENT\nUID:a\nSUMMARY:Yoga\nDTSTART;TZID=America/New_York:20261201T120000\n\
             RRULE:FREQ=DAILY;COUNT=5\nEXDATE;TZID=America/New_York:20261202T120000,20261203T120000\n\
             END:VEVENT\n\
             BEGIN:VEVENT\nUID:a\nSUMMARY:Yoga outside\nRECURRENCE-ID:20261204T170000Z\n\
             DTSTART:20261204T080000Z\nEND:VEVENT\n\
             BEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20261205T170000Z\nDTSTART:20261205T170000Z\n\
             STATUS:CANCELLED\nEND:VEVENT\n",
        );
        let titles: Vec<_> = found.iter().map(|event| event.title.as_str()).collect();
        assert_eq!(titles, ["Yoga", "Yoga outside"]);
        assert_eq!(
            starts(&found),
            ["2026-12-01 18:00:00", "2026-12-04 09:00:00"]
        );
    }

    #[test]
    fn only_what_is_near_is_found() {
        let found = events(
            "BEGIN:VEVENT\nDTSTART:20200101T100000Z\nRRULE:FREQ=MONTHLY\nEND:VEVENT\n\
             BEGIN:VEVENT\nDTSTART:20260930T100000Z\nDTEND:20261001T100000Z\nEND:VEVENT\n\
             BEGIN:VEVENT\nDTSTART:20270401T100000Z\nEND:VEVENT\n\
             BEGIN:VEVENT\nSUMMARY:Without a time\nEND:VEVENT\n",
        );
        assert_eq!(found.len(), 7, "{found:?}");
        assert_eq!(found[0].start.to_string(), "2026-10-01 12:00:00");
        assert_eq!(found[6].start.to_string(), "2026-09-30 12:00:00");
    }

    #[test]
    fn calls_are_found() {
        let found = events(
            "BEGIN:VEVENT\nDTSTART:20261225T100000Z\nURL:https://example.com/event\n\
             DESCRIPTION:Join: https://meet.google.com/abc-defg-hij\\nBye\nEND:VEVENT\n\
             BEGIN:VEVENT\nDTSTART:20261225T100000Z\nURL:https://example.com/event\nEND:VEVENT\n\
             BEGIN:VEVENT\nDTSTART:20261225T100000Z\n\
             X-GOOGLE-CONFERENCE:https://meet.google.com/xyz\nEND:VEVENT\n",
        );
        let links: Vec<_> = found.iter().map(|event| event.link.as_str()).collect();
        let call = "https://meet.google.com/abc-defg-hij";
        let expected = [
            call,
            "https://example.com/event",
            "https://meet.google.com/xyz",
        ];
        assert_eq!(links, expected);
        assert!(found[0].is_call() && !found[1].is_call());
    }

    #[test]
    fn broken_files_do_no_harm() {
        for text in [
            "",
            "BEGIN:VEVENT",
            "END:VEVENT\nDTSTART:x",
            "BEGIN:VEVENT\nDTSTART:20261399T999999\nDTEND:2\nDURATION:P999999999999D\nRRULE:X\n",
            "BEGIN:VEVENT\nDTSTART:20261225T1Z\nDTSTART:ééééééééé\nEND:VEVENT",
            "BEGIN:DAYLIGHT\nTZOFFSETTO:é\nEND:DAYLIGHT\nEND:VTIMEZONE\nEND:X\nEND:Y",
        ] {
            assert!(events(text).is_empty(), "{text}");
        }
        assert_eq!(length("P1DT2H3M4S").unwrap().num_seconds(), 93_784);
        assert_eq!(length("-PT15M").unwrap().num_seconds(), -900);
        assert_eq!(length("P2W").unwrap().num_days(), 14);
        assert_eq!(distance("-053000"), Some(-19_800));
        assert_eq!(distance("+0100"), Some(3600));
    }
}
