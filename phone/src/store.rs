//! App Store. All catalog content is data, never native code or paths.
use super::*;
use crate::catalog_http::{self, LIMIT};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::sync::mpsc::{self, TryRecvError};
pub const STORE: &str = "app_store";
pub const LIBRARY: &str = "my_apps";
const BUNDLED: &[u8] = include_bytes!("../catalog/apps.json");
const DB_MAX: usize = 1024 * 1024;
type Entries = Vec<Value>;

fn exact(v: &Value, keys: &[&str]) -> bool {
    v.as_object()
        .is_some_and(|m| m.len() == keys.len() && keys.iter().all(|k| m.contains_key(*k)))
}
pub fn reserved(id: &str) -> bool {
    matches!(
        id,
        SLUG | GAME | STORE | LIBRARY | "ifruit_store" | "now_playing" | "purgation"
    )
}
pub fn title_safe(t: &str) -> bool {
    layout::valid_text(t)
        && t.chars().count() <= 14
        && t.split_whitespace().collect::<Vec<_>>().join(" ") == t
        && ![
            "Purgation",
            "PhoneSDK",
            "Mango Flight",
            "App Store",
            "My Apps",
        ]
        .iter()
        .any(|n| n.eq_ignore_ascii_case(t))
}
fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn id(v: &Value) -> &str {
    text(v, "id")
}
fn reviewed(v: &Value) -> bool {
    match text(v, "kind") {
        "page" => exact(v, &["kind", "to"]),
        "sms" | "alert" => exact(v, &["kind", "time", "sender", "message"]),
        "call" => exact(v, &["kind", "time", "sender", "lines"]),
        _ => false,
    }
}
pub(super) fn decode(v: &Value) -> Option<App> {
    let slug = id(v);
    let name = text(v, "name");
    let author = studio::line(&v["author"], 32)?;
    if !exact(
        v,
        &[
            "id", "name", "author", "version", "summary", "layout", "actions",
        ],
    ) || !valid_slug(slug)
        || reserved(slug)
        || !title_safe(name)
        || !author
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        || !(1..=999999).contains(&v["version"].as_u64()?)
        || studio::line(&v["summary"], 64).is_none()
        || !v["actions"].as_array()?.iter().all(reviewed)
        || serde_json::to_vec(v).ok()?.len() > 32768
    {
        return None;
    }
    let layout = Layout::parse(&serde_json::to_vec(&v["layout"]).ok()?).ok()?;
    let presets = AppRegistry::routes(&v["actions"], slug, &layout)?;
    let mut app = App::new(name.to_owned(), layout);
    app.presets = presets;
    Some(app)
}
fn verify_entries(raw: &Value) -> Option<Entries> {
    let items = raw.as_array().filter(|v| v.len() <= 128)?;
    let mut ids = std::collections::BTreeSet::new();
    let mut names = std::collections::BTreeSet::new();
    for item in items {
        decode(item)?;
        if !ids.insert(id(item)) || !names.insert(text(item, "name").to_lowercase()) {
            return None;
        }
    }
    Some(items.clone())
}
pub(super) fn parse(bytes: &[u8]) -> Option<Entries> {
    if bytes.len() > LIMIT {
        return None;
    }
    let v: Value = serde_json::from_slice(bytes).ok()?;
    if !exact(&v, &["schema", "apps"]) || v["schema"] != 1 {
        return None;
    }
    verify_entries(&v["apps"]).filter(|v| !v.is_empty())
}

