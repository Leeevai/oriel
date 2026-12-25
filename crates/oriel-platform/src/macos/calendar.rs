//! The events of the Calendar app, which the person has to allow first.

use crate::{Message, Proxy, camera::lock, offset_at};
use block2::RcBlock;
use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use objc2::{
    msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, Bool, ProtocolObject},
};
use objc2_app_kit::{NSColor, NSColorSpace};
use objc2_event_kit::{
    EKAuthorizationStatus, EKEntityType, EKEvent, EKEventStatus, EKEventStore,
    EKEventStoreChangedNotification, EKParticipantStatus,
};
use objc2_foundation::{
    NSBundle, NSDate, NSError, NSNotification, NSNotificationCenter, NSObjectProtocol, NSString,
    ns_string,
};
use oriel_core::calendar::{self, Access, Event};
use std::{
    ops::Range,
    ptr::NonNull,
    sync::{
        Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::Duration,
};

/// When calendars are synchronised, many changes come one after the other. This is
/// how long to wait for the others.
const SETTLE: Duration = Duration::from_secs(1);

/// What became of the question since Oriel runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Question {
    Unasked,
    /// It is on the screen.
    Asked,
    /// It was answered, with yes or no.
    Answered(bool),
}

static QUESTION: Mutex<Question> = Mutex::new(Question::Unasked);

/// Whether the calendar can be read.
fn access() -> Access {
    let status = unsafe { EKEventStore::authorizationStatusForEntityType(EKEntityType::Event) };
    judge(status, *lock(&QUESTION), can_ask())
}

fn judge(status: EKAuthorizationStatus, question: Question, can_ask: bool) -> Access {
    match (status, question) {
        (EKAuthorizationStatus::FullAccess, _) => Access::Granted,
        // After an update, the system asks once more. Until the next start it goes on
        // saying that it did not, so the answer has to be remembered.
        (EKAuthorizationStatus::NotDetermined, Question::Answered(true)) => Access::Granted,
        (EKAuthorizationStatus::NotDetermined, Question::Asked) => Access::Asked,
        (EKAuthorizationStatus::NotDetermined, Question::Unasked) if can_ask => Access::Unasked,
        (EKAuthorizationStatus::NotDetermined, Question::Unasked) => Access::Missing,
        _ => Access::Denied,
    }
}

/// The system ends programs that ask without giving a reason. It is in the bundle,
/// which a program that was only just built does not have.
fn can_ask() -> bool {
    let key = ns_string!("NSCalendarsFullAccessUsageDescription");
    NSBundle::mainBundle()
        .objectForInfoDictionaryKey(key)
        .is_some()
}

/// Finds out whether the calendar can be read. The system takes a while to say.
pub(crate) fn check(proxy: Proxy) {
    thread::Builder::new()
        .name("calendar access".into())
        .spawn(move || {
            if matches!(*lock(&QUESTION), Question::Answered(_)) {
                // They may have changed their mind in the settings of the system. It
                // says so without asking them again.
                request(proxy);
            } else {
                proxy.send(Message::CalendarAccess(access()));
            }
        })
        .ok();
}

/// Asks the person whether the calendar can be read, unless they have said so before.
pub(crate) fn ask(proxy: Proxy) {
    let can_ask = can_ask();
    if can_ask {
        *lock(&QUESTION) = Question::Asked;
    }
    proxy.send(Message::CalendarAccess(access()));
    if can_ask {
        request(proxy);
    }
}

fn request(proxy: Proxy) {
    let store = unsafe { EKEventStore::new() };
    let asking = store.clone();
    let done = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
        // It has to be there until they have answered.
        let _ = &asking;
        *lock(&QUESTION) = Question::Answered(granted.as_bool());
        proxy.send(Message::CalendarAccess(access()));
    });
    unsafe { store.requestFullAccessToEventsWithCompletion(RcBlock::as_ptr(&done)) };
}

