//! Minimal, safe x64 detour engine (Microsoft x64 ABI).
//!
//! Layout inside our relay page (allocated within +/- 1 GiB of `target` when
//! possible so a 5-byte `E9 rel32` jump suffices):
//!
//! ```text
//! target:    E9 rel32              ; jmp relay (over `displaced.len()` bytes)
//! relay:     FF 25 00000000 <hook> ; jmp [rip+0]; imm64
//! original:  <displaced bytes>
//!            FF 25 00000000 <target + displaced.len()>
//! ```
//!
//! Only whole, non-branching, non-RIP-relative prologue instructions are
//! supported in `v0.01`/`v0.02`. Every target's bytes are verified before any
//! write occurs.

use std::sync::atomic::{AtomicUsize, Ordering};

/// `jmp qword ptr [rip + 0]` followed by an 8-byte absolute target address.
const ABS_JMP: [u8; 6] = [0xFF, 0x25, 0x00, 0x00, 0x00, 0x00];
const ABS_JMP_LEN: usize = ABS_JMP.len() + 8; // 14 bytes
const MIN_DISPLACED: usize = 5;
const MAX_DISPLACED: usize = 19;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetourError {
    BadLength(usize),
    SignatureMismatch,
    AllocFailed,
    OutOfReach,
    ProtectFailed,
}

/// Encodes a 5-byte relative `JMP rel32` from `from` to `to`.
pub fn encode_rel_jmp(from: usize, to: usize) -> Result<[u8; 5], DetourError> {
    let next = from.wrapping_add(5) as i128;
    let diff = to as i128 - next;
    if diff < i32::MIN as i128 || diff > i32::MAX as i128 {
        return Err(DetourError::OutOfReach);
    }
    let rel = (diff as i32).to_le_bytes();
    Ok([0xE9, rel[0], rel[1], rel[2], rel[3]])
}

