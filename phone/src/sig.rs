//! Safe byte-signature verification for hook sites in `game_scarlett_master.exe`.

/// A known hook site or helper function with its expected entry bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HookSite {
    pub name: &'static str,
    pub rva: usize,
    pub signature: &'static [u8],
}

pub const SET_VISIBLE: HookSite = HookSite {
    name: "UIObject::SetVisible",
    rva: 0xb844a0,
    signature: &[
        0x56, 0x48, 0x83, 0xec, 0x20, 0x38, 0x91, 0x54, 0x01, 0, 0, 0x75, 0x06, 0x48, 0x83, 0xc4,
    ],
};
pub const SET_ENABLED: HookSite = HookSite {
    name: "UIObject::SetEnabled",
    rva: 0x2a301f0,
    signature: &[
        0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x58, 0x38, 0x91, 0x53, 0x01, 0, 0, 0x0f, 0x84,
    ],
};

/// Verified `LOAD` hook (`parse-meta-from-memory`: `PSIN` + `RBF0` phone UI files).
/// Confirmed live on VODKA: receives `app_tile`, `homescreen_main`, and `phone_launcher`.
pub const LOAD_HOOK: HookSite = HookSite {
    name: "LOAD",
    rva: 0x09df_920,
    signature: &[
        0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0x38, 0x01, 0x00, 0x00,
    ],
};

/// Verified `fiDeviceMemory::MakeMemoryFileName` helper.
pub const MAKE_MEMORY_FILENAME: HookSite = HookSite {
    name: "fiDeviceMemory::MakeMemoryFileName",
    rva: 0x14e7_eb0,
    signature: &[
        0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38,
    ],
};

/// Verified `game_alloc` (RAGE allocator) from VODKA `1.0.2.1` / `b99f876b`.
pub const GAME_ALLOC: HookSite = HookSite {
    name: "game_alloc",
    rva: 0x04d9_c140,
    signature: &[0x48, 0x89, 0xc8, 0x48, 0x89, 0xd1],
};

/// Verified `fwuiFlowTree::SetCurrentState` (`+0x402f120`):
/// `(FlowTree* rcx, u32 state_or_link_hash edx) -> bool`.
pub const FLOW_SET_STATE: HookSite = HookSite {
    name: "fwuiFlowTree::SetCurrentState",
    rva: 0x402f_120,
    signature: &[
        0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x89, 0xd6, 0x48, 0x89, 0xcf,
    ],
};

/// `EV` script event dispatcher (`+0x1b96760`, `FUN_141b96760`):
/// `(mgr rcx, u32 channel_hash edx, event_24b* r8)`.
/// Found via `parStructure` `EventChannel` (`0x5a2efd38`) + `HashParameter` (`0x5fad54a0`).
/// Needs one live VODKA check to confirm `channel_hash == joaat("cellphone")` (`0xc44a10d7`).
pub const EV_DISPATCH: HookSite = HookSite {
    name: "EV (ui_script_event_dispatch)",
    rva: 0x1b96_760,
    signature: &[
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec,
        0x78,
    ],
};

/// `WK` `RawText` binding property handler (`+0x22b8680`, `FUN_1422b8680`).
/// Found via `cs("RawText") = 0x6844ca32`.
pub const WK_RAWTEXT_HANDLER: HookSite = HookSite {
    name: "WK (fwui_rawtext_binding_handler)",
    rva: 0x22b8_680,
    signature: &[
        0x56, 0xb8, 0x70, 0x18, 0x00, 0x00, 0xe8, 0xb5, 0xea, 0x38, 0x03, 0x48, 0x29, 0xc4, 0x81,
        0x3a,
    ],
};

/// `NT` cross-thread binding property-changed notifier (`+0x0787a70`, `FUN_140787a70`).
pub const NT_BINDING_NOTIFY: HookSite = HookSite {
    name: "NT (binding_property_notify)",
    rva: 0x0787_a70,
    signature: &[
        0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38, 0x80, 0xb9, 0x10, 0x2b, 0x08, 0x00, 0x01,
        0x75,
    ],
};

/// `RawText` setter (`+0x0b84d20`, `FUN_140b84d20`): `(ui_node rcx, const char* utf8 rdx)`.
pub const RAWTEXT_SET: HookSite = HookSite {
    name: "fwui_rawtext_set",
    rva: 0x0b84_d20,
    signature: &[
        0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce, 0xe8, 0x23, 0x03, 0x00, 0x00, 0x84, 0xc0,
        0x74,
    ],
};

/// Known sites verified live on VODKA (`1.0.2.1` / `b99f876b`).
pub const KNOWN_SITES: &[HookSite] = &[
    MAKE_MEMORY_FILENAME,
    LOAD_HOOK,
    GAME_ALLOC,
    EV_DISPATCH,
    RAWTEXT_SET,
    NT_BINDING_NOTIFY,
];

/// Checks whether `memory` starts with the exact expected `signature`.
pub fn matches_bytes(memory: &[u8], signature: &[u8]) -> bool {
    memory.len() >= signature.len() && &memory[..signature.len()] == signature
}

/// Checks a [`HookSite`] against the live process module starting at `image_base`.
///
/// # Safety
/// The caller must ensure `image_base + site.rva` points to at least
/// `site.signature.len()` readable bytes inside the loaded module.
pub unsafe fn verify_site(image_base: usize, site: &HookSite) -> bool {
    let addr = match image_base.checked_add(site.rva) {
        Some(a) if a != 0 => a,
        _ => return false,
    };
    let slice = unsafe { std::slice::from_raw_parts(addr as *const u8, site.signature.len()) };
    matches_bytes(slice, site.signature)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_exact_signature() {
        let buf = [
            0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38, 0x90,
        ];
        assert!(matches_bytes(&buf, MAKE_MEMORY_FILENAME.signature));
    }

    #[test]
    fn rejects_mismatched_signature() {
        let buf = [
            0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x99,
        ];
        assert!(!matches_bytes(&buf, MAKE_MEMORY_FILENAME.signature));
    }

    #[test]
    fn rejects_truncated_slice() {
        let buf = [0x41, 0x57, 0x41];
        assert!(!matches_bytes(&buf, MAKE_MEMORY_FILENAME.signature));
    }
}
