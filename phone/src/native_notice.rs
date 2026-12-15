//! Optional native HUD cards, via VISE's public GameUI v1 ABI (v0.6.0).
//! The phone owns the history. Its producers can be UI callbacks, so the
//! optional VISE plugin drains a separate short-lived queue on a script tick.
//! Neither side loads the other or keeps a pointer into an unloadable DLL.
//!
//! Build the companion separately, only for an existing Windows x64 VISE host:
//! rustc --edition 2021 --crate-type cdylib --cfg vise_adapter -O phone/src/native_notice.rs -o MangoNotice.asi
//! See https://github.com/letilav0/VISE/blob/v0.6.0/docs/ui/c-abi.md
//! and https://github.com/letilav0/VISE/blob/v0.6.0/sdk/include/vise.h
#![allow(unexpected_cfgs)] // vise_adapter is a standalone rustc target, not a Cargo feature.

use std::ffi::{c_char, c_void, CStr};
use std::time::{Duration, Instant};

/// Hold a reference for the entire call, including calls through the returned
/// table. GetModuleHandleEx only finds a module already in the process.
#[cfg(windows)]
fn with_export(module: &CStr, symbol: &CStr, call: impl FnOnce(*mut c_void) -> bool) -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleExA(flags: u32, name: *const c_char, out: *mut *mut c_void) -> i32;
        fn GetProcAddress(module: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
    }
    struct BorrowedDll(*mut c_void);
    impl Drop for BorrowedDll {
        fn drop(&mut self) {
            unsafe { FreeLibrary(self.0) };
        }
    }
    let mut handle = std::ptr::null_mut();
    if unsafe { GetModuleHandleExA(0, module.as_ptr(), &mut handle) } == 0 {
        return false;
    }
    let dll = BorrowedDll(handle);
    let address = unsafe { GetProcAddress(dll.0, symbol.as_ptr()) };
    !address.is_null() && call(address)
}

#[cfg(not(windows))]
fn with_export(_: &CStr, _: &CStr, _: impl FnOnce(*mut c_void) -> bool) -> bool {
    false
}

#[cfg(any(not(vise_adapter), test))]
pub use host::{available, clear, enqueue, show};

#[cfg(any(not(vise_adapter), test))]
mod host {
    use super::*;
    use std::{collections::VecDeque, ffi::CString, mem::size_of, sync::Mutex};

    type GetUi = unsafe extern "C" fn(*mut c_void, u32) -> i32;
    type NoticeShow = unsafe extern "C" fn(
        *mut c_void,
        i32,
        *const c_char,
        *const c_char,
        u64,
        f32,
        *const *const c_char,
        u32,
        *mut u32,
    ) -> i32;

    // The getter copies up to the requested byte count. Only request the
    // stable prefix ending at notice_show, never a particular release's tail.
    #[repr(C)]
    #[derive(Default)]
    struct Ui {
        size: u32,
        version: u32,
        available: u32,
        reserved: u32,
        ctx: *mut c_void,
        status: *const c_void,
        notice_show: Option<NoticeShow>,
    }

    fn query(get: GetUi, use_table: impl FnOnce(&Ui) -> bool) -> bool {
        let mut ui = Ui::default();
        let size = size_of::<Ui>() as u32;
        let ok = unsafe { get((&mut ui as *mut Ui).cast(), size) };
        ok == 1
            && ui.size >= size
            && ui.version == 1
            && ui.available == 1
            && ui.notice_show.is_some()
            && use_table(&ui)
    }

    fn with_ui(use_table: impl FnOnce(&Ui) -> bool) -> bool {
        with_export(c"vise_core.dll", c"vise_core_get_gameui_api", |address| {
            // SAFETY: documented C export, held until use_table returns.
            query(
                unsafe { std::mem::transmute::<*mut c_void, GetUi>(address) },
                use_table,
            )
        })
    }

    /// The table exists. Individual surfaces can still reject a request.
    pub fn available() -> bool {
        with_ui(|_| true)
    }

