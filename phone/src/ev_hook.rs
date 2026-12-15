//! Native phone event dispatch and live text bindings adapted from iFruit Store.
//! The existing card events navigate PhoneSDK alerts in memory.
use crate::ipc::PhoneEvent;
use crate::phone_edits::{
    EV_NAME_APP_EXIT, EV_NAME_CARD_FOCUS, EV_NAME_CARD_NEXT, EV_NAME_CARD_PLAYPAUSE,
    EV_NAME_CARD_PREV, EV_NAME_STORE_NEXT, EV_NAME_STORE_TOGGLE_0, EV_NAME_STORE_TOGGLE_1,
    EV_NAME_STORE_TOGGLE_2, EV_NAME_STORE_TOGGLE_3, EV_NAME_TILE_FOCUS_0, EV_NAME_TILE_FOCUS_1,
    EV_NAME_TILE_FOCUS_2, EV_NAME_TILE_FOCUS_3,
};

pub const fn joaat_ci(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0;
    let mut i = 0;
    while i < bytes.len() {
        let mut c = bytes[i];
        if c >= b'A' && c <= b'Z' {
            c += 32;
        }
        h = h.wrapping_add(c as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h = h.wrapping_add(h << 15);
    h
}

pub const JOAAT_CELLPHONE: u32 = 0xc44a_10d7;
pub const JOAAT_APP_CUSTOM: u32 = joaat_ci(b"to_app_custom");

pub const EV_FOCUS: u32 = 0x9847_50e7;
pub const EV_ACTION: u32 = 0xb841_988c;
pub const EV_MENU: u32 = 0xda4d_50f6;

pub const PARAM_LAUNCH_FOCUSED_APP: u32 = 0xe15d_e0a1;
pub const PARAM_EXIT: u32 = 0x728e_4b44;

pub const PARAM_CARD_FOCUS: u32 = joaat_ci(EV_NAME_CARD_FOCUS.as_bytes());
pub const PARAM_CARD_PREV: u32 = joaat_ci(EV_NAME_CARD_PREV.as_bytes());
pub const PARAM_CARD_PLAYPAUSE: u32 = joaat_ci(EV_NAME_CARD_PLAYPAUSE.as_bytes());
pub const PARAM_CARD_NEXT: u32 = joaat_ci(EV_NAME_CARD_NEXT.as_bytes());

pub const PARAM_TILE_FOCUS_0: u32 = joaat_ci(EV_NAME_TILE_FOCUS_0.as_bytes());
pub const PARAM_TILE_FOCUS_1: u32 = joaat_ci(EV_NAME_TILE_FOCUS_1.as_bytes());
pub const PARAM_TILE_FOCUS_2: u32 = joaat_ci(EV_NAME_TILE_FOCUS_2.as_bytes());
pub const PARAM_TILE_FOCUS_3: u32 = joaat_ci(EV_NAME_TILE_FOCUS_3.as_bytes());

pub const PARAM_APP_EXIT: u32 = joaat_ci(EV_NAME_APP_EXIT.as_bytes());
pub const PARAM_STORE_NEXT: u32 = joaat_ci(EV_NAME_STORE_NEXT.as_bytes());
pub const PARAM_STORE_TOGGLE_0: u32 = joaat_ci(EV_NAME_STORE_TOGGLE_0.as_bytes());
pub const PARAM_STORE_TOGGLE_1: u32 = joaat_ci(EV_NAME_STORE_TOGGLE_1.as_bytes());
pub const PARAM_STORE_TOGGLE_2: u32 = joaat_ci(EV_NAME_STORE_TOGGLE_2.as_bytes());
pub const PARAM_STORE_TOGGLE_3: u32 = joaat_ci(EV_NAME_STORE_TOGGLE_3.as_bytes());

const CLIENT_KINDS: [&str; crate::layout::MAX_ACTIONS] = [
    "client_act_0",
    "client_act_1",
    "client_act_2",
    "client_act_3",
    "client_act_4",
    "client_act_5",
    "client_act_6",
    "client_act_7",
    "client_act_8",
    "client_act_9",
    "client_act_10",
    "client_act_11",
];
const CLIENT_HASHES: [u32; crate::layout::MAX_ACTIONS] = {
    let mut ids = [0; crate::layout::MAX_ACTIONS];
    let mut i = 0;
    while i < ids.len() {
        ids[i] = joaat_ci(crate::phone_edits::CLIENT_ACTIONS[i].as_bytes());
        i += 1;
    }
    ids
};

pub fn classify_event(ev_type: u32, param: u32) -> &'static str {
    if param == PARAM_CARD_FOCUS && ev_type == EV_FOCUS {
        return "media_focus";
    }
    match param {
        PARAM_TILE_FOCUS_0 => return "tile_focus_0",
        PARAM_TILE_FOCUS_1 => return "tile_focus_1",
        PARAM_TILE_FOCUS_2 => return "tile_focus_2",
        PARAM_TILE_FOCUS_3 => return "tile_focus_3",
        _ => {}
    }
    if ev_type == EV_FOCUS {
        return "focus";
    }
    if let Some(i) = CLIENT_HASHES.iter().position(|&id| id == param) {
        return CLIENT_KINDS[i];
    }
    match param {
        PARAM_CARD_PREV => return "media_prev",
        PARAM_CARD_PLAYPAUSE => return "media_toggle",
        PARAM_CARD_NEXT => return "media_next",
        PARAM_STORE_NEXT => return "store_next",
        PARAM_STORE_TOGGLE_0 => return "store_toggle_0",
        PARAM_STORE_TOGGLE_1 => return "store_toggle_1",
        PARAM_STORE_TOGGLE_2 => return "store_toggle_2",
        PARAM_STORE_TOGGLE_3 => return "store_toggle_3",
        PARAM_APP_EXIT => return "app_exit",
        _ => {}
    }
    match ev_type {
        EV_MENU => "menu",
        EV_ACTION => match param {
            PARAM_LAUNCH_FOCUSED_APP => "launch",
            PARAM_EXIT => "exit",
            _ => "action",
        },
        _ => "other",
    }
}

fn media_focus_change(ev_type: u32, kind: &str) -> Option<bool> {
    match kind {
        "media_focus" | "media_toggle" | "media_next" | "media_prev" => Some(true),
        "exit" | "launch" | "menu" | "app_exit" => Some(false),
        _ if ev_type == EV_FOCUS || kind.starts_with("tile_focus_") => Some(false),
        _ => None,
    }
}

pub fn is_custom_app_event(kind: &str) -> bool {
    CLIENT_KINDS.contains(&kind)
        || matches!(
            kind,
            "tile_focus_0"
                | "tile_focus_1"
                | "tile_focus_2"
                | "tile_focus_3"
                | "media_focus"
                | "media_prev"
                | "media_toggle"
                | "media_next"
                | "store_next"
                | "store_toggle_0"
                | "store_toggle_1"
                | "store_toggle_2"
                | "store_toggle_3"
                | "app_exit"
        )
}

pub fn parse_cellphone_event(
    channel: u32,
    ev_type: u32,
    index: u32,
    param: u32,
    item: u32,
) -> Option<PhoneEvent> {
    if channel != JOAAT_CELLPHONE {
        return None;
    }
    let kind = classify_event(ev_type, param);
    if ev_type == EV_MENU && index == u32::MAX && !is_custom_app_event(kind) {
        return None;
    }
    Some(PhoneEvent {
        kind,
        index,
        param,
        item,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomTextSlot {
    CardPlay,
    CardHeader,
    AppSub,
    AppTrack,
    CardSub,
    CardTitle,
}

/// Identifies our custom `UIText` slots from their invisible trailing-space markers
/// (checked strictly longest-first: 7 -> 6 -> 5 -> 4 -> 3 -> 2 spaces).
pub fn identify_custom_text_marker(existing: &str) -> Option<CustomTextSlot> {
    if existing.ends_with("        ") || existing.trim().is_empty() {
        return None;
    }
    if existing.ends_with(crate::phone_edits::MARKER_CARD_PLAY) {
        Some(CustomTextSlot::CardPlay)
    } else if existing.ends_with(crate::phone_edits::MARKER_CARD_HEADER) {
        Some(CustomTextSlot::CardHeader)
    } else if existing.ends_with(crate::phone_edits::MARKER_APP_SUB) {
        Some(CustomTextSlot::AppSub)
    } else if existing.ends_with(crate::phone_edits::MARKER_APP_TRACK) {
        Some(CustomTextSlot::AppTrack)
    } else if existing.ends_with(crate::phone_edits::MARKER_CARD_SUB) {
        Some(CustomTextSlot::CardSub)
    } else if existing.ends_with(crate::phone_edits::MARKER_CARD_TITLE) {
        Some(CustomTextSlot::CardTitle)
    } else {
        None
    }
}

#[cfg(windows)]
pub mod win {
    use super::*;
    use crate::ipc::AppRegistry;
    use crate::media::{self, MediaCmd, MediaDisplay};
    use crate::{detour, log, sig};
    use std::ffi::CString;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};

    type EvFn = unsafe extern "C" fn(usize, u32, *const u32) -> u64;
    type RawTextSetFn = unsafe extern "C" fn(usize, *const u8);

    const EV_DISPLACED: &[u8] = &[
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53,
    ];
    const RT_DISPLACED: &[u8] = &[0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce];
    const UITEXT_RAWTEXT_OFFSET: usize = 0x190;

    static ORIG_EV: AtomicUsize = AtomicUsize::new(0);
    static ORIG_RT: AtomicUsize = AtomicUsize::new(0);
    static CUSTOM_SCREEN_OPEN: AtomicBool = AtomicBool::new(false);
    static SELECTED_TILE_IDX: AtomicUsize = AtomicUsize::new(0);
    struct LiveTile {
        slug: String,
        caption: String,
        node: usize,
        enabled: bool,
    }
    static TILES: Mutex<Vec<LiveTile>> = Mutex::new(Vec::new());
    type SetFlag = unsafe extern "C" fn(usize, bool);
    static TILE_SETTERS: OnceLock<(SetFlag, SetFlag)> = OnceLock::new();
    static IN_EV: AtomicBool = AtomicBool::new(false);
    static IN_RT: AtomicBool = AtomicBool::new(false);

    static CARD_HEADER_NODE: AtomicUsize = AtomicUsize::new(0);
    static CARD_TITLE_NODE: AtomicUsize = AtomicUsize::new(0);
    static CARD_SUB_NODE: AtomicUsize = AtomicUsize::new(0);
    static CARD_PLAY_NODE: AtomicUsize = AtomicUsize::new(0);
    static APP_TRACK_NODE: AtomicUsize = AtomicUsize::new(0);
    static APP_SUB_NODE: AtomicUsize = AtomicUsize::new(0);

    static LAST_MEDIA: Mutex<Option<MediaDisplay>> = Mutex::new(None);
    static LAST_APP_BANNER: Mutex<(String, String)> = Mutex::new((String::new(), String::new()));

    static REGISTRY: OnceLock<Arc<Mutex<AppRegistry>>> = OnceLock::new();
    static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

    pub fn set_registry(registry: Arc<Mutex<AppRegistry>>) {
        let _ = REGISTRY.set(registry);
    }

    // Store buttons and tile captions share the native RawText binding.
    // The marker is only present before the first write. Validate both the
    // node and its last displayed text before reusing a cached label.
    struct LiveLabel {
        marker: String,
        text: String,
        node: usize,
        store: bool,
    }
    static LAYOUT_OPEN: AtomicBool = AtomicBool::new(false);
    static LABELS: Mutex<Vec<LiveLabel>> = Mutex::new(Vec::new());

    fn bind_labels(store: bool, values: &[String]) {
        if let Ok(mut labels) = LABELS.lock() {
            labels.retain(|l| l.store != store);
            for (i, text) in values.iter().enumerate() {
                let marker = if store {
                    format!("IFRUIT_ROW_{i}")
                } else {
                    format!("IFRUIT_CAP_{}", i + 1)
                };
                labels.push(LiveLabel {
                    marker,
                    text: text.clone(),
                    node: 0,
                    store,
                });
            }
        }
    }

    struct LiveIndicator {
        marker: String,
        field: usize,
        kind: crate::layout::Indicator,
        node: usize,
        shown: bool,
    }

    static INDICATORS: Mutex<Vec<LiveIndicator>> = Mutex::new(Vec::new());

    // Never call a UI setter while holding the binding lock.
    fn latch_indicator(node: usize, marker: &str) -> Option<(bool, bool)> {
        let mut items = INDICATORS.lock().ok()?;
        let slot = items
            .binary_search_by(|i| i.marker.as_str().cmp(marker))
            .ok()?;
        let item = &mut items[slot];
        let first = item.node != node;
        item.node = node;
        Some((first, item.shown))
    }

    fn refresh_indicators(values: &[String]) {
        let mut pending = Vec::new();
        if let Ok(mut items) = INDICATORS.lock() {
            for item in items.iter_mut() {
                let Some(value) = values.get(item.field) else {
                    continue;
                };
                let shown = item.kind.visible(value);
                if shown != item.shown {
                    item.shown = shown;
                    if item.node != 0 {
                        pending.push((item.node, item.marker.clone(), shown));
                    }
                }
            }
        }
        for (node, marker, shown) in pending {
            unsafe { apply_panel(node, &marker, shown) };
        }
    }

    pub fn bind_layout(layout: &mut crate::layout::Layout, values: &[String]) {
        use crate::layout::Row;
        if TILE_SETTERS.get().is_none() {
            layout.emergency_panel = false;
            for row in &mut layout.rows {
                *row = match *row {
                    Row::Switch => Row::Toggle,
                    Row::Range => Row::Slider,
                    other => other,
                };
            }
        }
        if let Ok(mut items) = INDICATORS.lock() {
            *items = layout
                .indicators()
                .into_iter()
                .map(|(field, kind)| LiveIndicator {
                    field,
                    kind,
                    marker: kind.marker(field),
                    node: 0,
                    shown: kind.visible(&values[field]),
                })
                .collect();
            items.sort_unstable_by(|a, b| a.marker.cmp(&b.marker));
        }
        bind_labels(true, if layout.flight { &values[..5] } else { values });
        LAYOUT_OPEN.store(true, Ordering::Release);
    }

    pub fn bind_store(values: &[[String; 3]]) {
        LAYOUT_OPEN.store(false, Ordering::Release);
        if let Ok(mut items) = INDICATORS.lock() {
            items.clear();
        }
        bind_labels(true, values.as_flattened())
    }

    fn bound_label(node: usize, existing: &str) -> Option<String> {
        let mut labels = LABELS.lock().ok()?;
        let label = labels.iter_mut().find(|l| {
            existing == l.marker || (l.node != 0 && l.node == node && l.text == existing)
        })?;
        label.node = node;
        Some(label.text.clone())
    }

    fn update_labels(store: bool, values: &[String]) {
        let mut changes = Vec::new();
        if let Ok(mut labels) = LABELS.lock() {
            for (label, new) in labels.iter_mut().filter(|l| l.store == store).zip(values) {
                if label.text != *new {
                    let old = std::mem::replace(&mut label.text, new.clone());
                    changes.push((label.node, old, new.clone()));
                }
            }
        }
        let orig = ORIG_RT.load(Ordering::Acquire);
        if orig == 0 {
            return;
        }
        let f: RawTextSetFn = unsafe { std::mem::transmute(orig) };
        for (node, old, new) in changes {
            if node != 0 && unsafe { read_existing_uitext(node) }.as_deref() == Some(&old) {
                unsafe { write_node_text(f, node, &new, "") }
            }
        }
    }

    pub fn set_tiles(
        tiles: &[crate::phone_edits::TileAppInfo],
        src: &[(String, String, String, bool)],
    ) {
        bind_labels(
            false,
            &tiles
                .iter()
                .skip(1)
                .map(|t| t.short_label.clone())
                .collect::<Vec<_>>(),
        );
        SELECTED_TILE_IDX.store(0, Ordering::Relaxed);
        if let Ok(mut live) = TILES.lock() {
            *live = tiles
                .iter()
                .enumerate()
                .map(|(idx, t)| LiveTile {
                    slug: t.slug.clone(),
                    caption: t.caption(idx),
                    node: 0,
                    enabled: idx == 0 || src.iter().any(|a| a.0 == t.slug && a.3),
                })
                .collect();
        }
    }

    pub fn selected_tile_slug() -> String {
        let idx = SELECTED_TILE_IDX.load(Ordering::Relaxed);
        TILES
            .lock()
            .ok()
            .and_then(|v| v.get(idx).filter(|t| t.enabled).map(|t| t.slug.clone()))
            .unwrap_or_else(|| "phonesdk".into())
    }

    // Only the UI thread may call the setters. Verify the caption is still
    // ours before following its direct parent after a cached screen transition.
    unsafe fn apply_panel(node: usize, caption: &str, enabled: bool) {
        let Some((visible, active)) = TILE_SETTERS.get() else {
            return;
        };
        if node == 0 || unsafe { read_existing_uitext(node) }.as_deref() != Some(caption) {
            return;
        }
        let Some(addr) = node.checked_add(0x70) else {
            return;
        };
        if !crate::is_readable_range_pub(addr, 8) {
            return;
        }
        let panel = unsafe { (addr as *const usize).read_unaligned() };
        if panel == 0 || !crate::is_readable_range_pub(panel, 0x158) {
            return;
        }
        unsafe {
            active(panel, enabled);
            visible(panel, enabled);
        }
    }

    fn sync_tiles(src: &[(String, String, String, bool)]) {
        let next = crate::phone_edits::build_tile_descriptors(src);
        update_labels(
            false,
            &next
                .iter()
                .skip(1)
                .map(|t| t.short_label.clone())
                .collect::<Vec<_>>(),
        );
        let mut updates = Vec::new();
        if let Ok(mut tiles) = TILES.lock() {
            for (tile, replacement) in tiles.iter_mut().zip(next).skip(1) {
                tile.slug = replacement.slug;
                let enabled = src.iter().any(|a| a.0 == tile.slug && a.3);
                if tile.enabled != enabled {
                    tile.enabled = enabled;
                    updates.push((tile.node, tile.caption.clone(), enabled));
                }
            }
        }
        for (node, caption, enabled) in updates {
            unsafe { apply_panel(node, &caption, enabled) };
        }
    }

    pub fn reset_tracked_label_node() {
        media::shoulders::set_focus(false);
        CARD_HEADER_NODE.store(0, Ordering::Relaxed);
        CARD_TITLE_NODE.store(0, Ordering::Relaxed);
        CARD_SUB_NODE.store(0, Ordering::Relaxed);
        CARD_PLAY_NODE.store(0, Ordering::Relaxed);
        APP_TRACK_NODE.store(0, Ordering::Relaxed);
        APP_SUB_NODE.store(0, Ordering::Relaxed);
        if let Ok(mut m) = LAST_MEDIA.try_lock() {
            *m = None;
        }
        if let Ok(mut b) = LAST_APP_BANNER.try_lock() {
            *b = (String::new(), String::new());
        }
    }

    pub fn on_custom_screen_loaded() {
        bind_store(&[]);
        APP_TRACK_NODE.store(0, Ordering::Relaxed);
        APP_SUB_NODE.store(0, Ordering::Relaxed);
        if let Ok(mut b) = LAST_APP_BANNER.try_lock() {
            *b = (String::new(), String::new());
        }
        set_custom_screen_open(true);
    }

    pub fn request_custom_screen(open: bool) {
        set_custom_screen_open(open);
    }

    pub fn request_flow_state(open: bool, _state_hash: u32) {
        set_custom_screen_open(open);
    }

    fn set_custom_screen_open(open: bool) {
        if open {
            media::shoulders::set_focus(false);
        } else {
            bind_store(&[]);
        }
        CUSTOM_SCREEN_OPEN.store(open, Ordering::Relaxed);
        if let Some(reg) = REGISTRY.get() {
            if let Ok(mut guard) = reg.lock() {
                guard.set_custom_screen_open(open);
            }
        }
    }

    fn current_app_banner() -> Option<(String, String)> {
        let reg = REGISTRY.get()?.try_lock().ok()?;
        reg.banner()
    }

    unsafe fn read_cstr_bounded(ptr: *const u8, max_len: usize) -> Option<String> {
        if ptr.is_null() || !crate::is_readable_range_pub(ptr as usize, 1) {
            return None;
        }
        let mut bytes = Vec::new();
        for i in 0..max_len {
            let addr = (ptr as usize).wrapping_add(i);
            if addr & 0xfff == 0 && !crate::is_readable_range_pub(addr, 1) {
                return None;
            }
            let b = unsafe { *ptr.add(i) };
            if b == 0 {
                break;
            }
            bytes.push(b);
        }
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    unsafe fn read_existing_uitext(node: usize) -> Option<String> {
        if node == 0 || !crate::is_readable_range_pub(node.wrapping_add(UITEXT_RAWTEXT_OFFSET), 8) {
            return None;
        }
        let str_ptr = unsafe { *((node + UITEXT_RAWTEXT_OFFSET) as *const *const u8) };
        unsafe { read_cstr_bounded(str_ptr, 512) }
    }

    unsafe fn write_node_text(f: RawTextSetFn, node: usize, text: &str, marker: &str) {
        if node == 0 || !crate::is_readable_range_pub(node.wrapping_add(UITEXT_RAWTEXT_OFFSET), 8) {
            return;
        }
        if !marker.is_empty()
            && !unsafe { read_existing_uitext(node) }.is_some_and(|v| v.ends_with(marker))
        {
            return;
        }
        let prefix = if marker == crate::phone_edits::MARKER_CARD_PLAY {
            marker
        } else {
            ""
        };
        if let Ok(c) = CString::new(format!("{prefix}{}{marker}", text.trim_end())) {
            unsafe { f(node, c.as_ptr() as *const u8) };
        }
    }

    /// Flushes changed news card and app text on the UI thread.
    unsafe fn flush_live_custom_texts() {
        let orig = ORIG_RT.load(Ordering::Acquire);
        if orig == 0 {
            return;
        }
        let f: RawTextSetFn = unsafe { std::mem::transmute(orig) };

        if !LAYOUT_OPEN.load(Ordering::Acquire) {
            if let Some(mut reg) = REGISTRY.get().and_then(|r| r.try_lock().ok()) {
                reg.clock(std::time::Instant::now());
            }
        }
        let tiles = REGISTRY
            .get()
            .and_then(|r| r.try_lock().ok())
            .and_then(|mut r| r.take_tile_change());
        if let Some(src) = tiles {
            if !IN_RT.swap(true, Ordering::AcqRel) {
                sync_tiles(&src);
                IN_RT.store(false, Ordering::Release);
            }
        }
        let c_head = CARD_HEADER_NODE.load(Ordering::Relaxed);
        let c_title = CARD_TITLE_NODE.load(Ordering::Relaxed);
        let c_sub = CARD_SUB_NODE.load(Ordering::Relaxed);
        let c_play = CARD_PLAY_NODE.load(Ordering::Relaxed);

        if c_head != 0 || c_title != 0 || c_sub != 0 || c_play != 0 {
            if let Some(disp) = media::snapshot() {
                let changed = LAST_MEDIA
                    .try_lock()
                    .ok()
                    .map(|mut last| {
                        if last.as_ref() != Some(&disp) {
                            *last = Some(disp.clone());
                            true
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                if changed && !IN_RT.swap(true, Ordering::AcqRel) {
                    unsafe {
                        write_node_text(
                            f,
                            c_head,
                            &disp.header,
                            crate::phone_edits::MARKER_CARD_HEADER,
                        );
                        write_node_text(
                            f,
                            c_title,
                            &disp.title,
                            crate::phone_edits::MARKER_CARD_TITLE,
                        );
                        write_node_text(
                            f,
                            c_sub,
                            &disp.subtitle,
                            crate::phone_edits::MARKER_CARD_SUB,
                        );
                        write_node_text(
                            f,
                            c_play,
                            disp.play_glyph,
                            crate::phone_edits::MARKER_CARD_PLAY,
                        );
                    }
                    IN_RT.store(false, Ordering::Release);
                }
            }
        }

        if LAYOUT_OPEN.load(Ordering::Acquire) && !IN_RT.swap(true, Ordering::AcqRel) {
            let update = REGISTRY
                .get()
                .and_then(|r| r.try_lock().ok())
                .and_then(|mut r| r.take_view_update());
            if let Some(values) = update {
                refresh_indicators(&values);
                update_labels(true, &values)
            }
            IN_RT.store(false, Ordering::Release);
        }
        let a_track = APP_TRACK_NODE.load(Ordering::Relaxed);
        let a_sub = APP_SUB_NODE.load(Ordering::Relaxed);
        if a_track != 0 || a_sub != 0 {
            if let Some((l1, l2)) = current_app_banner() {
                let changed = LAST_APP_BANNER
                    .try_lock()
                    .ok()
                    .map(|mut last| {
                        if *last != (l1.clone(), l2.clone()) {
                            *last = (l1.clone(), l2.clone());
                            true
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                if changed && !IN_RT.swap(true, Ordering::AcqRel) {
                    unsafe {
                        write_node_text(f, a_track, &l1, "");
                        write_node_text(f, a_sub, &l2, "");
                    }
                    IN_RT.store(false, Ordering::Release);
                }
            }
        }
    }

    unsafe extern "C" fn hook_ev(mgr: usize, channel: u32, ev_ptr: *const u32) -> u64 {
        let orig = ORIG_EV.load(Ordering::Acquire);
        if orig == 0 {
            return 0;
        }
        if channel == JOAAT_CELLPHONE && !ev_ptr.is_null() && !IN_EV.swap(true, Ordering::AcqRel) {
            let (ev_type, index, param, item) = unsafe {
                (
                    *ev_ptr.add(0),
                    *ev_ptr.add(1),
                    *ev_ptr.add(2),
                    *ev_ptr.add(3),
                )
            };
            if let Some(ev) = parse_cellphone_event(channel, ev_type, index, param, item) {
                if let Some(active) = media_focus_change(ev_type, ev.kind) {
                    media::shoulders::set_focus(active);
                }
                if is_custom_app_event(ev.kind) {
                    if let Some(dir) = DATA_DIR.get() {
                        log::log_line(
                            dir,
                            &format!(
                                "[APP] event kind={} param=0x{param:08x} idx={index}",
                                ev.kind
                            ),
                        );
                    }
                }
                match ev.kind {
                    "tile_focus_0" => SELECTED_TILE_IDX.store(0, Ordering::Relaxed),
                    "tile_focus_1" => SELECTED_TILE_IDX.store(1, Ordering::Relaxed),
                    "tile_focus_2" => SELECTED_TILE_IDX.store(2, Ordering::Relaxed),
                    "tile_focus_3" => SELECTED_TILE_IDX.store(3, Ordering::Relaxed),
                    "media_toggle" => media::dispatch(MediaCmd::TogglePlayPause),
                    "media_next" => media::dispatch(MediaCmd::Next),
                    "media_prev" => media::dispatch(MediaCmd::Prev),
                    "app_exit" => {
                        APP_TRACK_NODE.store(0, Ordering::Relaxed);
                        APP_SUB_NODE.store(0, Ordering::Relaxed);
                        set_custom_screen_open(false);
                    }
                    "exit" => {
                        reset_tracked_label_node();
                        set_custom_screen_open(false);
                    }
                    _ => {}
                }
                if let Some(reg) = REGISTRY.get() {
                    if let Ok(mut guard) = reg.lock() {
                        if ev.kind != "media_focus" {
                            // Capture the recipient now, before another tile can gain focus.
                            let target = CLIENT_KINDS.contains(&ev.kind).then(selected_tile_slug);
                            guard.push_phone_event(ev, target);
                        }
                    }
                }
            }
            unsafe { flush_live_custom_texts() };
            IN_EV.store(false, Ordering::Release);
        }
        let f: EvFn = unsafe { std::mem::transmute(orig) };
        unsafe { f(mgr, channel, ev_ptr) }
    }

    unsafe extern "C" fn hook_rt(node: usize, text_ptr: *const u8) {
        let orig = ORIG_RT.load(Ordering::Acquire);
        if orig == 0 {
            return;
        }
        let f: RawTextSetFn = unsafe { std::mem::transmute(orig) };

        if IN_RT.load(Ordering::Relaxed) {
            unsafe { f(node, text_ptr) };
            return;
        }

        if let Some(existing) = unsafe { read_existing_uitext(node) } {
            if LAYOUT_OPEN.load(Ordering::Relaxed) {
                // Some phone views refresh only their clock bindings. Keep the
                // board and transcripts on this UI thread, never a timer thread.
                thread_local! { static LAST_TICK: std::cell::Cell<Option<std::time::Instant>> = const {std::cell::Cell::new(None)}; }
                let now = std::time::Instant::now();
                if LAST_TICK.with(|last| {
                    if last
                        .get()
                        .is_some_and(|t| now.duration_since(t).as_millis() < 32)
                    {
                        false
                    } else {
                        last.set(Some(now));
                        true
                    }
                }) {
                    unsafe { flush_live_custom_texts() };
                }
            }
            if existing.starts_with("IFRUIT_VIS_") {
                if let Some((first, shown)) = latch_indicator(node, &existing) {
                    if first && !shown {
                        unsafe { apply_panel(node, &existing, false) };
                    }
                    return;
                }
            }
            if let Some(label) = bound_label(node, &existing) {
                unsafe { write_node_text(f, node, &label, "") };
                return;
            }
            if existing.ends_with("        ") {
                let matched = TILES.lock().ok().and_then(|mut tiles| {
                    let tile = tiles.iter_mut().find(|t| t.caption == existing)?;
                    let first_binding = tile.node != node;
                    tile.node = node;
                    Some(tile.enabled || !first_binding)
                });
                if let Some(enabled) = matched {
                    if !enabled {
                        unsafe { apply_panel(node, &existing, false) }
                    }
                    // Keep the original caption instead of the time converter output.
                    return;
                }
            } else if let Some(slot) = identify_custom_text_marker(&existing) {
                match slot {
                    CustomTextSlot::CardPlay => CARD_PLAY_NODE.store(node, Ordering::Relaxed),
                    CustomTextSlot::CardHeader => CARD_HEADER_NODE.store(node, Ordering::Relaxed),
                    CustomTextSlot::CardTitle => CARD_TITLE_NODE.store(node, Ordering::Relaxed),
                    CustomTextSlot::CardSub => CARD_SUB_NODE.store(node, Ordering::Relaxed),
                    CustomTextSlot::AppTrack => APP_TRACK_NODE.store(node, Ordering::Relaxed),
                    CustomTextSlot::AppSub => APP_SUB_NODE.store(node, Ordering::Relaxed),
                }
            }
        }

        if node != 0 {
            let replacement: Option<String> = if node == CARD_PLAY_NODE.load(Ordering::Relaxed) {
                media::snapshot().map(|d| {
                    format!(
                        "{0}{1}{0}",
                        crate::phone_edits::MARKER_CARD_PLAY,
                        d.play_glyph
                    )
                })
            } else if node == CARD_HEADER_NODE.load(Ordering::Relaxed) {
                media::snapshot().map(|d| {
                    format!(
                        "{}{}",
                        d.header.trim_end(),
                        crate::phone_edits::MARKER_CARD_HEADER
                    )
                })
            } else if node == CARD_TITLE_NODE.load(Ordering::Relaxed) {
                media::snapshot().map(|d| {
                    format!(
                        "{}{}",
                        d.title.trim_end(),
                        crate::phone_edits::MARKER_CARD_TITLE
                    )
                })
            } else if node == CARD_SUB_NODE.load(Ordering::Relaxed) {
                media::snapshot().map(|d| {
                    format!(
                        "{}{}",
                        d.subtitle.trim_end(),
                        crate::phone_edits::MARKER_CARD_SUB
                    )
                })
            } else if node == APP_TRACK_NODE.load(Ordering::Relaxed) {
                current_app_banner().map(|(l1, _)| l1)
            } else if node == APP_SUB_NODE.load(Ordering::Relaxed) {
                current_app_banner().map(|(_, l2)| l2)
            } else {
                None
            };

            if replacement.is_none()
                && [
                    &CARD_PLAY_NODE,
                    &CARD_HEADER_NODE,
                    &CARD_TITLE_NODE,
                    &CARD_SUB_NODE,
                    &APP_TRACK_NODE,
                    &APP_SUB_NODE,
                ]
                .iter()
                .any(|n| n.load(Ordering::Relaxed) == node)
            {
                // A contended snapshot must never let the clock binding through.
                return;
            }
            if let Some(text) = replacement {
                if let Ok(c) = CString::new(text) {
                    IN_RT.store(true, Ordering::Release);
                    unsafe { f(node, c.as_ptr() as *const u8) };
                    IN_RT.store(false, Ordering::Release);
                    return;
                }
            }
        }

        unsafe { f(node, text_ptr) };
        unsafe { flush_live_custom_texts() };
    }

    #[cfg(test)]
    mod cached_screen_tests {
        use super::*;
        use crate::phone_edits::{build_tile_descriptors, MARKER_CARD_TITLE};
        use std::ffi::CStr;

        // Model the engine copying RawText and retaining the home screen across exit.
        unsafe extern "C" fn copy_text(node: usize, text: *const u8) {
            let buffer = unsafe { *((node + UITEXT_RAWTEXT_OFFSET) as *const *mut u8) };
            let src = unsafe { CStr::from_ptr(text.cast()) }.to_bytes_with_nul();
            assert!(src.len() <= 512);
            unsafe { std::ptr::copy_nonoverlapping(text, buffer, src.len()) };
        }

        unsafe extern "C" fn visible(panel: usize, flag: bool) {
            unsafe {
                *(panel as *mut u8) = flag as u8;
            }
        }
        unsafe extern "C" fn enabled(panel: usize, flag: bool) {
            unsafe {
                *((panel + 1) as *mut u8) = flag as u8;
            }
        }

        #[test]
        fn cached_phone_rebinds_media_and_toggles_the_same_tile() {
            ORIG_RT.store(copy_text as *const () as usize, Ordering::Release);
            assert!(TILE_SETTERS.set((visible, enabled)).is_ok());
            let mut storage = [0usize; 64];
            let node = storage.as_mut_ptr() as usize;
            let mut text = [0u8; 512];
            storage[UITEXT_RAWTEXT_OFFSET / 8] = text.as_mut_ptr() as usize;
            let clock = b"00:00\0";
            let initial = CString::new(format!("Track{MARKER_CARD_TITLE}")).unwrap();
            unsafe { copy_text(node, initial.as_ptr().cast()) };
            for _ in 0..3 {
                reset_tracked_label_node();
                unsafe { hook_rt(node, clock.as_ptr()) };
                assert_eq!(CARD_TITLE_NODE.load(Ordering::Relaxed), node);
                let current = unsafe { read_existing_uitext(node) }.unwrap();
                assert!(current.ends_with(MARKER_CARD_TITLE));
                assert!(!current.contains("00:00"));
            }
            reset_tracked_label_node();
            let mut panel = [1u8; 512];
            storage[0x70 / 8] = panel.as_mut_ptr() as usize;
            let mut src = vec![("hello".into(), "Hello World".into(), "1".into(), false)];
            let tiles = build_tile_descriptors(&src);
            set_tiles(&tiles, &src);
            let caption = CString::new(tiles[1].caption(1)).unwrap();
            unsafe {
                copy_text(node, caption.as_ptr().cast());
                hook_rt(node, clock.as_ptr())
            };
            assert_eq!(&panel[..2], &[0, 0]);
            SELECTED_TILE_IDX.store(1, Ordering::Relaxed);
            for flag in [true, false, true] {
                src[0].3 = flag;
                sync_tiles(&src);
                assert_eq!(&panel[..2], &[flag as u8; 2]);
                assert_eq!(
                    selected_tile_slug(),
                    if flag { "hello" } else { "phonesdk" }
                );
            }
            // A recycled caption must not hide an unrelated panel.
            unsafe { copy_text(node, clock.as_ptr()) };
            src[0].3 = false;
            sync_tiles(&src);
            assert_eq!(&panel[..2], &[1, 1]);
            let mut layout = crate::layout::Layout::parse(
                br#"{"version":2,"rows":["switch","range"],"pages":[["Lamp","Off","Level","0"]]}"#,
            )
            .unwrap();
            let values = layout.display(&layout.pages[0]);
            bind_layout(&mut layout, &values);
            let marker = CString::new(crate::layout::Indicator::Power(true).marker(1)).unwrap();
            unsafe {
                copy_text(node, marker.as_ptr().cast());
                hook_rt(node, clock.as_ptr());
            }
            assert_eq!(&panel[..2], &[0, 0]);
            let mut on = values.clone();
            on[1] = "On".into();
            refresh_indicators(&on);
            assert_eq!(&panel[..2], &[1, 1]);
            unsafe {
                copy_text(node, clock.as_ptr());
            }
            refresh_indicators(&values);
            assert_eq!(&panel[..2], &[1, 1]);
            bind_store(&[["Example".into(), "Version 1".into(), "Install".into()]]);
            unsafe {
                copy_text(node, b"IFRUIT_ROW_2\0".as_ptr());
                hook_rt(node, clock.as_ptr());
                assert_eq!(read_existing_uitext(node).as_deref(), Some("Install"));
                update_labels(
                    true,
                    &["Example".into(), "Version 1".into(), "Disable".into()],
                );
                hook_rt(node, clock.as_ptr());
                assert_eq!(read_existing_uitext(node).as_deref(), Some("Disable"));
            }
            bind_store(&[]);
            set_tiles(&[], &[]);
            ORIG_RT.store(0, Ordering::Release);
            std::hint::black_box(storage);
        }
    }

    pub fn install(data_dir: &Path, base: usize) {
        let _ = DATA_DIR.set(data_dir.to_path_buf());

        if [sig::SET_VISIBLE, sig::SET_ENABLED].iter().all(|site| {
            base.checked_add(site.rva).is_some_and(|addr| {
                crate::is_readable_range_pub(addr, site.signature.len())
                    && unsafe { sig::verify_site(base, site) }
            })
        }) {
            let _ = TILE_SETTERS.set(unsafe {
                (
                    std::mem::transmute::<usize, SetFlag>(base + sig::SET_VISIBLE.rva),
                    std::mem::transmute::<usize, SetFlag>(base + sig::SET_ENABLED.rva),
                )
            });
        } else {
            log::log_line(
                data_dir,
                "[APP] UI setter signature mismatch, live tile changes disabled, using text controls",
            );
        }

        let specs: [(&sig::HookSite, &[u8], usize, &AtomicUsize, &str); 2] = [
            (
                &sig::EV_DISPATCH,
                EV_DISPLACED,
                hook_ev as *const () as usize,
                &ORIG_EV,
                "EV",
            ),
            (
                &sig::RAWTEXT_SET,
                RT_DISPLACED,
                hook_rt as *const () as usize,
                &ORIG_RT,
                "RT",
            ),
        ];

        for (site, displaced, hook_addr, orig_slot, label) in specs {
            let Some(target) = base.checked_add(site.rva) else {
                log::log_line(data_dir, &format!("[{label}] rva overflow"));
                continue;
            };
            if unsafe { !sig::verify_site(base, site) } {
                log::log_line(
                    data_dir,
                    &format!("[{label}] signature mismatch at +0x{:x}; skipped", site.rva),
                );
                continue;
            }
            match unsafe { detour::install(target, displaced, hook_addr, orig_slot) } {
                Ok(()) => log::log_line(
                    data_dir,
                    &format!("[{label}] installed live hook at +0x{:x}", site.rva),
                ),
                Err(e) => log::log_line(
                    data_dir,
                    &format!("[{label}] install failed at +0x{:x}: {e:?}", site.rva),
                ),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joaat_ci_matches_verified_live_hashes() {
        assert_eq!(joaat_ci(b"cellphone"), JOAAT_CELLPHONE);
        assert_eq!(joaat_ci(b"LaunchFocusedApp"), PARAM_LAUNCH_FOCUSED_APP);
        assert_eq!(joaat_ci(b"to_app_custom"), 0x1395_4bfc);
    }

    #[test]
    fn classifies_verified_and_custom_cellphone_events() {
        assert_eq!(parse_cellphone_event(0x1234, EV_FOCUS, 1, 2, 0), None);

        let tile0 =
            parse_cellphone_event(JOAAT_CELLPHONE, EV_FOCUS, 0, PARAM_TILE_FOCUS_0, 0).unwrap();
        assert_eq!(tile0.kind, "tile_focus_0");

        let toggle =
            parse_cellphone_event(JOAAT_CELLPHONE, EV_ACTION, 0, PARAM_CARD_PLAYPAUSE, 0).unwrap();
        assert_eq!(toggle.kind, "media_toggle");

        let focus = classify_event(EV_FOCUS, PARAM_CARD_FOCUS);
        assert_eq!(media_focus_change(EV_FOCUS, focus), Some(true));
        assert_eq!(media_focus_change(EV_FOCUS, tile0.kind), Some(false));
        assert_eq!(media_focus_change(EV_FOCUS, "focus"), Some(false));
        assert_eq!(media_focus_change(EV_ACTION, "exit"), Some(false));
        assert_eq!(media_focus_change(EV_ACTION, "media_toggle"), Some(true));

        assert_eq!(
            parse_cellphone_event(JOAAT_CELLPHONE, EV_MENU, u32::MAX, 0xb2cd_1836, 0x7ffb),
            None
        );
    }

    #[test]
    fn identifies_all_six_custom_uitext_markers() {
        assert_eq!(identify_custom_text_marker("Select"), None);
        assert_eq!(
            identify_custom_text_marker("Track  "),
            Some(CustomTextSlot::CardTitle)
        );
        assert_eq!(
            identify_custom_text_marker("Sub   "),
            Some(CustomTextSlot::CardSub)
        );
        assert_eq!(
            identify_custom_text_marker("Line1    "),
            Some(CustomTextSlot::AppTrack)
        );
        assert_eq!(
            identify_custom_text_marker("Line2     "),
            Some(CustomTextSlot::AppSub)
        );
        assert_eq!(
            identify_custom_text_marker("NOW PLAYING      "),
            Some(CustomTextSlot::CardHeader)
        );
        assert_eq!(
            identify_custom_text_marker("||       "),
            Some(CustomTextSlot::CardPlay)
        );
    }
}
