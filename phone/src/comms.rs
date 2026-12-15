//! Session-local messages and scripted calls. The registry owns this state.
//! Only the title's tick advances dialogue. No threads, audio or network I/O.
use crate::{layout, media};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const INBOX_CAP: usize = 32;
const EVENTS_PER_OWNER: usize = 16;
const EVENT_CAP: usize = 128;
const RING_TIME: Duration = Duration::from_secs(20);

const ANSWERED: u32 = 1;
const DECLINED: u32 = 2;
const MISSED: u32 = 3;
const ENDED: u32 = 4;
const SMS_READ: u32 = 5;

struct Message {
    source: String,
    time: String,
    sender: String,
    text: String,
    unread: bool,
}

struct Call {
    source: String,
    time: String,
    sender: String,
    lines: Vec<String>,
    // None means ringing. Only answer() can expose the first line.
    line: Option<usize>,
    since: Instant,
}

#[derive(Default)]
pub struct Comms {
    inbox: VecDeque<Message>,
    call: Option<Call>,
    events: VecDeque<(String, u32)>,
}

fn field(text: &str, limit: usize) -> bool {
    text.len() <= limit && layout::valid_text(text) && !text.contains(['\u{2028}', '\u{2029}'])
}

fn valid_source(source: &str) -> bool {
    // A home-card source is normalized to 64 bytes with single spaces.
    // Reject aliases so clearing one owner's alerts cannot clear another's.
    field(source, 64) && source.split_whitespace().collect::<Vec<_>>().join(" ") == source
}

fn address(source: &str, time: &str, sender: &str) -> bool {
    valid_source(source) && field(time, 8) && field(sender, 32)
}

fn dwell(line: &str) -> Duration {
    // Allow roughly fifteen characters per second, including punctuation.
    Duration::from_secs((line.chars().count() as u64).div_ceil(15).clamp(3, 8))
}

impl Comms {
    fn event(&mut self, source: String, kind: u32) {
        if self.events.iter().filter(|(s, _)| s == &source).count() >= EVENTS_PER_OWNER {
            if let Some(i) = self.events.iter().position(|(s, _)| s == &source) {
                self.events.remove(i);
            }
        } else if self.events.len() >= EVENT_CAP {
            self.events.pop_front();
        }
        self.events.push_back((source, kind));
    }

    pub fn sms(&mut self, source: &str, time: &str, sender: &str, message: &str) -> bool {
        if !address(source, time, sender) || !field(message, 511) {
            return false;
        }
        if self.inbox.len() >= INBOX_CAP {
            self.inbox.pop_back();
        }
        self.inbox.push_front(Message {
            source: source.into(),
            time: time.trim().into(),
            sender: sender.trim().into(),
            text: message.trim().into(),
            unread: true,
        });
        media::notify_from(source, time, sender, message);
        true
    }

    pub fn call(
        &mut self,
        source: &str,
        time: &str,
        sender: &str,
        lines: &[&str],
        now: Instant,
    ) -> bool {
        if !address(source, time, sender)
            || !(1..=8).contains(&lines.len())
            || !lines.iter().all(|text| field(text, 120))
        {
            return false;
        }
        self.tick(now);
        if self.call.is_some() {
            return false;
        }
        self.call = Some(Call {
            source: source.into(),
            time: time.trim().into(),
            sender: sender.trim().into(),
            lines: lines.iter().map(|line| line.trim().to_owned()).collect(),
            line: None,
            since: now,
        });
        media::notify_from(source, time, sender, "Incoming call");
        true
    }