pub struct Store {
    catalog: Entries,
    installed: Entries,
    pin: Option<String>,
    cursor: usize,
    library: bool,
    confirm: Option<String>,
    status: String,
    db: Option<PathBuf>,
    previous: Option<Vec<u8>>,
    fetch: Option<mpsc::Receiver<Option<Entries>>>,
    pub(super) tried: bool,
    dirty_tiles: bool,
}
impl Store {
    pub fn new() -> Option<Self> {
        Some(Self {
            catalog: parse(BUNDLED)?,
            installed: vec![],
            pin: None,
            cursor: 0,
            library: false,
            confirm: None,
            status: "Starter picks".into(),
            db: None,
            previous: None,
            fetch: None,
            tried: false,
            dirty_tiles: false,
        })
    }
    fn refresh(&mut self) {
        if self.fetch.is_some() {
            return;
        }
        self.tried = true;
        let (tx, rx) = mpsc::sync_channel(1);
        if std::thread::Builder::new()
            .name("PhoneCatalog".into())
            .spawn(move || {
                let _ = tx.send(catalog_http::fetch().and_then(|b| parse(&b)));
            })
            .is_ok()
        {
            self.status = "Checking GitHub...".into();
            self.fetch = Some(rx);
        } else {
            self.status = "Offline".into()
        }
    }
    fn poll(&mut self) -> bool {
        let Some(rx) = &self.fetch else { return false };
        let response = match rx.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Ok(data) => data,
            Err(_) => None,
        };
        self.fetch = None;
        if let Some(items) = response {
            if !self.library {
                let selected = self.catalog.get(self.cursor).map(id);
                self.cursor = items
                    .iter()
                    .position(|v| Some(id(v)) == selected)
                    .unwrap_or_default()
            }
            self.catalog = items;
            self.status = "GitHub • up to date".into();
        } else {
            self.status = "Offline • saved picks".into()
        }
        self.confirm = None;
        true
    }
    fn read(path: &Path) -> Result<Option<Vec<u8>>, ()> {
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Ok(m) if m.is_file() && m.len() <= DB_MAX as u64 => {
                let mut buf = Vec::new();
                std::fs::File::open(path)
                    .map_err(|_| ())?
                    .take(DB_MAX as u64 + 1)
                    .read_to_end(&mut buf)
                    .map_err(|_| ())?;
                if buf.len() > DB_MAX {
                    return Err(());
                }
                Ok(Some(buf))
            }
            _ => Err(()),
        }
    }
    fn save(&mut self, apps: Entries, pin: Option<String>) -> Result<(), ()> {
        let path = self.db.as_ref().ok_or(())?;
        if apps.len() > 128 || Self::read(path)? != self.previous {
            return Err(());
        }
        let bytes =
            serde_json::to_vec(&json!({"schema":1,"installed":apps,"pin":pin})).map_err(|_| ())?;
        if bytes.len() > DB_MAX {
            return Err(());
        }
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|_| ())?;
        let res = f.write_all(&bytes).and_then(|_| f.sync_all());
        drop(f);
        if res.and_then(|_| std::fs::rename(&tmp, path)).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return Err(());
        }
        self.previous = Some(bytes);
        self.installed = apps;
        self.pin = pin;
        self.dirty_tiles = true;
        Ok(())
    }
}
impl AppRegistry {
    pub(super) fn load_store(&mut self, data: &Path) {
        let s = &mut self.store;
        let path = data.join("store-library.json");
        let Ok(raw) = Store::read(&path) else { return };
        if let Some(bytes) = &raw {
            let Ok(v) = serde_json::from_slice::<Value>(bytes) else {
                return;
            };
            if !exact(&v, &["schema", "installed", "pin"]) || v["schema"] != 1 {
                return;
            }
            let Some(entries) = verify_entries(&v["installed"]) else {
                return;
            };
            if !v["pin"].is_null()
                && !v["pin"]
                    .as_str()
                    .is_some_and(|k| valid_slug(k) && !reserved(k))
            {
                return;
            }
            s.pin = v["pin"].as_str().map(String::from);
            for entry in &entries {
                let Some(app) = decode(entry) else { continue };
                if self.apps.contains_key(id(entry))
                    || self
                        .apps
                        .values()
                        .any(|a| a.name.eq_ignore_ascii_case(&app.name))
                {
                    crate::log::log_line(
                        data,
                        "[Store] App conflict. Local folder retained, store read-only.",
                    );
                    return;
                }
            }
            for entry in &entries {
                if let Some(app) = decode(entry) {
                    self.apps.insert(id(entry).into(), app);
                }
            }
            s.installed = entries;
        }
        s.db = Some(path);
        s.previous = raw;
    }
    fn library(&self) -> Vec<String> {
        self.apps.keys().filter(|s| !reserved(s)).cloned().collect()
    }
    pub(super) fn pinned(&self) -> Option<(&String, &App)> {
        self.store
            .pin
            .as_ref()
            .filter(|s| !reserved(s))
            .and_then(|k| self.apps.get_key_value(k))
            .or_else(|| self.apps.iter().find(|(k, _)| !reserved(k)))
    }
    pub fn take_tile_change(&mut self) -> Option<Vec<(String, String, String, bool)>> {
        if !std::mem::take(&mut self.store.dirty_tiles) {
            return None;
        }
        Some(self.tile_source_apps())
    }
    pub(super) fn store_open(&mut self, library: bool) {
        let s = &mut self.store;
        s.library = library;
        s.cursor = 0;
        s.confirm = None;
        if !s.tried && s.db.is_some() {
            s.refresh()
        }
    }
    fn selection(&self) -> (Option<String>, usize) {
        let st = &self.store;
        if st.library {
            let a = self.library();
            (a.get(st.cursor).cloned(), a.len())
        } else {
            (
                st.catalog.get(st.cursor).map(|v| id(v).to_string()),
                st.catalog.len(),
            )
        }
    }
    pub(super) fn store_fields(&mut self, force: bool) -> Option<Vec<String>> {
        if !self.store.poll() && !force {
            return None;
        }
        let st = &self.store;
        let (selected, n) = self.selection();
        let k = selected.as_deref().unwrap_or("");
        let installed = st.installed.iter().find(|e| id(e) == k);
        let remote = st.catalog.iter().find(|v| id(v) == k);
        let here = self.apps.get(k);
        let local = here.is_some() && installed.is_none();
        let pinned = self.pinned().is_some_and(|(key, _)| key == k);
        let (name, author, desc) = if local {
            (
                here.unwrap().name.clone(),
                "Local developer".into(),
                "From your apps folder".into(),
            )
        } else if let Some(v) = if st.library { installed } else { remote } {
            (
                text(v, "name").to_owned(),
                format!("by {}   /   v{}", text(v, "author"), v["version"]),
                text(v, "summary").to_owned(),
            )
        } else {
            (
                "No apps yet".into(),
                "Your library".into(),
                "Get an app from Discover.".into(),
            )
        };
        let update = !st.library
            && installed
                .zip(remote)
                .is_some_and(|(a, b)| b["version"].as_u64() > a["version"].as_u64());
        let primary = if n == 0 {
            "Discover"
        } else if update {
            "Update"
        } else if here.is_none() {
            "Get"
        } else if pinned {
            "Pinned to home"
        } else {
            "Pin to home"
        };
        let last = if installed.is_none() {
            "Home tip"
        } else if st.confirm.is_some() {
            "Confirm"
        } else {
            "Remove"
        };
        Some(vec![
            format!(
                "{}   {}/{}",
                if st.library { "MY APPS" } else { "DISCOVER" },
                if n > 0 { st.cursor + 1 } else { 0 },
                n
            ),
            name,
            author,
            desc,
            if st.db.is_none() {
                "Library read only".into()
            } else if st.confirm.is_some() {
                "Remove from library?".into()
            } else {
                st.status.clone()
            },
            primary.into(),
            "< Prev".into(),
            "Next >".into(),
            if st.library {
                "Discover".into()
            } else {
                "My apps".into()
            },
            "Refresh".into(),
            last.into(),
        ])
    }
    pub(super) fn store_press(&mut self, button: usize) {
        let (key, n) = self.selection();
        let k = key.as_deref().unwrap_or("");
        let st = &mut self.store;
        let confirmed = st.confirm.take().as_deref() == Some(k);
        match button {
            0 if n == 0 => {
                st.cursor = 0;
                st.library = false;
            }
            0 => {
                let mut next = st.installed.clone();
                let existing = next.iter().find(|e| id(e) == k);
                let newer = st.catalog.iter().find(|e| id(e) == k).filter(|e| {
                    !st.library
                        && (!self.apps.contains_key(k)
                            || existing
                                .is_some_and(|x| x["version"].as_u64() < e["version"].as_u64()))
                });
                let mut new_app = None;
                if let Some(entry) = newer {
                    let Some(app) = decode(entry) else { return };
                    if self
                        .apps
                        .iter()
                        .any(|(s, a)| s != k && a.name.eq_ignore_ascii_case(&app.name))
                    {
                        st.status = "Name already in use".into();
                        return;
                    }
                    next.retain(|v| id(v) != k);
                    next.push(entry.clone());
                    new_app = Some(app)
                } else if !self.apps.contains_key(k) {
                    return;
                }
                if st.save(next, Some(k.to_owned())).is_err() {
                    st.status = "Cannot save library".into();
                    return;
                }
                if let Some(app) = new_app {
                    if let Some(old) = self.apps.insert(k.to_owned(), app) {
                        self.com.clear(&old.name)
                    }
                }
                st.status = "Open the last home icon".into();
            }
            1 | 2 if n > 0 => {
                st.cursor = if button == 1 {
                    (st.cursor + n - 1) % n
                } else {
                    (st.cursor + 1) % n
                };
                st.status = "Browse apps".into();
            }
            3 => {
                st.library = !st.library;
                st.cursor = 0;
                st.status = if st.library {
                    "Choose one to pin"
                } else {
                    "Browse apps"
                }
                .into();
            }
            4 => st.refresh(),
            5 if st.installed.iter().any(|v| id(v) == k) => {
                if !confirmed {
                    st.confirm = Some(k.into());
                    return;
                }
                let mut next = st.installed.clone();
                next.retain(|v| id(v) != k);
                let pin = st.pin.clone().filter(|s| s != k);
                if st.save(next, pin).is_err() {
                    st.status = "Cannot save library".into();
                    return;
                }
                if let Some(app) = self.apps.remove(k) {
                    self.com.clear(&app.name)
                }
                st.cursor = 0;
                st.status = "Removed".into();
            }
            5 => st.status = "Get or pin, then go home".into(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_is_valid() {
        let apps =
            parse(BUNDLED).expect("Invalid catalog. Check manifests, layout, routes and IDs.");
        for v in apps {
            let app = decode(&v).unwrap();
            let screen = crate::phone_edits::build_layout_screen(1, &app.name, &app.layout);
            let bytes = screen.serialize().unwrap();
            assert_eq!(crate::rbf::RbfDoc::parse(&bytes).unwrap(), screen);
        }
    }
    #[test]
    fn rejects_paths_code_duplicates_and_bad_routes() {
        let mut v: Value = serde_json::from_slice(BUNDLED).unwrap();
        for bad in [
            "../bad",
            "mango_flight",
            "purgation",
            "app_store",
            "path\\name",
            "my_apps",
            "",
        ] {
            let mut clone = v.clone();
            clone["apps"][0]["id"] = json!(bad);
            assert!(parse(&serde_json::to_vec(&clone).unwrap()).is_none());
        }
        let mut duplicate = v.clone();
        duplicate["apps"][1]["id"] = duplicate["apps"][0]["id"].clone();
        assert!(parse(&serde_json::to_vec(&duplicate).unwrap()).is_none());
        let mut cmd = v.clone();
        cmd["apps"][0]["actions"][0]["run"] = json!("foo");
        assert!(parse(&serde_json::to_vec(&cmd).unwrap()).is_none());
        assert!(parse(&vec![0; LIMIT + 1]).is_none());
        v["apps"][1]["actions"][0]["to"][0] = json!(1000);
        assert!(parse(&serde_json::to_vec(&v).unwrap()).is_none());
    }
    #[test]
    #[ignore = "explicit network test against the published main branch"]
    fn published_catalog_uses_the_real_client() {
        let data = catalog_http::fetch().expect("public catalog did not load");
        assert!(parse(&data).is_some());
    }
}