enum Order {
    Read(Range<NaiveDate>),
    /// Something is different in the calendar.
    Changed,
    Stop,
}

/// Reads the calendar on a thread of its own, which sleeps until there is a change.
pub(crate) struct Watcher {
    orders: Sender<Order>,
}

impl Watcher {
    pub fn start(proxy: Proxy) -> Self {
        let (orders, inbox) = channel();
        let changes = orders.clone();
        thread::Builder::new()
            .name("calendar".into())
            .spawn(move || work(&inbox, changes, &proxy))
            .ok();
        Self { orders }
    }

    /// Reads what happens on these days, now and after every change.
    pub fn read(&self, days: Range<NaiveDate>) {
        self.orders.send(Order::Read(days)).ok();
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.orders.send(Order::Stop).ok();
    }
}

fn work(inbox: &Receiver<Order>, changes: Sender<Order>, proxy: &Proxy) {
    let store = unsafe { EKEventStore::new() };
    let _listener = Listener::new(changes);
    let mut days = None;
    while let Ok(order) = inbox.recv() {
        if matches!(order, Order::Changed) {
            thread::sleep(SETTLE);
        }
        // Whatever else was asked meanwhile is answered with it.
        for order in std::iter::once(order).chain(inbox.try_iter()) {
            match order {
                Order::Read(new) => days = Some(new),
                Order::Changed => {}
                Order::Stop => return,
            }
        }
        let Some(days) = &days else {
            continue;
        };
        autoreleasepool(|_| {
            let access = access();
            proxy.send(Message::CalendarAccess(access));
            if access == Access::Granted {
                // It may have been opened when it could not be read yet.
                unsafe { store.reset() };
                proxy.send(Message::Calendar(read(&store, days)));
            }
        });
    }
}

