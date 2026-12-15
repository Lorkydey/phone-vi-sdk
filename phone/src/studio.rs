//! Device-local demo, message reader and call controls. All text is literal.
use crate::{comms::Comms, layout::valid_text};
use serde_json::Value;
use std::time::Instant;
pub const OWNER: &str = "PhoneSDK";
pub const SLUG: &str = "phonesdk";
pub const GAME: &str = "mango_flight";

pub fn config(path: &std::path::Path) -> Option<Value> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(65537)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 65536 {
        return None;
    }
    serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)).ok()
}
pub fn line(v: &Value, max: usize) -> Option<&str> {
    v.as_str().filter(|s| s.len() <= max && valid_text(s))
}
pub fn script(v: &Value) -> Option<Vec<&str>> {
    v.as_array()
        .filter(|a| (1..=8).contains(&a.len()))?
        .iter()
        .map(|s| line(s, 120))
        .collect()
}

struct Contact {
    name: String,
    alert: String,
    sms: String,
    call: Vec<String>,
}
#[derive(PartialEq, Eq, Clone, Copy)]
enum Page {
    Compose,
    Inbox,
    About,
}
pub struct Studio {
    contacts: Vec<Contact>,
    time: String,
    who: usize,
    page: Page,
    index: usize,
    part: usize,
    preview: usize,
    in_call: bool,
    status: Option<&'static str>,
}

