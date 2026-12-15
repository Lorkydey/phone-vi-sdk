//! Live `LOAD` hook (`+0x09df920`) for intercepting iFruit phone UI `RBF0` files.
//!
//! Signature verified live on VODKA (`larp-image-*.dll`):
//! `41 56 56 57 53 48 81 ec 38 01 00 00`
//!
//! Non-`RBF0` payloads (`PSIN`, etc.) and unmatched files pass straight through
//! to the original loader untouched.

use crate::rbf::RBF0_MAGIC;

/// Identified phone UI targets matching the exact needles verified on Xbox Series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhoneUiFile {
    PhoneLauncher,
    HomeScreenMain,
    AppTile,
    AppSandboxMain,
}

const LAUNCHER_ANCHORS: &[&str] = &["app_homescreen_view", "LinkMap", "Children"];

const HOMESC_ANCHORS: &[&str] = &[
    "GRD_HomeScreenContent",
    "RECT_HomeScreenBG",
    "GRD_AppName",
    "TXT_AppName",
    "SpecializedLayoutParams",
    "DependencyLayoutParams",
    "BehaviorSet",
    "BindingSet",
    "LinkRequests",
    "select",
    "suggestions",
    "PAN_Widget_Container",
    "PRE_Hint_Widget",
    "WPAN_AppList",
    "NAV_FLAGS_RESTORE_FOCUS_ON_NAVIGABLE_NAV",
];

const TILE_ANCHORS: &[&str] = &["CIRC_App_Highlight"];

