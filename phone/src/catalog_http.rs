//! Single public catalog, no dynamically supplied URLs. Never run on the game thread.
pub const LIMIT: usize = 512 * 1024;
#[cfg(not(windows))]
pub fn fetch() -> Option<Vec<u8>> {
    None
}

#[cfg(windows)]
pub fn fetch() -> Option<Vec<u8>> {
    use std::{
        ffi::c_void,
        ptr::{null, null_mut},
        time::{Duration, Instant},
    };
    use windows_sys::Win32::Networking::WinHttp::*;
    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
    fn checked(h: *mut c_void) -> Option<Handle> {
        if h.is_null() {
            None
        } else {
            Some(Handle(h))
        }
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }
    let started = Instant::now();
    // Synchronous WinHTTP session on a worker. Handles drop in reverse creation order.
    unsafe {
        let session = checked(WinHttpOpen(
            wide("PhoneVI-SDK/0.4").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 4000, 4000, 4000, 5000) == 0 {
            return None;
        }
        let connection = checked(WinHttpConnect(
            session.0,
            wide("raw.githubusercontent.com").as_ptr(),
            443,
            0,
        ))?;
        let req = checked(WinHttpOpenRequest(
            connection.0,
            wide("GET").as_ptr(),
            wide("/Lorkydey/phone-vi-sdk/main/phone/catalog/apps.json").as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let flags =
            WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS;
        if WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&flags as *const u32).cast(),
            4,
        ) == 0
            || WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return None;
        }
        let (mut status, mut length) = (0u32, 4u32);
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut length,
            null_mut(),
        ) == 0
            || status != 200
        {
            return None;
        }
        let mut data = Vec::new();
        let mut buf = [0u8; 8192];
        while started.elapsed() < Duration::from_secs(18) {
            let mut size = 0;
            if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut size) == 0 {
                return None;
            }
            if size == 0 {
                return Some(data);
            }
            if data.len() + size as usize > LIMIT {
                return None;
            }
            data.extend_from_slice(&buf[..size as usize]);
        }
        None
    }
}