/// Encodes a 14-byte absolute indirect jump `jmp qword ptr [rip+0]; imm64`.
pub fn encode_abs_jmp(target: usize) -> [u8; ABS_JMP_LEN] {
    let mut out = [0u8; ABS_JMP_LEN];
    out[..6].copy_from_slice(&ABS_JMP);
    out[6..14].copy_from_slice(&(target as u64).to_le_bytes());
    out
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use std::sync::Mutex;

    const MEM_COMMIT: u32 = 0x1000;
    const MEM_RESERVE: u32 = 0x2000;
    const PAGE_EXECUTE_READ: u32 = 0x20;
    const PAGE_EXECUTE_READWRITE: u32 = 0x40;
    const PAGE_SIZE: usize = 0x1000;
    const SLOT_SIZE: usize = 64;
    const SEARCH_STEP: usize = 0x10000; // 64 KiB allocation granularity
    const MAX_REACH: usize = 0x6000_0000; // 1.5 GiB (safely inside +/- 2 GiB)

    #[link(name = "kernel32")]
    extern "system" {
        fn VirtualAlloc(
            lp_address: *mut c_void,
            dw_size: usize,
            fl_allocation_type: u32,
            fl_protect: u32,
        ) -> *mut c_void;
        fn VirtualProtect(
            lp_address: *mut c_void,
            dw_size: usize,
            fl_new_protect: u32,
            lpfl_old_protect: *mut u32,
        ) -> i32;
        fn FlushInstructionCache(
            h_process: *mut c_void,
            lp_base_address: *const c_void,
            dw_size: usize,
        ) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
    }

    static PAGES: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

    fn alloc_slot_near(target: usize) -> Result<usize, DetourError> {
        let mut pages = PAGES.lock().unwrap_or_else(|e| e.into_inner());
        for (base, used) in pages.iter_mut() {
            let slot = *base + *used;
            if *used + SLOT_SIZE <= PAGE_SIZE && encode_rel_jmp(target, slot).is_ok() {
                *used += SLOT_SIZE;
                return Ok(slot);
            }
        }

        let aligned = target & !(SEARCH_STEP - 1);
        let mut offset = SEARCH_STEP;
        while offset <= MAX_REACH {
            for candidate in [aligned.checked_sub(offset), aligned.checked_add(offset)] {
                let Some(addr) = candidate else { continue };
                if addr == 0 {
                    continue;
                }
                let p = unsafe {
                    VirtualAlloc(
                        addr as *mut c_void,
                        PAGE_SIZE,
                        MEM_COMMIT | MEM_RESERVE,
                        PAGE_EXECUTE_READWRITE,
                    )
                };
                if !p.is_null() {
                    let base = p as usize;
                    if encode_rel_jmp(target, base).is_ok() {
                        pages.push((base, SLOT_SIZE));
                        return Ok(base);
                    }
                }
            }
            offset += SEARCH_STEP;
        }
        Err(DetourError::AllocFailed)
    }

    /// Installs a detour at `target`, verifying `displaced` bytes first.
    ///
    /// # Safety
    /// - `target` must point to readable/executable mapped code with at least
    ///   `displaced.len()` bytes.
    /// - `displaced` must consist of whole instructions with no relative
    ///   branches or RIP-relative operands.
    /// - `hook` must match the target's Microsoft x64 ABI signature and remain
    ///   valid for the lifetime of the process.
    pub unsafe fn install(
        target: usize,
        displaced: &[u8],
        hook: usize,
        original_out: &AtomicUsize,
    ) -> Result<(), DetourError> {
        let len = displaced.len();
        if !(MIN_DISPLACED..=MAX_DISPLACED).contains(&len) {
            return Err(DetourError::BadLength(len));
        }

        let live = unsafe { std::slice::from_raw_parts(target as *const u8, len) };
        if live != displaced {
            return Err(DetourError::SignatureMismatch);
        }

        let slot = alloc_slot_near(target)?;
        let relay_jmp = encode_abs_jmp(hook);
        let orig_addr = slot + ABS_JMP_LEN;
        let back_jmp = encode_abs_jmp(target + len);
        let entry_jmp = encode_rel_jmp(target, slot)?;

        unsafe {
            let slot_ptr = slot as *mut u8;
            // relay -> hook
            std::ptr::copy_nonoverlapping(relay_jmp.as_ptr(), slot_ptr, ABS_JMP_LEN);
            // original: displaced bytes + jmp back
            let orig_ptr = orig_addr as *mut u8;
            std::ptr::copy_nonoverlapping(displaced.as_ptr(), orig_ptr, len);
            std::ptr::copy_nonoverlapping(back_jmp.as_ptr(), orig_ptr.add(len), ABS_JMP_LEN);
            FlushInstructionCache(GetCurrentProcess(), slot_ptr as *const c_void, SLOT_SIZE);
        }

        // Publish original trampoline before patching target entry.
        original_out.store(orig_addr, Ordering::Release);

        let mut old_prot = 0u32;
        let ok = unsafe {
            VirtualProtect(
                target as *mut c_void,
                len,
                PAGE_EXECUTE_READWRITE,
                &mut old_prot,
            )
        };
        if ok == 0 {
            return Err(DetourError::ProtectFailed);
        }

        unsafe {
            let dst = target as *mut u8;
            std::ptr::copy_nonoverlapping(entry_jmp.as_ptr(), dst, 5);
            for i in 5..len {
                dst.add(i).write(0x90); // NOP padding
            }
            FlushInstructionCache(GetCurrentProcess(), dst as *const c_void, len);
            let mut tmp = 0u32;
            let _ = VirtualProtect(
                target as *mut c_void,
                len,
                old_prot.max(PAGE_EXECUTE_READ),
                &mut tmp,
            );
        }

        Ok(())
    }
}

#[cfg(windows)]
pub use win::install;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_forward_rel_jmp() {
        let j = encode_rel_jmp(0x1000, 0x1050).unwrap();
        assert_eq!(j, [0xE9, 0x4B, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn encodes_backward_rel_jmp() {
        let j = encode_rel_jmp(0x1050, 0x1000).unwrap();
        assert_eq!(j, [0xE9, 0xAB, 0xFF, 0xFF, 0xFF]);
    }

    #[test]
    fn rejects_out_of_reach_rel_jmp() {
        assert_eq!(
            encode_rel_jmp(0x1000, 0x1_0000_0000),
            Err(DetourError::OutOfReach)
        );
    }

    #[test]
    fn encodes_abs_jmp() {
        let j = encode_abs_jmp(0x1122_3344_5566_7788);
        assert_eq!(&j[..6], &ABS_JMP);
        assert_eq!(&j[6..], &[0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
    }
}