/// Checks which expected edit anchors are missing from `doc`.
pub fn missing_anchors(doc: &crate::rbf::RbfDoc, anchors: &[&'static str]) -> Vec<&'static str> {
    let raw = doc.serialize().unwrap_or_default();
    anchors
        .iter()
        .copied()
        .filter(|a| !raw.windows(a.len()).any(|w| w == a.as_bytes()))
        .collect()
}

/// Checks which FruitBasket `homescreen_main` edit anchors are present in `doc`.
pub fn missing_homescreen_anchors(doc: &crate::rbf::RbfDoc) -> Vec<&'static str> {
    missing_anchors(doc, HOMESC_ANCHORS)
}

/// Minimal `v0.02` proof-of-life edit: locates `TXT_AppName` inside `homescreen_main`,
/// detaches its `BindingSet` so the game stops overwriting it, and sets its `RawText`
/// to `label` (truncated to 63 UTF-8 bytes so it always fits the native bottom pill).
pub fn patch_homescreen_label(doc: &mut crate::rbf::RbfDoc, label: &str) -> bool {
    let sanitized: String = label
        .chars()
        .filter(|c| *c != '\0' && *c != '\n' && *c != '\r')
        .collect();
    let mut trimmed = sanitized.trim();
    if trimmed.is_empty() {
        trimmed = "iFruit Store";
    }
    let mut label_bytes = trimmed.as_bytes();
    if label_bytes.len() > 63 {
        let mut end = 63;
        while !trimmed.is_char_boundary(end) {
            end -= 1;
        }
        label_bytes = &label_bytes[..end];
    }

    fn set_child_bytes(node: &mut crate::rbf::RbfNode, child_name: &str, text: &[u8]) -> bool {
        let crate::rbf::RbfNode::Element { children, .. } = node else {
            return false;
        };
        for c in children.iter_mut() {
            if let crate::rbf::RbfNode::Element {
                name,
                children: inner,
                ..
            } = c
            {
                if name == child_name {
                    for g in inner.iter_mut() {
                        if let crate::rbf::RbfNode::Bytes(b) = g {
                            b.clear();
                            b.extend_from_slice(text);
                            b.push(0);
                            return true;
                        }
                    }
                    inner.push(crate::rbf::RbfNode::Bytes({
                        let mut v = text.to_vec();
                        v.push(0);
                        v
                    }));
                    return true;
                }
            }
        }
        false
    }

    fn has_name(node: &crate::rbf::RbfNode, expected: &[u8]) -> bool {
        let crate::rbf::RbfNode::Element { name, children, .. } = node else {
            return false;
        };
        if name != "Item" {
            return false;
        }
        children.iter().any(|c| match c {
            crate::rbf::RbfNode::Element {
                name: cn,
                children: inner,
                ..
            } if cn == "Name" => inner.iter().any(|g| match g {
                crate::rbf::RbfNode::Bytes(b) => {
                    let mut end = b.len();
                    while end > 0 && b[end - 1] == 0 {
                        end -= 1;
                    }
                    &b[..end] == expected
                }
                _ => false,
            }),
            _ => false,
        })
    }

    fn visit(node: &mut crate::rbf::RbfNode, label_bytes: &[u8], changed: &mut bool) {
        if has_name(node, b"TXT_AppName") {
            if let crate::rbf::RbfNode::Element { children, .. } = node {
                children.retain(|c| {
                    !matches!(
                        c,
                        crate::rbf::RbfNode::Element { name, .. }
                            if name == "BindingSet" || name == "Text"
                    )
                });
            }
            if set_child_bytes(node, "RawText", label_bytes) {
                *changed = true;
            } else if let crate::rbf::RbfNode::Element { children, .. } = node {
                let mut payload = label_bytes.to_vec();
                payload.push(0);
                let raw_node = crate::rbf::RbfNode::Element {
                    name: "RawText".into(),
                    hdr: [0; 6],
                    children: vec![crate::rbf::RbfNode::Bytes(payload)],
                };
                if let Some(pos) = children.iter().position(
                    |c| matches!(c, crate::rbf::RbfNode::Element { name, .. } if name == "Style"),
                ) {
                    children.insert(pos, raw_node);
                } else {
                    children.push(raw_node);
                }
                *changed = true;
            }
            return;
        }
        if let crate::rbf::RbfNode::Element { children, .. } = node {
            for c in children.iter_mut() {
                visit(c, label_bytes, changed);
            }
        }
    }

    let mut changed = false;
    for c in doc.children.iter_mut() {
        visit(c, label_bytes, &mut changed);
    }
    changed
}

/// Convenience wrapper for the static `"iFruit Store"` label.
pub fn patch_homescreen_poc(doc: &mut crate::rbf::RbfDoc) -> bool {
    patch_homescreen_label(doc, "iFruit Store")
}

const NEEDLES: &[(PhoneUiFile, &[u8])] = &[
    (PhoneUiFile::PhoneLauncher, b"app_homescreen_view"),
    (PhoneUiFile::HomeScreenMain, b"GRD_HomeScreenContent"),
    (PhoneUiFile::AppTile, b"CIRC_App_Highlight"),
    (PhoneUiFile::AppSandboxMain, b"SCRN_App_Sandbox_Main"),
];

/// Identifies which phone UI `RBF0` file `buf` represents, if any.
pub fn identify_phone_ui(buf: &[u8]) -> Option<PhoneUiFile> {
    if buf.len() < 16 || &buf[..4] != RBF0_MAGIC {
        return None;
    }
    for &(kind, needle) in NEEDLES {
        if buf.windows(needle.len()).any(|w| w == needle) {
            return Some(kind);
        }
    }
    None
}

#[cfg(windows)]
pub mod win {
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};

    use super::identify_phone_ui;
    use crate::{detour, ipc, log, media, rbf, sig};

    const MAX_SCAN_SIZE: usize = 512 * 1024;

    static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
    static REGISTRY: OnceLock<Arc<Mutex<ipc::AppRegistry>>> = OnceLock::new();
    static GAME_BASE: AtomicUsize = AtomicUsize::new(0);
    static ORIG_LOAD: AtomicUsize = AtomicUsize::new(0);
    static SCREEN_BUILD_SEQ: AtomicU32 = AtomicU32::new(1);

    pub fn set_registry(reg: Arc<Mutex<ipc::AppRegistry>>) {
        let _ = REGISTRY.set(reg);
    }

    // Calling convention of `LOAD` (`+0x09df920`) on Microsoft x64 ABI:
    // (ctx, out, data, size, name, arg6)
    type LoadFn = unsafe extern "system" fn(
        *mut c_void, // rcx: ctx
        *mut c_void, // rdx: out
        *const u8,   // r8: data
        i32,         // r9d: size
        *const u8,   // stack: name
        *mut c_void, // stack: arg6
    );

    unsafe extern "system" fn hook_load(
        ctx: *mut c_void,
        out: *mut c_void,
        data: *const u8,
        size: i32,
        name: *const u8,
        arg6: *mut c_void,
    ) {
        let mut override_buf: Option<Vec<u8>> = None;

        if !data.is_null() && size >= 16 && (size as usize) <= MAX_SCAN_SIZE {
            let len = size as usize;
            if crate::is_readable_range_pub(data as usize, len) {
                let slice = unsafe { std::slice::from_raw_parts(data, len) };
                if let Some(kind) = identify_phone_ui(slice) {
                    if let Ok(mut doc) = rbf::RbfDoc::parse(slice) {
                        let extra = match kind {
                            super::PhoneUiFile::PhoneLauncher => {
                                let missing = super::missing_anchors(&doc, super::LAUNCHER_ANCHORS);
                                let patched = if missing.is_empty() {
                                    crate::phone_edits::patch_phone_launcher(&mut doc)
                                } else {
                                    false
                                };
                                let tree_summary =
                                    crate::phone_edits::summarize_launcher_tree(&doc);
                                format!(" missing={missing:?} launcher_patched={patched} {tree_summary}")
                            }
                            super::PhoneUiFile::HomeScreenMain => {
                                crate::ev_hook::win::reset_tracked_label_node();
                                let missing = super::missing_homescreen_anchors(&doc);
                                let media_disp = media::snapshot_blocking();
                                let tile_src = REGISTRY
                                    .get()
                                    .and_then(|r| r.lock().ok())
                                    .map(|r| r.tile_source_apps())
                                    .unwrap_or_default();
                                let tiles = crate::phone_edits::build_tile_descriptors(&tile_src);
                                let slugs: Vec<String> =
                                    tiles.iter().map(|t| t.slug.clone()).collect();
                                crate::ev_hook::win::set_tiles(&tiles, &tile_src);
                                let hs_patched = if missing.is_empty() {
                                    crate::phone_edits::patch_homescreen(
                                        &mut doc,
                                        &media_disp,
                                        &tiles,
                                    )
                                } else {
                                    false
                                };
                                format!(
                                    " missing={missing:?} hs_patched={hs_patched} tiles={slugs:?}"
                                )
                            }
                            super::PhoneUiFile::AppTile => {
                                let missing = super::missing_anchors(&doc, super::TILE_ANCHORS);
                                format!(" missing={missing:?}")
                            }
                            super::PhoneUiFile::AppSandboxMain => {
                                crate::ev_hook::win::on_custom_screen_loaded();
                                let seq = SCREEN_BUILD_SEQ.fetch_add(1, Ordering::Relaxed);
                                let target_slug = crate::ev_hook::win::selected_tile_slug();
                                if let Some((app_name, mut layout, values)) = REGISTRY
                                    .get()
                                    .and_then(|r| r.lock().ok())
                                    .and_then(|mut r| r.open_client(&target_slug))
                                {
                                    crate::ev_hook::win::bind_layout(&mut layout, &values);
                                    doc = crate::phone_edits::build_layout_screen(
                                        seq, &app_name, &layout,
                                    );
                                    format!(" screen={target_slug} seq={seq}")
                                } else {
                                    " no active layout".to_string()
                                }
                            }
                        };
                        if let Ok(rebuilt) = doc.serialize() {
                            if let Some(dir) = DATA_DIR.get() {
                                log::log_line(
                                    dir,
                                    &format!(
                                        "[LOAD] intercepted {kind:?} orig={len}B rebuilt={}B{extra}",
                                        rebuilt.len()
                                    ),
                                );
                            }
                            override_buf = Some(rebuilt);
                        }
                    }
                }
            }
        }

        let orig = ORIG_LOAD.load(Ordering::Acquire);
        if orig != 0 {
            let f: LoadFn = std::mem::transmute(orig);
            if let Some(ref buf) = override_buf {
                f(ctx, out, buf.as_ptr(), buf.len() as i32, name, arg6);
                if !out.is_null() && crate::is_readable_range_pub(out as usize, 8) {
                    let obj = unsafe { *(out as *const usize) };
                    let vtbl_info = if obj != 0 && crate::is_readable_range_pub(obj, 8) {
                        let vtbl = unsafe { *(obj as *const usize) };
                        let base = GAME_BASE.load(Ordering::Relaxed);
                        let rva = vtbl.wrapping_sub(base);
                        format!(" vtbl={vtbl:#x} (rva=+{rva:#x})")
                    } else {
                        String::new()
                    };
                    if let Some(dir) = DATA_DIR.get() {
                        log::log_line(
                            dir,
                            &format!("[LOAD] out_obj={obj:#x}{vtbl_info} (ctx={ctx:#p})"),
                        );
                    }
                }
            } else {
                f(ctx, out, data, size, name, arg6);
            }
        }
    }

    pub fn install(data_dir: &PathBuf, game_base: usize) -> Result<(), detour::DetourError> {
        let _ = DATA_DIR.set(data_dir.clone());
        GAME_BASE.store(game_base, Ordering::Release);
        let target = game_base + sig::LOAD_HOOK.rva;
        let bytes = &sig::LOAD_HOOK.signature[..12];
        unsafe { detour::install(target, bytes, hook_load as *const () as usize, &ORIG_LOAD) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_known_phone_ui_files() {
        let mut buf = b"RBF0\x00\x00\x00\x00\x00\x00\x00\x00".to_vec();
        buf.extend_from_slice(b"GRD_HomeScreenContent");
        assert_eq!(identify_phone_ui(&buf), Some(PhoneUiFile::HomeScreenMain));

        let mut tile = b"RBF0\x00\x00\x00\x00\x00\x00\x00\x00".to_vec();
        tile.extend_from_slice(b"CIRC_App_Highlight");
        assert_eq!(identify_phone_ui(&tile), Some(PhoneUiFile::AppTile));
    }

    #[test]
    fn ignores_non_rbf0_and_unrelated_files() {
        assert_eq!(identify_phone_ui(b"PSIN_GRD_HomeScreenContent"), None);
        assert_eq!(identify_phone_ui(b"RBF0_unrelated_file_12345"), None);
    }

    #[test]
    fn poc_edit_updates_txt_appname_rawtext_and_drops_binding() {
        let mut doc = crate::rbf::RbfDoc {
            top: Some(1),
            children: vec![crate::rbf::RbfNode::Element {
                name: "Item".into(),
                hdr: [0; 6],
                children: vec![
                    crate::rbf::RbfNode::Element {
                        name: "Name".into(),
                        hdr: [0; 6],
                        children: vec![crate::rbf::RbfNode::Bytes(b"TXT_AppName\0".to_vec())],
                    },
                    crate::rbf::RbfNode::Element {
                        name: "BindingSet".into(),
                        hdr: [0; 6],
                        children: vec![],
                    },
                    crate::rbf::RbfNode::Element {
                        name: "RawText".into(),
                        hdr: [0; 6],
                        children: vec![crate::rbf::RbfNode::Bytes(b"WhatUp\0".to_vec())],
                    },
                ],
            }],
        };
        assert!(patch_homescreen_poc(&mut doc));
        let out = doc.serialize().unwrap();
        assert!(out
            .windows(b"iFruit Store\0".len())
            .any(|w| w == b"iFruit Store\0"));
        assert!(!out.windows(b"BindingSet".len()).any(|w| w == b"BindingSet"));
    }
}
