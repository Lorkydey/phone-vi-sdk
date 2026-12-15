//! PhoneSDK for Mango. Native UI host adapted from iFruit Store.
//! The App Store fetches one fixed JSON document over HTTPS on demand.
#![allow(non_snake_case)]
mod catalog_http;
mod comms;
pub mod detour;
pub mod ev_hook;
mod flight;
pub mod ipc;
pub mod layout;
pub mod load_hook;
pub mod log;
pub mod media;
pub mod native_notice;
mod paths;
pub mod phone_edits;
pub mod rbf;
pub mod sig;
mod studio;
pub mod ui_edit;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(windows)]
pub(crate) fn is_readable_range_pub(addr: usize, len: usize) -> bool {
    win::is_readable_range(addr, len)
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::sync::OnceLock;
    use std::time::Duration;

    use crate::{log, sig, VERSION};

    const DLL_PROCESS_ATTACH: u32 = 1;
    const MEM_COMMIT: u32 = 0x1000;
    const PAGE_NOACCESS: u32 = 0x01;
    const PAGE_GUARD: u32 = 0x100;
    const TH32CS_SNAPMODULE: u32 = 0x0000_0008;
    const INVALID_HANDLE_VALUE: *mut c_void = -1isize as *mut c_void;
    const MAX_MODULE_NAME32: usize = 255;
    const MAX_PATH: usize = 260;
    const POLL_INTERVAL_MS: u64 = 250;
    const MAX_ATTEMPTS: u32 = 120; // ~30 seconds

    #[repr(C)]
    #[derive(Default)]
    struct MemoryBasicInformation {
        base_address: usize,
        allocation_base: usize,
        allocation_protect: u32,
        partition_id: u16,
        _pad: u16,
        region_size: usize,
        state: u32,
        protect: u32,
        type_: u32,
    }

    #[repr(C)]
    struct ModuleEntry32W {
        dw_size: u32,
        th32_module_id: u32,
        th32_process_id: u32,
        glblcnt_usage: u32,
        proccnt_usage: u32,
        mod_base_addr: *mut u8,
        mod_base_size: u32,
        h_module: *mut c_void,
        sz_module: [u16; MAX_MODULE_NAME32 + 1],
        sz_exe_path: [u16; MAX_PATH],
    }

    impl Default for ModuleEntry32W {
        fn default() -> Self {
            Self {
                dw_size: std::mem::size_of::<Self>() as u32,
                th32_module_id: 0,
                th32_process_id: 0,
                glblcnt_usage: 0,
                proccnt_usage: 0,
                mod_base_addr: std::ptr::null_mut(),
                mod_base_size: 0,
                h_module: std::ptr::null_mut(),
                sz_module: [0; MAX_MODULE_NAME32 + 1],
                sz_exe_path: [0; MAX_PATH],
            }
        }
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcessId() -> u32;
        fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
        fn GetModuleFileNameW(h_module: *mut c_void, lp_filename: *mut u16, n_size: u32) -> u32;
        fn DisableThreadLibraryCalls(h_lib_module: *mut c_void) -> i32;
        fn CreateThread(
            lp_thread_attributes: *mut c_void,
            dw_stack_size: usize,
            lp_start_address: unsafe extern "system" fn(*mut c_void) -> u32,
            lp_parameter: *mut c_void,
            dw_creation_flags: u32,
            lp_thread_id: *mut u32,
        ) -> *mut c_void;
        fn CloseHandle(h_object: *mut c_void) -> i32;
        fn VirtualQuery(
            lp_address: *const c_void,
            lp_buffer: *mut MemoryBasicInformation,
            dw_length: usize,
        ) -> usize;
        fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> *mut c_void;
        fn Module32FirstW(h_snapshot: *mut c_void, lpme: *mut ModuleEntry32W) -> i32;
        fn Module32NextW(h_snapshot: *mut c_void, lpme: *mut ModuleEntry32W) -> i32;
    }

    static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

    fn utf16_nul_to_string(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    fn module_dir(hmodule: *mut c_void) -> Option<PathBuf> {
        let mut buf = vec![0u16; 32768];
        let len = unsafe { GetModuleFileNameW(hmodule, buf.as_mut_ptr(), buf.len() as u32) };
        if len == 0 {
            return None;
        }
        let path_str = String::from_utf16_lossy(&buf[..len as usize]);
        PathBuf::from(path_str).parent().map(PathBuf::from)
    }

    pub(crate) fn is_readable_range(addr: usize, len: usize) -> bool {
        if addr == 0 || len == 0 {
            return false;
        }
        let mut mbi = MemoryBasicInformation::default();
        let ret = unsafe {
            VirtualQuery(
                addr as *const c_void,
                &mut mbi,
                std::mem::size_of::<MemoryBasicInformation>(),
            )
        };
        if ret == 0 || mbi.state != MEM_COMMIT {
            return false;
        }
        if (mbi.protect & (PAGE_NOACCESS | PAGE_GUARD)) != 0 {
            return false;
        }
        let end = match addr.checked_add(len) {
            Some(e) => e,
            None => return false,
        };
        let region_end = match mbi.base_address.checked_add(mbi.region_size) {
            Some(e) => e,
            None => return false,
        };
        end <= region_end
    }

    struct FoundModule {
        name: String,
        base: usize,
        size: u32,
    }

    fn find_game_module(host_base: usize) -> Option<FoundModule> {
        let pid = unsafe { GetCurrentProcessId() };
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, pid) };
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return None;
        }

        let mut entry = ModuleEntry32W::default();
        let mut found = None;

        if unsafe { Module32FirstW(snap, &mut entry) } != 0 {
            loop {
                let base = entry.mod_base_addr as usize;
                let size = entry.mod_base_size;
                let name = utf16_nul_to_string(&entry.sz_module);
                let lower = name.to_ascii_lowercase();

                // Only consider the two known names of this title. A large
                // graphics driver may load before VODKA has loaded the game.
                if base != host_base
                    && (lower == "game_scarlett_master.exe"
                        || (lower.starts_with("larp-image-") && lower.ends_with(".dll")))
                {
                    found = Some(FoundModule { name, base, size });
                    break;
                }

                entry.dw_size = std::mem::size_of::<ModuleEntry32W>() as u32;
                if unsafe { Module32NextW(snap, &mut entry) } == 0 {
                    break;
                }
            }
        }

        unsafe {
            CloseHandle(snap);
        }
        found
    }

    fn verify_all(data_dir: &PathBuf, m: &FoundModule) {
        log::log_line(
            data_dir,
            &format!(
                "game module found: '{}' base={:#x} size={} bytes ({:.1} MB)",
                m.name,
                m.base,
                m.size,
                m.size as f64 / (1024.0 * 1024.0)
            ),
        );

        let mut ok_count = 0usize;
        for site in sig::KNOWN_SITES {
            let addr = match m.base.checked_add(site.rva) {
                Some(a) => a,
                None => {
                    log::log_line(
                        data_dir,
                        &format!("sig check {} @ +{:#x}: OVERFLOW", site.name, site.rva),
                    );
                    continue;
                }
            };
            if !is_readable_range(addr, site.signature.len()) {
                log::log_line(
                    data_dir,
                    &format!("sig check {} @ +{:#x}: UNREADABLE", site.name, site.rva),
                );
                continue;
            }
            let ok = unsafe { sig::verify_site(m.base, site) };
            let status = if ok {
                ok_count += 1;
                "OK"
            } else {
                "MISMATCH"
            };
            log::log_line(
                data_dir,
                &format!("sig check {} @ +{:#x}: {status}", site.name, site.rva),
            );
        }

        log::log_line(
            data_dir,
            &format!(
                "v{VERSION} read-only check complete: {ok_count}/{} signatures matched",
                sig::KNOWN_SITES.len()
            ),
        );

        if ok_count == sig::KNOWN_SITES.len() {
            match crate::load_hook::win::install(data_dir, m.base) {
                Ok(()) => log::log_line(data_dir, "[LOAD] installed live RBF0 hook on +0x9df920"),
                Err(e) => {
                    log::log_line(data_dir, &format!("[LOAD] unavailable: {e:?}"));
                    return;
                }
            }

            crate::ev_hook::win::install(data_dir, m.base);
        }
    }

    unsafe extern "system" fn worker(_param: *mut c_void) -> u32 {
        let Some(data_dir) = DATA_DIR.get() else {
            return 1;
        };

        if crate::paths::prepare(data_dir).is_err() {
            return 1;
        }
        let Some(registry) = crate::ipc::initialize(data_dir) else {
            log::log_line(data_dir, "Cannot create phone registry");
            return 1;
        };
        crate::load_hook::win::set_registry(std::sync::Arc::clone(&registry));
        crate::ev_hook::win::set_registry(registry);

        let host_base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        log::log_line(
            data_dir,
            &format!(
                "Mango PhoneSDK v{VERSION} waiting for game module (host_base={host_base:#x})"
            ),
        );

        for attempt in 1..=MAX_ATTEMPTS {
            if let Some(m) = find_game_module(host_base) {
                log::log_line(data_dir, &format!("game module ready on attempt {attempt}"));
                verify_all(data_dir, &m);
                return 0;
            }
            std::thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
        }

        log::log_line(
            data_dir,
            "timed out waiting for game module; disabling cleanly",
        );
        0
    }

    fn init(hmodule: *mut c_void) {
        let Some(dll_dir) = module_dir(hmodule) else {
            return;
        };
        let data_dir = dll_dir.join("PhoneSDK");
        let _ = DATA_DIR.set(data_dir.clone());

        let thread = unsafe {
            CreateThread(
                std::ptr::null_mut(),
                0,
                worker,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        if !thread.is_null() {
            unsafe {
                CloseHandle(thread);
            }
        } else {
            log::log_line(&data_dir, "ERROR: failed to spawn watcher thread");
        }
    }

    #[no_mangle]
    pub extern "system" fn DllMain(
        hmodule: *mut c_void,
        ul_reason_for_call: u32,
        _lp_reserved: *mut c_void,
    ) -> i32 {
        if ul_reason_for_call == DLL_PROCESS_ATTACH {
            unsafe {
                DisableThreadLibraryCalls(hmodule);
            }
            init(hmodule);
        }
        1
    }
}