    /// True exactly when the displayed call state changes. Catch up after
    /// a delayed frame without shifting the remaining dialogue deadlines.
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(call) = self.call.as_mut() else {
            return false;
        };
        let previous = call.line;
        if let Some(mut i) = previous {
            while let Some(line) = call.lines.get(i) {
                let duration = dwell(line);
                if now.saturating_duration_since(call.since) < duration {
                    call.line = Some(i);
                    return call.line != previous;
                }
                call.since += duration;
                i += 1;
            }
            return self.end();
        }
        if now.saturating_duration_since(call.since) < RING_TIME {
            return false;
        }
        if let Some(missed) = self.call.take() {
            media::notify_from(&missed.source, &missed.time, &missed.sender, "Missed call");
            self.event(missed.source, MISSED);
        }
        true
    }

    pub fn answer(&mut self, now: Instant) -> bool {
        self.tick(now);
        let Some(call) = self.call.as_mut() else {
            return false;
        };
        if call.line.is_some() || now < call.since {
            return false;
        }
        call.line = Some(0);
        call.since = now;
        let source = call.source.clone();
        self.event(source, ANSWERED);
        true
    }

    /// The controller ticks first so a timeout wins over a late button.
    pub fn end(&mut self) -> bool {
        let Some(call) = self.call.take() else {
            return false;
        };
        self.event(
            call.source,
            if call.line.is_some() { ENDED } else { DECLINED },
        );
        true
    }

    pub fn active(&self) -> Option<(&str, &str, bool)> {
        let call = self.call.as_ref()?;
        let text = match call.line {
            Some(i) => call.lines.get(i)?.as_str(),
            None => "Incoming call",
        };
        Some((&call.sender, text, call.line.is_none()))
    }

    /// Remove only this app's data. Unloading is not a user action.
    pub fn clear(&mut self, source: &str) {
        if !valid_source(source) {
            return;
        }
        self.inbox.retain(|m| m.source != source);
        self.events.retain(|(owner, _)| owner != source);
        if self.call.as_ref().is_some_and(|c| c.source == source) {
            self.call = None;
        }
        media::clear(source);
    }

    pub fn inbox_len(&self) -> usize {
        self.inbox.len()
    }

    pub fn message(&self, index: usize) -> Option<(&str, &str, &str, bool)> {
        self.inbox.get(index).map(|m| {
            (
                m.sender.as_str(),
                m.time.as_str(),
                m.text.as_str(),
                m.unread,
            )
        })
    }

    pub fn read(&mut self, index: usize) {
        let Some(message) = self.inbox.get_mut(index) else {
            return;
        };
        if message.unread {
            message.unread = false;
            let source = message.source.clone();
            self.event(source, SMS_READ);
        }
    }

    pub fn unread(&self) -> usize {
        self.inbox.iter().filter(|m| m.unread).count()
    }

    /// FIFO per source. Polling one app never consumes another app's events.
    pub fn poll(&mut self, source: &str) -> u32 {
        self.events
            .iter()
            .position(|(owner, _)| owner == source)
            .and_then(|i| self.events.remove(i))
            .map_or(0, |(_, kind)| kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_newest_first_and_read_receipts_are_scoped_and_idempotent() {
        let mut c = Comms::default();
        assert!(c.sms("Test One", "17:14", "Sky", "On my way."));
        assert!(c.sms("Test Two", "17:15", "Lee", "Meet me there."));
        assert_eq!(c.message(0), Some(("Lee", "17:15", "Meet me there.", true)));
        assert_eq!(c.unread(), 2);
        c.read(2);
        c.read(1);
        c.read(1);
        assert_eq!(c.unread(), 1);
        assert_eq!(c.poll("Test Two"), 0);
        assert_eq!(c.poll("Test One"), SMS_READ);
        assert_eq!(c.poll("Test One"), 0);
        c.read(0);
        c.clear("Test One");
        assert_eq!(c.inbox_len(), 1);
        assert_eq!(c.message(1), None);
        assert_eq!(c.poll("Test Two"), SMS_READ);
        c.clear("Test Two");
    }

    #[test]
    fn ringing_has_one_owner_and_a_deadline() {
        let mut c = Comms::default();
        let now = Instant::now();
        assert!(c.call("Ring", "12:04", "Lee", &["Hello"], now));
        assert!(!c.call("Busy", "12:04", "Sky", &["Hey"], now));
        assert_eq!(c.active(), Some(("Lee", "Incoming call", true)));
        assert!(!c.tick(now + RING_TIME - Duration::from_millis(1)));
        assert!(!c.answer(now + RING_TIME));
        assert!(c.active().is_none());
        assert_eq!(c.poll("Busy"), 0);
        assert_eq!(c.poll("Ring"), MISSED);
        assert!(!c.end());
        assert_eq!(c.poll("Ring"), 0);
        c.clear("Ring");
    }

    #[test]
    fn dialogue_survives_delayed_ticks_and_ends_once() {
        let mut c = Comms::default();
        let now = Instant::now();
        let answered = now + Duration::from_secs(2);
        assert!(c.call(
            "Test Call",
            "12:00",
            "Sky",
            &["Hey", "Hello?", "You there?"],
            now
        ));
        assert!(c.answer(answered));
        assert!(!c.answer(answered));
        assert_eq!(c.active(), Some(("Sky", "Hey", false)));
        assert!(!c.tick(answered + Duration::from_secs(2)));
        assert!(c.tick(answered + Duration::from_secs(7)));
        assert_eq!(c.active(), Some(("Sky", "You there?", false)));
        assert!(c.tick(answered + Duration::from_secs(9)));
        assert!(c.active().is_none());
        assert!(!c.tick(answered + Duration::from_secs(10)));
        assert_eq!(c.poll("Test Call"), ANSWERED);
        assert_eq!(c.poll("Test Call"), ENDED);
        assert_eq!(c.poll("Test Call"), 0);
        c.clear("Test Call");
    }

    #[test]
    fn decline_hang_up_and_silent_cleanup_are_distinct() {
        let mut c = Comms::default();
        let t = Instant::now();
        let ring = |c: &mut Comms| assert!(c.call("Test End", "11:00", "Lee", &["Hi"], t));
        ring(&mut c);
        assert!(c.end());
        ring(&mut c);
        assert!(c.answer(t));
        c.clear("Someone else");
        assert!(c.end());
        for expected in [DECLINED, ANSWERED, ENDED, 0] {
            assert_eq!(c.poll("Test End"), expected);
        }
        ring(&mut c);
        assert!(c.answer(t));
        c.clear("Test End");
        assert!(c.active().is_none());
        assert_eq!(c.poll("Test End"), 0);
    }

    #[test]
    fn bad_fields_are_rejected_before_delivery_including_utf8_byte_limits() {
        let mut c = Comms::default();
        let t = Instant::now();
        for text in [
            "",
            " ",
            "\0",
            "a\nb",
            "IFRUIT_ROW_0",
            "a\u{2028}b",
            "\u{85}",
        ] {
            assert!(!c.sms("Test Fields", "12:00", "Lee", text));
            assert!(!c.call("Test Fields", "12:00", "Lee", &[text], t));
        }
        assert!(!c.sms(" Test Fields", "11:00", "Lee", "Alias"));
        assert!(!c.sms("Test Fields", "123456789", "Lee", "Hi"));
        assert!(!c.sms("Test Fields", "12:00", &"é".repeat(17), "Hi"));
        assert!(!c.sms("Test Fields", "12:00", "Lee", &"é".repeat(256)));
        assert!(!c.call("Test Fields", "12:00", "Lee", &[], t));
        assert!(!c.call("Test Fields", "12:00", "Lee", &["a"; 9], t));
        assert!(!c.call("Test Fields", "12:00", "Lee", &[&"é".repeat(61)], t));
        assert_eq!(c.inbox_len(), 0);
        assert!(c.active().is_none());
        assert!(c.sms("Test Fields", "12:00:00", &"é".repeat(16), &"a".repeat(511)));
        let line = "x".repeat(120);
        assert!(c.call("Test Fields", "12:00", "Lee", &[line.as_str(); 8], t));
        c.clear("Test Fields");
    }

    #[test]
    fn owner_spam_cannot_starve_other_registered_apps() {
        let mut c = Comms::default();
        c.event("Quiet".into(), ENDED);
        for _ in 0..EVENT_CAP {
            c.event("Noisy".into(), SMS_READ);
        }
        assert_eq!(c.events.len(), EVENTS_PER_OWNER + 1);
        assert_eq!(c.poll("Quiet"), ENDED);
        for n in 0..EVENT_CAP * 2 {
            c.event(n.to_string(), MISSED);
        }
        assert_eq!(c.events.len(), EVENT_CAP);
    }
}