    fn text(s: &str) -> Option<CString> {
        if s.chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        {
            return None;
        }
        let s = s.trim();
        if s.is_empty() {
            return None;
        }
        if s.len() <= 255 {
            return CString::new(s).ok();
        }
        let mut end = 252;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        CString::new(format!("{}…", &s[..end])).ok()
    }

    fn post(ui: &Ui, sender: &CStr, message: &CStr) -> bool {
        const CARD: i32 = 4; // Friendly kind, not the underlying HUD type 12.
        let Some(notice_show) = ui.notice_show else {
            return false;
        };
        let mut id = 0;
        // VISE copies literal strings during this synchronous call. The card
        // expires on its own and owns no picture, prompt or persistent item.
        let status = unsafe {
            notice_show(
                ui.ctx,
                CARD,
                sender.as_ptr(),
                message.as_ptr(),
                0,
                4.0,
                std::ptr::null(),
                0,
                &mut id,
            )
        };
        status == 0 // VISE_OK: accepted by the game's queue.
    }

    /// Direct delivery for a VISE script callback only. Other callers enqueue.
    pub fn show(sender: &str, message: &str) -> bool {
        let (Some(sender), Some(message)) = (text(sender), text(message)) else {
            return false;
        };
        with_ui(|ui| post(ui, &sender, &message))
    }

    struct Pending {
        source: String,
        sender: CString,
        message: CString,
        created: Instant,
    }

    struct Queue {
        items: VecDeque<Pending>,
        last: Option<Instant>,
    }
    impl Queue {
        const fn new() -> Self {
            Self {
                items: VecDeque::new(),
                last: None,
            }
        }
        fn push(&mut self, item: Pending) {
            if self.items.len() >= 4 {
                self.items.pop_front();
            }
            self.items.push_back(item);
        }
        fn next(&mut self, now: Instant) -> Option<Pending> {
            if self
                .last
                .is_some_and(|last| now.saturating_duration_since(last) < Duration::from_secs(2))
            {
                return None;
            }
            while let Some(item) = self.items.pop_front() {
                if now.saturating_duration_since(item.created) < Duration::from_secs(10) {
                    self.last = Some(now);
                    return Some(item);
                }
            }
            None
        }
        fn clear(&mut self, source: &str) {
            self.items.retain(|p| p.source != source);
        }
    }
    static QUEUE: Mutex<Queue> = Mutex::new(Queue::new());

    /// Does not enter the game or call the HUD from a UI/IPC callback.
    pub fn enqueue(source: &str, sender: &str, message: &str) {
        let (Some(sender), Some(message)) = (text(sender), text(message)) else {
            return;
        };
        if let Ok(mut queue) = QUEUE.lock() {
            queue.push(Pending {
                source: source.into(),
                sender,
                message,
                created: Instant::now(),
            });
        }
    }

    pub fn clear(source: &str) {
        if let Ok(mut queue) = QUEUE.lock() {
            queue.clear(source);
        }
    }

