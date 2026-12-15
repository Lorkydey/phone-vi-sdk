//! Private, in-process phone bulletin history. The home card's existing event
//! names and four live text bindings are part of the native scene contract.
use std::collections::VecDeque;
use std::sync::Mutex;

const CAPACITY: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaDisplay {
    /// The current bulletin is unread.
    pub playing: bool,
    pub header: String,
    pub title: String,
    pub subtitle: String,
    pub play_glyph: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub enum MediaCmd {
    Prev,
    TogglePlayPause,
    Next,
}

struct Alert {
    source: String,
    sender: String,
    time: String,
    message: String,
    unread: bool,
}

// Keep each live string well inside the UI reader's 512-byte limit, including
// the trailing binding marker. Embedded NULs and extra spaces break rebinding.
fn line(raw: &str, max_bytes: usize) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in raw.chars() {
        if c.is_control() || c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if out.len() + usize::from(space) + c.len_utf8() > max_bytes {
            break;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
    }
    out
}

#[derive(Default)]
struct Feed {
    // Newest first. Moving right always advances the displayed page number.
    alerts: VecDeque<Alert>,
    index: usize,
}

impl Feed {
    fn notify(&mut self, source: &str, time: &str, message: &str) {
        self.notify_from(source, time, source, message);
    }

    fn notify_from(&mut self, source: &str, time: &str, sender: &str, message: &str) {
        let message = line(message, 384);
        if message.is_empty() {
            return;
        }
        if self.alerts.len() == CAPACITY {
            self.alerts.pop_back();
        }
        self.alerts.push_front(Alert {
            source: line(source, 64),
            sender: line(sender, 64),
            time: line(time, 24),
            message,
            unread: true,
        });
        self.index = 0;
    }

    fn clear(&mut self, source: &str) {
        let source = line(source, 64);
        // Deleting another app's messages must not change the selected alert.
        let before = self
            .alerts
            .iter()
            .take(self.index)
            .filter(|a| a.source != source)
            .count();
        self.alerts.retain(|a| a.source != source);
        self.index = before.min(self.alerts.len().saturating_sub(1));
    }

    fn dispatch(&mut self, cmd: MediaCmd) {
        let n = self.alerts.len();
        if n == 0 {
            return;
        }
        match cmd {
            MediaCmd::Prev => self.index = (self.index + n - 1) % n,
            MediaCmd::Next => self.index = (self.index + 1) % n,
            // Both the card body and the middle button use the same event.
            MediaCmd::TogglePlayPause => self.alerts[self.index].unread = false,
        }
    }

    fn display(&self) -> MediaDisplay {
        let Some(alert) = self.alerts.get(self.index) else {
            return MediaDisplay {
                playing: false,
                header: "PHONESDK".into(),
                title: "No notifications".into(),
                subtitle: "All caught up".into(),
                play_glyph: "-",
            };
        };
        let mut header = if alert.sender.is_empty() {
            "NEWS".into()
        } else {
            alert.sender.clone()
        };
        if !alert.time.is_empty() {
            header.push_str("  /  ");
            header.push_str(&alert.time);
        }
        let status = if alert.unread { "Mark as read" } else { "Read" };
        MediaDisplay {
            playing: alert.unread,
            header,
            title: alert.message.clone(),
            subtitle: format!("{} / {}     {status}", self.index + 1, self.alerts.len()),
            play_glyph: if alert.unread { "!" } else { "OK" },
        }
    }
}

static FEED: Mutex<Feed> = Mutex::new(Feed {
    alerts: VecDeque::new(),
    index: 0,
});

fn feed() -> std::sync::MutexGuard<'static, Feed> {
    FEED.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn notify(source: &str, time: &str, message: &str) {
    feed().notify(source, time, message);
    crate::native_notice::enqueue(source, source, message);
}

pub fn notify_from(source: &str, time: &str, sender: &str, message: &str) {
    feed().notify_from(source, time, sender, message);
    crate::native_notice::enqueue(source, sender, message);
}

pub fn clear(source: &str) {
    feed().clear(source);
    crate::native_notice::clear(source);
}

pub fn dispatch(cmd: MediaCmd) {
    feed().dispatch(cmd);
}

pub fn snapshot() -> Option<MediaDisplay> {
    FEED.try_lock().ok().map(|feed| feed.display())
}

pub fn snapshot_blocking() -> MediaDisplay {
    feed().display()
}

pub mod shoulders {
    pub fn set_focus(_active: bool) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_feed_has_four_bindable_labels_and_ignores_controls() {
        let mut feed = Feed::default();
        let empty = feed.display();
        for field in [
            &*empty.header,
            &empty.title,
            &empty.subtitle,
            empty.play_glyph,
        ] {
            assert!(!field.trim().is_empty());
        }
        feed.notify("News", "21:00", "\0 \r\n");
        for cmd in [MediaCmd::Prev, MediaCmd::TogglePlayPause, MediaCmd::Next] {
            feed.dispatch(cmd);
        }
        assert_eq!(feed.display(), empty);
    }

    #[test]
    fn newest_is_first_navigation_wraps_and_read_is_idempotent() {
        let mut feed = Feed::default();
        for i in 0..20 {
            feed.notify("Radio", "21:00", &i.to_string());
        }
        assert_eq!(feed.alerts.len(), 16);
        assert_eq!(feed.display().title, "19");
        feed.dispatch(MediaCmd::Prev);
        assert_eq!(feed.display().title, "4");
        feed.dispatch(MediaCmd::TogglePlayPause);
        feed.dispatch(MediaCmd::TogglePlayPause);
        assert!(!feed.display().playing);
        feed.dispatch(MediaCmd::Next);
        assert!(feed.display().playing);
        feed.dispatch(MediaCmd::Prev);
        assert_eq!(feed.display().play_glyph, "OK");
    }

    #[test]
    fn sender_is_visible_but_only_its_owning_app_can_clear_the_alert() {
        let mut feed = Feed::default();
        feed.notify_from("Purgation", "21:00", "Mandy", "You okay?");
        assert_eq!(feed.display().header, "Mandy  /  21:00");
        feed.clear("Mandy");
        assert_eq!(feed.display().title, "You okay?");
        feed.clear("Purgation");
        assert_eq!(feed.display(), Feed::default().display());
    }

    #[test]
    fn clearing_one_source_preserves_selection_and_other_apps() {
        let mut feed = Feed::default();
        feed.notify("Bus", "", "Late");
        feed.notify("Radio", "", "Forecast");
        feed.notify("Bus", "", "Detour");
        feed.notify("Radio", "", "Update");
        feed.dispatch(MediaCmd::Next);
        feed.clear("Radio");
        assert_eq!(feed.display().title, "Detour");
        feed.dispatch(MediaCmd::Prev);
        assert_eq!(feed.display().title, "Late");
        feed.clear("Bus");
        assert_eq!(feed.display(), Feed::default().display());
    }

    #[test]
    fn bounded_unicode_text_cannot_disrupt_binding_markers() {
        let mut feed = Feed::default();
        feed.notify("  City\0\nNews   ", " 07:00 ", &"  é📰\0 \t ".repeat(120));
        let display = feed.display();
        assert_eq!(display.header, "City News  /  07:00");
        assert!(display.title.starts_with("é📰 é📰"));
        assert!(display.title.len() <= 384);
        assert_eq!(display.title.trim(), display.title);
        assert!(!display.title.contains('\0'));
    }
}
