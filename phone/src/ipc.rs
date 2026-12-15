//! Synchronous, in-process SDK. Only text, notification data and small action
//! indices cross this boundary. Game logic stays on the calling mod's tick.
#[path = "store.rs"]
mod store;
use crate::layout::{self, Layout};
use crate::{
    comms::Comms,
    flight::Flight,
    studio::{self, Studio, GAME, SLUG},
};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;
use store::{Store, LIBRARY, STORE};

pub const MAX_TEXTS: usize = 10;
pub const MAX_TEXT_LEN: usize = 511;
const DEFAULT_APP: &str = SLUG;
static HOST: OnceLock<Arc<Mutex<AppRegistry>>> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhoneEvent {
    pub kind: &'static str,
    pub index: u32,
    pub param: u32,
    pub item: u32,
}

struct App {
    name: String,
    layout: Layout,
    fields: Vec<String>,
    revision: u32,
    dirty: bool,
    actions: VecDeque<(u32, u32)>,
    presets: Vec<Route>,
    page: usize,
}
#[derive(Clone)]
enum Route {
    Send(u32, String),
    Page(Vec<usize>),
}
impl App {
    fn new(name: String, layout: Layout) -> Self {
        Self {
            name,
            fields: layout.pages[0].clone(),
            layout,
            revision: 0,
            dirty: false,
            actions: VecDeque::new(),
            presets: Vec::new(),
            page: 0,
        }
    }
}
pub struct AppRegistry {
    apps: BTreeMap<String, App>,
    active: Option<String>,
    visible: u32,
    studio: Studio,
    store: Store,
    com: Comms,
    flight: Flight,
    best_path: Option<PathBuf>,
    saved_best: u32,
    refresh: bool,
}
fn valid_slug(slug: &str) -> bool {
    (1..=32).contains(&slug.len())
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}
impl AppRegistry {
    fn new() -> Option<Self> {
        let mut home = Layout::parse(br#"{"version":2,"rows":["heading","heading","text","text","text","text","primary","pair","trio","pair"],"pages":[["Demo","Contact","Message","Body","Sample","PhoneSDK","Next preview","Previous","Next","Alert","SMS","Call","Inbox","About"]],"theme":{"gap":16,"accent":"blue"}}"#).ok()?;
        let mut board = Layout::parse(br#"{"version":2,"rows":["heading","metric","pair"],"pages":[["0","0","Ready","Start","Pause"]],"theme":{"gap":12,"accent":"amber"}}"#).ok()?;
        let shop=Layout::parse(br#"{"version":2,"rows":["text","heading","text","text","text","primary","pair","trio"],"pages":[["Discover","App","Creator","Description","Ready","Get","Prev","Next","My apps","Refresh","Remove"]],"theme":{"accent":"blue","gap":16}}"#).ok()?;
        home.studio = true;
        board.flight = true;
        let mut apps = BTreeMap::new();
        apps.insert(DEFAULT_APP.to_owned(), App::new(studio::OWNER.into(), home));
        apps.insert(GAME.into(), App::new("Mango Flight".into(), board));
        apps.insert(STORE.into(), App::new("App Store".into(), shop));
        Some(Self {
            store: Store::new()?,
            apps,
            active: None,
            visible: 0,
            studio: Studio::bundled()?,
            com: Comms::default(),
            flight: Flight::new(0),
            saved_best: 0,
            best_path: None,
            refresh: true,
        })
    }

    fn setup(&mut self, data: &Path) {
        let path = data.join("studio.json");
        if let Some(s) = studio::config(&path).as_ref().and_then(Studio::from) {
            self.studio = s;
        } else if path.exists() {
            crate::log::log_line(data, "[SDK] Invalid studio.json, using bundled contacts.");
        }
        let score = data.join("flight-best.txt");
        let best = score
            .symlink_metadata()
            .ok()
            .filter(|m| m.is_file() && m.len() <= 16)
            .and_then(|_| std::fs::read_to_string(&score).ok())
            .and_then(|v| v.trim().parse::<u32>().ok())
            .unwrap_or_default();
        self.flight = Flight::new(best);
        self.saved_best = best;
        self.best_path = Some(score);
    }
    fn save_best(&mut self) {
        let n = self.flight.best();
        if n > self.saved_best {
            if let Some(file) = &self.best_path {
                if file.symlink_metadata().is_ok_and(|m| !m.is_file()) {
                    return;
                }
                if std::fs::write(file, n.to_string()).is_ok() {
                    self.saved_best = n
                }
            }
        }
    }

    fn builtin_tick(&mut self, now: Instant, force: bool) {
        self.refresh |= self.com.tick(now);
        let Some(slug) = self.active.as_deref() else {
            return;
        };
        let slug = slug.to_string();
        let values = if slug == STORE {
            let Some(fields) = self.store_fields(force) else {
                return;
            };
            fields
        } else if slug == SLUG && (force || self.refresh) {
            self.refresh = false;
            self.studio.fields(&self.com)
        } else if slug == GAME && (self.flight.update(now) || force) {
            self.flight.fields()
        } else {
            return;
        };
        if let Some(app) = self.apps.get_mut(&slug) {
            if app.fields != values {
                app.fields = values;
                app.dirty = true;
            }
        }
    }
    // Called from the phone's UI callbacks, even when the SDK tile is closed.
    pub fn clock(&mut self, now: Instant) {
        self.builtin_tick(now, false);
    }

    fn routes(raw: &serde_json::Value, slug: &str, layout: &Layout) -> Option<Vec<Route>> {
        let count: usize = layout.rows.iter().map(|r| r.actions()).sum();
        let rows = raw.as_array().filter(|v| v.len() == count)?;
        rows.iter()
            .map(|r| {
                if r["kind"] == "page" {
                    let links = r["to"]
                        .as_array()
                        .filter(|a| a.len() == layout.pages.len())?;
                    return Some(Route::Page(
                        links
                            .iter()
                            .map(|v| {
                                usize::try_from(v.as_u64()?)
                                    .ok()
                                    .filter(|n| *n < layout.pages.len())
                            })
                            .collect::<Option<_>>()?,
                    ));
                }
                let sender = studio::line(&r["sender"], 32)?;
                let time = studio::line(&r["time"], 8)?;
                let (op, body) = match r["kind"].as_str()? {
                    "sms" => (8, studio::line(&r["message"], 511)?.to_owned()),
                    "alert" => (7, studio::line(&r["message"], 511)?.to_owned()),
                    "call" => (9, studio::script(&r["lines"])?.join("\n")),
                    _ => return None,
                };
                Some(Route::Send(op, format!("{slug}\n{time}\n{sender}\n{body}")))
            })
            .collect()
    }
    fn discover(&mut self, dir: &Path) {
        let Ok(found) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = found
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            if self.apps.len() >= 35 {
                break;
            }
            let Some(slug) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !valid_slug(&slug) || store::reserved(&slug) || self.apps.contains_key(&slug) {
                continue;
            }
            let path = entry.path();
            let title = path.join("name.txt");
            if !title
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= 256)
            {
                continue;
            }
            let Ok(name) = std::fs::read_to_string(title) else {
                continue;
            };
            let name = name.trim().trim_start_matches('\u{feff}').trim();
            if !store::title_safe(name)
                || self
                    .apps
                    .values()
                    .any(|a| a.name.eq_ignore_ascii_case(name))
            {
                continue;
            }
            if let Ok(Some(layout)) = Layout::load(&path) {
                let mut app = App::new(name.to_owned(), layout);
                let file = path.join("actions.json");
                if file.exists() {
                    let Some(routes) =
                        studio::config(&file).and_then(|v| Self::routes(&v, &slug, &app.layout))
                    else {
                        continue;
                    };
                    app.presets = routes;
                }
                self.apps.insert(slug, app);
            }
        }
    }
    pub fn tile_source_apps(&self) -> Vec<(String, String, String, bool)> {
        let mut tiles = vec![
            (GAME.into(), "Mango Flight".into(), "1".into(), true),
            (STORE.into(), "App Store".into(), "1".into(), true),
        ];
        tiles.push(
            self.pinned()
                .map(|(slug, app)| (slug.clone(), app.name.clone(), "1".into(), true))
                .unwrap_or_else(|| (LIBRARY.into(), "My Apps".into(), "1".into(), true)),
        );
        tiles
    }
    pub fn set_custom_screen_open(&mut self, _open: bool) {
        if self.active.as_deref() == Some(GAME) {
            self.save_best();
        }
        if let Some(app) = self.active.take().and_then(|k| self.apps.get_mut(&k)) {
            app.actions.clear()
        }
        self.visible = 0;
    }
    pub fn open_client(&mut self, slug: &str) -> Option<(String, Layout, Vec<String>)> {
        let library = slug == LIBRARY;
        let slug = if library { STORE } else { slug };
        if !self.apps.contains_key(slug) {
            return None;
        }
        self.set_custom_screen_open(false);
        self.active = Some(slug.to_owned());
        let now = Instant::now();
        if slug == STORE {
            self.store_open(library);
        }
        if slug == GAME {
            self.flight.open(now);
        }
        self.builtin_tick(now, true);
        let app = self.apps.get_mut(slug)?;
        self.visible = app.revision;
        app.dirty = false;
        app.actions.clear();
        Some((
            app.name.clone(),
            app.layout.clone(),
            app.layout.display(&app.fields),
        ))
    }
    pub fn banner(&self) -> Option<(String, String)> {
        let app = self.apps.get(self.active.as_ref()?)?;
        Some((app.name.clone(), app.fields.first()?.clone()))
    }
    pub fn take_view_update(&mut self) -> Option<Vec<String>> {
        self.clock(Instant::now());
        let app = self.apps.get_mut(self.active.as_ref()?)?;
        if !app.dirty {
            return None;
        }
        app.dirty = false;
        self.visible = app.revision;
        Some(app.layout.display(&app.fields))
    }
    pub fn push_phone_event(&mut self, ev: PhoneEvent, target: Option<String>) {
        let Some(slug) = target else { return };
        let slug = if slug == LIBRARY {
            STORE.to_string()
        } else {
            slug
        };
        if self.active.as_deref() != Some(&slug) {
            return;
        }
        let Some(app) = self.apps.get_mut(&slug) else {
            return;
        };
        let Some(index) = ev
            .kind
            .strip_prefix("client_act_")
            .and_then(|k| k.parse::<usize>().ok())
        else {
            return;
        };
        // Home and Settings are two permanent native buttons, without
        // adding fields to the established twelve-string Purgation API.
        let builtin = slug == "purgation";
        let max = if builtin {
            11
        } else {
            app.layout.rows.iter().map(|r| r.actions()).sum::<usize>()
        };
        if index >= max {
            return;
        }
        let now = Instant::now();
        if slug == GAME {
            self.flight.press(index, now);
            self.builtin_tick(now, true);
            return;
        }
        if slug == SLUG {
            if !self.com.tick(now) {
                self.studio.press(index, &mut self.com, now);
            }
            self.builtin_tick(now, true);
            return;
        }
        if slug == STORE {
            self.store_press(index);
            self.builtin_tick(now, true);
            return;
        }
        if let Some(route) = app.presets.get(index).cloned() {
            match route {
                Route::Send(op, body) => {
                    self.command(op, 0, &body);
                }
                Route::Page(links) => {
                    if let Some(page) = links.get(app.page).copied() {
                        app.fields = app.layout.pages[page].clone();
                        app.page = page;
                        app.dirty = true;
                    }
                }
            }
            return;
        }
        // The modal covers all regular controls. Accept only acknowledges
        // the alert, regardless of which underlying control was focused.
        let modal = builtin
            && app.layout.emergency_panel
            && app
                .fields
                .get(5)
                .is_some_and(|s| layout::Indicator::Emergency.visible(s));
        let index = if modal { 9 } else { index };
        if app.actions.len() < 16 {
            app.actions.push_back((self.visible, index as u32 + 1))
        }
    }
    fn command(&mut self, op: u32, revision: u32, body: &str) -> u32 {
        let mut fields = body.split('\n');
        let Some(slug) = fields.next() else { return 0 };
        let Some(app) = self.apps.get_mut(slug) else {
            return 0;
        };
        let open = self.active.as_deref() == Some(slug);
        if matches!(slug, SLUG | GAME | STORE) && matches!(op, 2 | 5 | 6) {
            return 0;
        }
        if !matches!(op, 2 | 3 | 7 | 8 | 9) && fields.clone().next().is_some() {
            return 0;
        }
        match op {
            0 => 1,
            1 => u32::from(open),
            2 => {
                let expected = app.layout.pages[0].len();
                let data = fields
                    .take(expected + 1)
                    .map(|s| s.trim().to_owned())
                    .collect::<Vec<_>>();
                if data.len() != expected
                    || data.iter().any(|s| !layout::valid_text(s))
                    || app.layout.validate_fields(&data).is_err()
                {
                    return 0;
                }
                if app.revision != revision || data != app.fields {
                    app.revision = revision;
                    app.fields = data;
                    app.dirty = true;
                }
                1
            }
            3 => {
                let (Some(time), Some(text), None) = (fields.next(), fields.next(), fields.next())
                else {
                    return 0;
                };
                if time.len() > 8 || !layout::valid_text(time) || !layout::valid_text(text) {
                    return 0;
                }
                crate::media::notify(&app.name, time, text);
                1
            }
            7 => {
                let (Some(time), Some(sender), Some(text), None) =
                    (fields.next(), fields.next(), fields.next(), fields.next())
                else {
                    return 0;
                };
                if time.len() > 8
                    || sender.len() > 32
                    || ![time, sender, text].into_iter().all(layout::valid_text)
                {
                    return 0;
                }
                crate::media::notify_from(&app.name, time, sender, text);
                1
            }
            8 => {
                let (Some(time), Some(sender), Some(message), None) =
                    (fields.next(), fields.next(), fields.next(), fields.next())
                else {
                    return 0;
                };
                if !self.com.sms(&app.name, time, sender, message) {
                    return 0;
                }
                self.studio.arriving();
                self.refresh = true;
                1
            }
            9 => {
                let (Some(time), Some(sender)) = (fields.next(), fields.next()) else {
                    return 0;
                };
                let lines = fields.take(9).collect::<Vec<_>>();
                let now = Instant::now();
                self.refresh |= self.com.tick(now);
                if !self.com.call(&app.name, time, sender, &lines, now) {
                    return 0;
                }
                self.studio.ringing();
                self.refresh = true;
                1
            }
            10 => {
                self.refresh |= self.com.tick(Instant::now());
                self.com.poll(&app.name)
            }
            4 => {
                self.com.clear(&app.name);
                self.studio.arriving();
                self.refresh = true;
                1
            }
            5 => {
                app.actions.clear();
                app.page = 0;
                app.fields = app.layout.pages[0].clone();
                app.revision = 0;
                app.dirty = true;
                1
            }
            6 if open => {
                while let Some((stamp, action)) = app.actions.pop_front() {
                    if stamp == revision && app.revision == stamp {
                        return action;
                    }
                }
                0
            }
            _ => 0,
        }
    }
}
pub fn initialize(data_dir: &Path) -> Option<Arc<Mutex<AppRegistry>>> {
    let mut reg = AppRegistry::new()?;
    reg.setup(data_dir);
    reg.discover(&data_dir.join("apps"));
    reg.load_store(data_dir);
    let host = Arc::new(Mutex::new(reg));
    HOST.set(host.clone()).ok()?;
    Some(host)
}

/// # Safety
/// Caller provides a readable buffer of exactly len bytes for this call.
/// No pointers are retained. The API accepts only UTF-8 data.
#[no_mangle]
pub unsafe extern "C" fn MangoPhone_v1(op: u32, revision: u32, ptr: *const u8, len: u32) -> u32 {
    if ptr.is_null() || !(1..=16384).contains(&len) {
        return 0;
    }
    let Some(host) = HOST.get() else { return 0 };
    let Ok(data) = std::str::from_utf8(unsafe { std::slice::from_raw_parts(ptr, len as usize) })
    else {
        return 0;
    };
    if data.chars().any(|c| c != '\n' && c.is_control()) {
        return 0;
    }
    host.lock()
        .map_or(0, |mut registry| registry.command(op, revision, data))
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;

/// Validate a single App Store manifest using the same policy as in-game installation.
pub fn validate_package(item: &serde_json::Value) -> bool {
    store::decode(item).is_some()
}
/// Validate a complete catalog including unique names, IDs and download limits.
pub fn validate_catalog(bytes: &[u8]) -> bool {
    store::parse(bytes).is_some()
}