    // Called only by the optional VISE script-tick adapter. Release our queue
    // lock before entering VISE, and never retry an uncertain post twice.
    #[no_mangle]
    pub extern "C" fn MangoPhone_PumpHud_v1() -> u32 {
        let Some(item) = QUEUE
            .try_lock()
            .ok()
            .and_then(|mut q| q.next(Instant::now()))
        else {
            return 0;
        };
        u32::from(with_ui(|ui| post(ui, &item.sender, &item.message)))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        unsafe extern "C" fn card(
            ctx: *mut c_void,
            kind: i32,
            a: *const c_char,
            b: *const c_char,
            picture: u64,
            seconds: f32,
            answers: *const *const c_char,
            count: u32,
            id: *mut u32,
        ) -> i32 {
            if ctx.is_null()
                || kind != 4
                || a.is_null()
                || b.is_null()
                || picture != 0
                || seconds != 4.0
                || !answers.is_null()
                || count != 0
                || id.is_null()
                || CStr::from_ptr(a) != c"Mango"
                || CStr::from_ptr(b) != c"Bonjour!"
            {
                return 1;
            }
            *id = 32;
            0
        }
        unsafe extern "C" fn get(out: *mut c_void, len: u32) -> i32 {
            if len != size_of::<Ui>() as u32 {
                return 0;
            }
            out.cast::<Ui>().write(Ui {
                size: len,
                version: 1,
                available: 1,
                ctx: out,
                notice_show: Some(card),
                ..Default::default()
            });
            1
        }
        #[test]
        fn native_card_uses_both_strings_and_honors_errors() {
            #[cfg(target_pointer_width = "64")]
            assert_eq!(size_of::<Ui>(), 40);
            assert!(query(get, |ui| post(ui, c"Mango", c"Bonjour!")));
            assert!(!query(get, |ui| post(ui, c"Mango", c"Rejected")));
        }
        #[test]
        fn rejects_partial_incompatible_and_disabled_tables() {
            unsafe extern "C" fn short(out: *mut c_void, n: u32) -> i32 {
                get(out, n);
                (*out.cast::<Ui>()).size = n - 1;
                1
            }
            unsafe extern "C" fn wrong(out: *mut c_void, n: u32) -> i32 {
                get(out, n);
                (*out.cast::<Ui>()).version += 1;
                1
            }
            unsafe extern "C" fn disabled(out: *mut c_void, n: u32) -> i32 {
                get(out, n);
                (*out.cast::<Ui>()).available = 0;
                1
            }
            unsafe extern "C" fn missing(out: *mut c_void, n: u32) -> i32 {
                get(out, n);
                (*out.cast::<Ui>()).notice_show = None;
                1
            }
            for f in [short as GetUi, wrong, disabled, missing] {
                assert!(!query(f, |_| panic!("incompatible table was used")));
            }
            assert!(!with_export(c"MissingPhoneMock.dll", c"nope", |_| true));
        }
        #[test]
        fn unicode_limit_controls_and_empty_fields() {
            assert_eq!(text(&"é".repeat(135)).unwrap().as_bytes().len(), 255);
            assert_eq!(text("  Café  ").unwrap().to_str().unwrap(), "Café");
            for bad in [" ", "a\0b", "foo\n", "a\u{2028}b", "\u{0085}"] {
                assert!(text(bad).is_none());
            }
        }
        #[test]
        fn queue_expires_drops_oldest_and_clears_only_the_owner() {
            let mut queue = Queue::new();
            let now = Instant::now();
            for source in ["old", "A", "B", "A", "C"] {
                queue.push(Pending {
                    source: source.into(),
                    sender: text("App").unwrap(),
                    message: text("Hi").unwrap(),
                    created: now,
                });
            }
            queue.clear("A");
            assert_eq!(queue.next(now).unwrap().source, "B");
            assert!(queue.next(now).is_none());
            assert!(queue.next(now + Duration::from_secs(10)).is_none());
            assert!(queue.items.is_empty());
        }
    }
}

// This small companion is separately hot-reloadable. It uses no phone hooks,
// never runs initialization in DllMain and makes no permanent registrations.
#[cfg(any(vise_adapter, test))]
mod adapter {
    use super::*;
    use std::{mem::size_of, sync::Mutex};

    #[repr(C)]
    #[derive(Default)]
    struct View {
        data: *const c_char,
        len: usize,
    }
    fn view(s: &'static str) -> View {
        View {
            data: s.as_ptr().cast(),
            len: s.len(),
        }
    }
    #[repr(C)]
    #[derive(Default)]
    pub struct Info {
        size: u32,
        major: u16,
        minor: u16,
        name: View,
        version: View,
        author: View,
    }
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Handle {
        id: u32,
        generation: u32,
    }
    type Tick = extern "C" fn(*mut c_void, f64);
    type Register = unsafe extern "C" fn(*mut c_void, Tick, *mut c_void, *mut Handle) -> i32;
    type Unregister = unsafe extern "C" fn(*mut c_void, Handle) -> i32;
    #[repr(C)]
    #[derive(Default)]
    pub struct Host {
        size: u32,
        major: u16,
        minor: u16,
        ctx: *mut c_void,
        log: *const c_void,
        register_tick: Option<Register>,
        unregister_tick: Option<Unregister>,
    }