/// Listens for changes, until it is dropped.
struct Listener {
    center: Retained<NSNotificationCenter>,
    token: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl Listener {
    fn new(changes: Sender<Order>) -> Self {
        let center = NSNotificationCenter::defaultCenter();
        let block = RcBlock::new(move |_: NonNull<NSNotification>| {
            changes.send(Order::Changed).ok();
        });
        let token = unsafe {
            let name = EKEventStoreChangedNotification;
            center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
        };
        Self { center, token }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let observer: &AnyObject = self.token.as_ref();
        unsafe { self.center.removeObserver(observer) };
    }
}

fn read(store: &EKEventStore, days: &Range<NaiveDate>) -> Vec<Event> {
    // By which clock the far ends are meant does not matter.
    let date = |day: NaiveDate| {
        let midnight = day.and_time(NaiveTime::MIN).and_utc();
        NSDate::dateWithTimeIntervalSince1970(midnight.timestamp() as f64)
    };
    let (from, to) = (date(days.start), date(days.end));
    let found = unsafe {
        let wanted = store.predicateForEventsWithStartDate_endDate_calendars(&from, &to, None);
        store.eventsMatchingPredicate(&wanted)
    };
    found.iter().filter_map(|event| take(&event)).collect()
}

/// An event in our words, unless it does not take place for this person.
fn take(event: &EKEvent) -> Option<Event> {
    if unsafe { event.status() } == EKEventStatus::Canceled || is_declined(event) {
        return None;
    }
    let text = |text: Option<Retained<NSString>>| text.map_or(String::new(), |s| s.to_string());
    // These can be missing, whatever their headers say.
    let title: Option<Retained<NSString>> = unsafe { msg_send![event, title] };
    let start: Option<Retained<NSDate>> = unsafe { msg_send![event, startDate] };
    let end: Option<Retained<NSDate>> = unsafe { msg_send![event, endDate] };
    let start = here(&*start?)?;
    let end = end.and_then(|end| here(&end)).unwrap_or(start).max(start);
    let all_day = unsafe { event.isAllDay() };
    let (start, end) = if all_day {
        whole_days(start, end)
    } else {
        (start, end)
    };
    let (place, about) = unsafe { (text(event.location()), text(event.notes())) };
    let url = unsafe { event.URL() }.and_then(|url| url.absoluteString());
    Some(Event {
        title: text(title).trim().to_owned(),
        start,
        end,
        all_day,
        link: calendar::link(&text(url), &place, &about),
        place: place.trim().to_owned(),
        color: color(event),
    })
}

fn is_declined(event: &EKEvent) -> bool {
    if !unsafe { event.hasAttendees() } {
        return false;
    }
    let people = unsafe { event.attendees() };
    people.is_some_and(|people| {
        people.iter().any(|person| unsafe {
            person.isCurrentUser() && person.participantStatus() == EKParticipantStatus::Declined
        })
    })
}

/// What clocks here show at that moment.
fn here(date: &NSDate) -> Option<NaiveDateTime> {
    let seconds = date.timeIntervalSince1970().floor() as i64;
    let utc = DateTime::from_timestamp(seconds, 0)?.naive_utc();
    utc.checked_add_signed(TimeDelta::seconds(offset_at(utc).into()))
}

/// Whole days from midnight to midnight. The system ends them a second earlier.
fn whole_days(start: NaiveDateTime, end: NaiveDateTime) -> (NaiveDateTime, NaiveDateTime) {
    let first = start.date();
    let last = (end - TimeDelta::seconds(1)).date().max(first);
    let next = last.succ_opt().unwrap_or(last);
    (
        first.and_time(NaiveTime::MIN),
        next.and_time(NaiveTime::MIN),
    )
}

fn color(event: &EKEvent) -> Option<[u8; 3]> {
    let color = unsafe { event.calendar()?.CGColor() }?;
    let color = NSColor::colorWithCGColor(&color)?;
    let color = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let byte = |part: f64| (part.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some([
        byte(color.redComponent()),
        byte(color.greenComponent()),
        byte(color.blueComponent()),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_counts_even_if_the_system_forgets_it() {
        let unasked = EKAuthorizationStatus::NotDetermined;
        assert_eq!(judge(unasked, Question::Unasked, true), Access::Unasked);
        assert_eq!(judge(unasked, Question::Asked, true), Access::Asked);
        assert_eq!(judge(unasked, Question::Unasked, false), Access::Missing);
        let (yes, no) = (Question::Answered(true), Question::Answered(false));
        assert_eq!(judge(unasked, yes, true), Access::Granted);
        assert_eq!(judge(unasked, no, true), Access::Denied);
        let granted = EKAuthorizationStatus::FullAccess;
        assert_eq!(judge(granted, Question::Unasked, true), Access::Granted);
        // They can take it back in the settings of the system.
        let denied = EKAuthorizationStatus::Denied;
        assert_eq!(judge(denied, yes, true), Access::Denied);
        let write_only = EKAuthorizationStatus::WriteOnly;
        assert_eq!(judge(write_only, yes, true), Access::Denied);
    }

    fn time(day: u32, hour: u32, minute: u32, second: u32) -> NaiveDateTime {
        let day = NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
        day.and_hms_opt(hour, minute, second).unwrap()
    }

    #[test]
    fn whole_days_end_at_midnight() {
        let midnight = |day| time(day, 0, 0, 0);
        let one = (midnight(24), midnight(25));
        assert_eq!(whole_days(midnight(24), time(24, 23, 59, 59)), one);
        assert_eq!(whole_days(midnight(24), midnight(25)), one);
        assert_eq!(whole_days(midnight(24), midnight(24)), one);
        let three = (midnight(24), midnight(27));
        assert_eq!(whole_days(midnight(24), time(26, 23, 59, 59)), three);
    }

    #[test]
    fn a_program_without_a_bundle_never_asks() {
        // The system would end it.
        assert!(!can_ask());
        assert_ne!(access(), Access::Unasked);
    }
}