// Break long messages at word boundaries, or split oversized words on Unicode scalar boundaries.
fn wrap(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut l = String::new();
    for word in text.split_whitespace() {
        let cost = |c: char| if c.is_ascii() { 1 } else { 2 };
        if !l.is_empty()
            && l.chars().map(cost).sum::<usize>() + word.chars().map(cost).sum::<usize>() + 1 > 30
        {
            out.push(std::mem::take(&mut l));
        }
        if !l.is_empty() {
            l.push(' ');
        }
        let mut width: usize = l.chars().map(cost).sum();
        for c in word.chars() {
            if width + cost(c) > 30 {
                out.push(std::mem::take(&mut l));
                width = 0;
            }
            width += cost(c);
            l.push(c)
        }
    }
    if !l.is_empty() {
        out.push(l)
    }
    out
}
impl Studio {
    pub fn from(v: &Value) -> Option<Self> {
        let time = line(&v["time"], 8)?.to_owned();
        let contacts = v["contacts"]
            .as_array()
            .filter(|a| (1..=24).contains(&a.len()))?
            .iter()
            .map(|c| {
                Some(Contact {
                    name: line(&c["name"], 32)?.to_owned(),
                    alert: line(&c["alert"], 511)?.to_owned(),
                    sms: line(&c["sms"], 511)?.to_owned(),
                    call: script(&c["call"])?.into_iter().map(str::to_owned).collect(),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            contacts,
            time,
            who: 0,
            page: Page::Compose,
            index: 0,
            part: 0,
            preview: 0,
            in_call: true,
            status: None,
        })
    }
    pub fn bundled() -> Option<Self> {
        Self::from(&serde_json::from_str(include_str!("../studio.json")).ok()?)
    }
    pub fn ringing(&mut self) {
        self.in_call = true;
    }
    pub fn arriving(&mut self) {
        if self.page == Page::Inbox {
            self.index = 0;
            self.part = 0;
        }
    }
    pub fn press(&mut self, i: usize, com: &mut Comms, now: Instant) {
        self.status = None;
        if let Some((_, _, ringing)) = com.active() {
            if !self.in_call && i == 5 {
                self.in_call = true;
                return;
            }
            if self.in_call {
                match i {
                    0 | 5 if ringing => {
                        com.answer(now);
                        return;
                    }
                    0 | 5 | 1 => {
                        com.end();
                        self.status = Some(if ringing { "Declined" } else { "Call ended" });
                        return;
                    }
                    2 => {
                        self.in_call = false;
                        return;
                    }
                    _ => {
                        self.in_call = false;
                    }
                }
            }
        }
        let c = &self.contacts[self.who];
        match i {
            0 if self.page == Page::Inbox => {
                if let Some((_, _, text, _)) = com.message(self.index) {
                    let count = wrap(text).len().div_ceil(4).max(1);
                    self.part = (self.part + 1) % count;
                    com.read(self.index);
                } else {
                    self.page = Page::Compose
                }
            }
            0 if self.page == Page::About => self.page = Page::Compose,
            0 => self.preview = (self.preview + 1) % 3,
            1 | 2 if self.page == Page::Inbox => {
                let len = com.inbox_len().max(1);
                self.index = if i == 1 {
                    (self.index + len - 1) % len
                } else {
                    (self.index + 1) % len
                };
                self.part = 0;
            }
            1 | 2 => {
                self.page = Page::Compose;
                let n = self.contacts.len();
                self.who = if i == 1 {
                    (self.who + n - 1) % n
                } else {
                    (self.who + 1) % n
                };
            }
            3 => {
                crate::media::notify_from(OWNER, &self.time, &c.name, &c.alert);
                self.page = Page::Compose;
                self.preview = 0;
                self.status = Some("Alert sent");
            }
            4 => {
                if com.sms(OWNER, &self.time, &c.name, &c.sms) {
                    self.index = 0;
                    self.part = 0;
                    self.page = Page::Inbox;
                }
            }
            5 => {
                if com.call(
                    OWNER,
                    &self.time,
                    &c.name,
                    &c.call.iter().map(String::as_str).collect::<Vec<_>>(),
                    now,
                ) {
                    self.in_call = true;
                    self.page = Page::Compose;
                }
            }
            6 => {
                self.page = if self.page == Page::Inbox {
                    Page::Compose
                } else {
                    Page::Inbox
                };
                self.index = 0;
                self.part = 0;
            }
            7 => {
                self.page = if self.page == Page::About {
                    Page::Compose
                } else {
                    Page::About
                }
            }
            _ => {}
        }
    }
    pub fn fields(&self, com: &Comms) -> Vec<String> {
        let c = &self.contacts[self.who];
        let mut controls = [
            "Next preview",
            "< Contact",
            "Contact >",
            "Alert",
            "SMS",
            "Call",
            "Inbox",
            "About",
        ]
        .map(str::to_owned);
        if com.unread() > 0 {
            controls[6] = format!("Inbox ({})", com.unread());
        }
        let mut part = 0;
        if com.active().is_some() {
            controls[5] = "Return to call".into();
        }
        let (tag, name, body) =
            if let Some((sender, line, ringing)) = com.active().filter(|_| self.in_call) {
                // The Call button keeps focus when the demo creates a ring.
                controls[0] = if ringing { "Answer" } else { "Hang up" }.into();
                controls[1] = if ringing { "Decline" } else { "End call" }.into();
                controls[2] = "Minimize".into();
                controls[5] = controls[0].clone();
                (
                    if ringing {
                        "INCOMING CALL"
                    } else {
                        "CONNECTED"
                    }
                    .to_owned(),
                    sender,
                    if ringing {
                        wrap("Incoming call on PhoneSDK")
                    } else {
                        wrap(line)
                    },
                )
            } else if self.page == Page::Inbox {
                controls[6] = "Contacts".into();
                controls[1] = "< Newer".into();
                controls[2] = "Older >".into();
                if let Some((sender, time, text, unread)) = com.message(self.index) {
                    let lines = wrap(text);
                    let pages = lines.len().div_ceil(4).max(1);
                    part = self.part.min(pages - 1);
                    controls[0] = if pages > 1 {
                        format!("Next part   {} / {}", part + 1, pages)
                    } else if unread {
                        "Mark as read".into()
                    } else {
                        "Read".into()
                    };
                    (
                        format!(
                            "{}  {} / {}   {}",
                            if unread { "NEW SMS" } else { "SMS" },
                            self.index + 1,
                            com.inbox_len(),
                            time
                        ),
                        sender,
                        lines,
                    )
                } else {
                    controls[0] = "Choose contact".into();
                    (
                        "MESSAGES".into(),
                        "No texts yet",
                        wrap("Try SMS to receive your first message."),
                    )
                }
            } else if self.page == Page::About {
                controls[0] = "Back to contacts".into();
                controls[7] = "Home".into();
                (
                    "PHONESDK".into(),
                    "by Lorkydey",
                    vec![
                        "heythomas.dev".into(),
                        "github.com/Lorkydey".into(),
                        "X   @lorkydey".into(),
                        "Local phone tools".into(),
                    ],
                )
            } else {
                let (kind, preview) = match self.preview {
                    1 => ("SMS", c.sms.as_str()),
                    2 => ("CALL", c.call[0].as_str()),
                    _ => ("ALERT", c.alert.as_str()),
                };
                (
                    format!(
                        "{}     {} / {}",
                        self.status.unwrap_or(kind),
                        self.who + 1,
                        self.contacts.len()
                    ),
                    c.name.as_str(),
                    wrap(preview),
                )
            };
        let mut v = vec![tag, name.to_string()];
        for i in 0..4 {
            v.push(
                body.get(part * 4 + i)
                    .cloned()
                    .unwrap_or_else(|| "\u{200b}".into()),
            )
        }
        if self.page == Page::Compose && com.active().is_none() && body.len() > 4 {
            v[5] = "...".into()
        }
        v.extend(controls);
        v.push(
            if self.in_call && com.active().is_some() {
                "On"
            } else {
                "Off"
            }
            .into(),
        );
        v
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn studio_routes_sender_and_call_actions() {
        let mut s = Studio::bundled().unwrap();
        let mut c = Comms::default();
        let now = Instant::now();
        s.press(2, &mut c, now);
        s.press(4, &mut c, now);
        assert_eq!(s.fields(&c)[1], "Cal");
        assert_eq!(c.unread(), 1);
        s.press(0, &mut c, now);
        assert_eq!(c.unread(), 0);
        s.press(5, &mut c, now);
        assert_eq!(s.fields(&c)[6], "Answer");
        s.press(0, &mut c, now);
        assert_eq!(s.fields(&c)[0], "CONNECTED");
        s.press(0, &mut c, now);
        assert!(c.active().is_none());
        s.press(7, &mut c, now);
        assert_eq!(s.fields(&c)[1], "by Lorkydey");
        assert_eq!(s.fields(&c).len(), 15);
    }
    #[test]
    fn wrapping_has_no_lost_characters() {
        let t = "à".repeat(240);
        let lines = wrap(&t);
        assert_eq!(lines.len(), 16);
        assert_eq!(lines.concat(), t);
    }
}