    static HANDLE: Mutex<Option<Handle>> = Mutex::new(None);
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);

    extern "C" fn tick(_: *mut c_void, _: f64) {
        {
            let Ok(mut last) = LAST.try_lock() else {
                return;
            };
            if last.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) {
                return;
            }
            *last = Some(Instant::now());
        }
        with_export(c"MangoPhone.dll", c"MangoPhone_PumpHud_v1", |p| {
            type Pump = unsafe extern "C" fn() -> u32;
            unsafe { (std::mem::transmute::<*mut c_void, Pump>(p))() == 1 }
        });
    }

    /// # Safety
    /// VISE passes its host table and a writable plugin info struct at init.
    #[no_mangle]
    pub unsafe extern "C" fn vise_plugin_init(host: *const Host, info: *mut Info) -> i32 {
        if host.is_null() || info.is_null() {
            return 1;
        }
        if (*host).size < size_of::<Host>() as u32 || (*host).major != 1 {
            return 2;
        }
        let Some(register) = (*host).register_tick else {
            return 3;
        };
        if (*host).unregister_tick.is_none() {
            return 3;
        }
        let Ok(mut slot) = HANDLE.try_lock() else {
            return 7;
        };
        if slot.is_some() {
            return 4;
        }
        info.write(Info {
            size: size_of::<Info>() as u32,
            major: 1,
            minor: 0,
            name: view("MangoNotice"),
            version: view("1.0.0"),
            author: view("Lorkydey"),
        });
        let mut handle = Handle::default();
        let result = register((*host).ctx, tick, std::ptr::null_mut(), &mut handle);
        if result == 0 {
            if handle.id == 0 {
                return 8;
            }
            *slot = Some(handle);
        }
        result
    }

    /// # Safety
    /// The host table belongs to the VISE session that initialized this plugin.
    #[no_mangle]
    pub unsafe extern "C" fn vise_plugin_shutdown(host: *const Host) {
        if host.is_null() || (*host).size < size_of::<Host>() as u32 || (*host).major != 1 {
            return;
        }
        let handle = HANDLE.lock().ok().and_then(|mut slot| slot.take());
        if let (Some(unregister), Some(handle)) = ((*host).unregister_tick, handle) {
            unregister((*host).ctx, handle);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        unsafe extern "C" fn register(
            ctx: *mut c_void,
            callback: Tick,
            user: *mut c_void,
            out: *mut Handle,
        ) -> i32 {
            (*ctx.cast::<u32>()) += 1;
            *out = Handle {
                id: 33,
                generation: 2,
            };
            callback(user, 0.016);
            0
        }
        unsafe extern "C" fn unregister(ctx: *mut c_void, h: Handle) -> i32 {
            if h.id == 33 && h.generation == 2 {
                (*ctx.cast::<u32>()) -= 1;
            }
            0
        }
        #[test]
        fn script_tick_registration_and_shutdown_are_paired() {
            let mut count = 0u32;
            let mut host = Host {
                size: size_of::<Host>() as u32,
                major: 1,
                minor: 7,
                ctx: (&mut count as *mut u32).cast(),
                ..Default::default()
            };
            let mut info = Info::default();
            unsafe {
                assert_eq!(vise_plugin_init(&host, &mut info), 3);
                host.register_tick = Some(register);
                host.unregister_tick = Some(unregister);
                assert_eq!(vise_plugin_init(&host, &mut info), 0);
                assert_eq!(info.name.len, "MangoNotice".len());
                assert_eq!(vise_plugin_init(&host, &mut info), 4);
                assert_eq!(count, 1);
                vise_plugin_shutdown(&host);
                vise_plugin_shutdown(&host);
                assert_eq!(count, 0);
            }
        }
    }
}
