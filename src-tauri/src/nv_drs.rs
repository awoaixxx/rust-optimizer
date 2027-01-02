//! Shared NVIDIA DRS (`nvapi64.dll`) helper with in-process caching.
//!
//! Previously, `tasks.rs` and `tools.rs` each duplicated `NvDrsApplicationV1`,
//! `NvDrsProfile`, `nv_fn!`, and `LoadLibraryW("nvapi64.dll")` and reloaded the
//! entire DRS database on every keystroke in the UI.

use std::ffi::c_void;
use std::mem::{size_of, transmute, zeroed};
use std::sync::{Mutex, OnceLock};

use windows::core::PCWSTR;
use windows::Win32::Foundation::FreeLibrary;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

#[repr(C)]
struct NvDrsApplicationV1 {
    version: u32,
    is_predefined: u32,
    app_name: [u16; 2048],
    user_friendly_name: [u16; 2048],
    launcher: [u16; 2048],
}

#[repr(C)]
struct NvDrsProfile {
    version: u32,
    profile_name: [u16; 2048],
    gpu_support: u32,
    is_predefined: u32,
    num_of_apps: u32,
    num_of_settings: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NvSettingValue {
    u32_val: u32,
    _pad: [u8; 4096],
}

#[repr(C)]
struct NvDrsSettingV1 {
    version: u32,
    setting_name: [u16; 2048],
    setting_id: u32,
    setting_type: u32,
    setting_location: u32,
    is_current_predefined: u32,
    is_predefined_valid: u32,
    predefined_value: NvSettingValue,
    current_value: NvSettingValue,
}

type NvQueryInterface = extern "C" fn(u32) -> *const c_void;

unsafe fn query_fn<T: Copy>(qi: NvQueryInterface, id: u32) -> Option<T> {
    let p = qi(id);
    if p.is_null() {
        return None;
    }
    Some(std::mem::transmute_copy(&p))
}

unsafe fn with_drs_session<R>(f: impl FnOnce(NvQueryInterface, *mut c_void) -> Result<R, i32>) -> Result<R, i32> {
    let dll_w: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
    let hmod = LoadLibraryW(PCWSTR(dll_w.as_ptr())).map_err(|_| -100)?;
    let res = (|| -> Result<R, i32> {
        let qi_addr = GetProcAddress(hmod, windows::core::s!("nvapi_QueryInterface")).ok_or(-1)?;
        let qi: NvQueryInterface = transmute(qi_addr);

        let init: extern "C" fn() -> i32 = query_fn(qi, 0x0150_E828).ok_or(-2)?;
        let create_sess: extern "C" fn(*mut *mut c_void) -> i32 = query_fn(qi, 0x0694_D52E).ok_or(-2)?;
        let dest_sess: extern "C" fn(*mut c_void) -> i32 = query_fn(qi, 0xDAD9_CFF8).ok_or(-2)?;
        let load_set: extern "C" fn(*mut c_void) -> i32 = query_fn(qi, 0x375D_BD6B).ok_or(-2)?;

        let rc = init();
        if rc != 0 {
            return Err(rc);
        }
        let mut sess: *mut c_void = std::ptr::null_mut();
        let rc = create_sess(&mut sess);
        if rc != 0 || sess.is_null() {
            return Err(if rc != 0 { rc } else { -3 });
        }
        let inner = (|| -> Result<R, i32> {
            let rc = load_set(sess);
            if rc != 0 {
                return Err(rc);
            }
            f(qi, sess)
        })();
        let _ = dest_sess(sess);
        inner
    })();
    let _ = FreeLibrary(hmod);
    res
}

fn utf16_z_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).trim().to_string()
}

/// Apply DWORD settings to the NVIDIA Base Profile and save.
/// Returns `Err(-100)` when `nvapi64.dll` is not present on the system.
pub fn apply_base_dword_settings(settings: &[(&str, u32, u32)]) -> Result<(usize, Vec<String>), i32> {
    unsafe {
        with_drs_session(|qi, sess| {
            let get_base: extern "C" fn(*mut c_void, *mut *mut c_void) -> i32 =
                query_fn(qi, 0xDA84_66A0).ok_or(-2)?;
            let set_setting: extern "C" fn(*mut c_void, *mut c_void, *const NvDrsSettingV1) -> i32 =
                query_fn(qi, 0x577D_D202).ok_or(-2)?;
            let save_set: extern "C" fn(*mut c_void) -> i32 =
                query_fn(qi, 0xFCBC_7E14).ok_or(-2)?;

            let mut base_prof: *mut c_void = std::ptr::null_mut();
            let rc = get_base(sess, &mut base_prof);
            if rc != 0 || base_prof.is_null() {
                return Err(rc);
            }
            let mut applied = 0usize;
            let mut skipped = Vec::new();
            for &(label, id, val) in settings {
                let mut st: NvDrsSettingV1 = zeroed();
                st.version = (1 << 16) | (size_of::<NvDrsSettingV1>() as u32);
                st.setting_id = id;
                st.setting_type = 0; // NVDRS_DWORD_TYPE
                st.current_value.u32_val = val;
                let rc = set_setting(sess, base_prof, &st);
                if rc == 0 {
                    applied += 1;
                } else {
                    skipped.push(format!("{label}(0x{id:08X}={rc})"));
                }
            }
            let rc = save_set(sess);
            if rc != 0 {
                return Err(rc);
            }
            Ok((applied, skipped))
        })
    }
}

/// Find the existing NVIDIA DRS profile name that owns `exe_name`.
pub fn find_existing_profile(exe_name: &str) -> Option<String> {
    unsafe {
        with_drs_session(|qi, sess| {
            let find_app: extern "C" fn(*mut c_void, *const u16, *mut *mut c_void, *mut NvDrsApplicationV1) -> i32 =
                query_fn(qi, 0xEEE5_66B2).ok_or(-2)?;
            let get_prof: extern "C" fn(*mut c_void, *mut c_void, *mut NvDrsProfile) -> i32 =
                query_fn(qi, 0x61CD_6FD6).ok_or(-2)?;

            let exe_w: Vec<u16> = exe_name.encode_utf16().chain(std::iter::once(0)).collect();
            let mut h_prof: *mut c_void = std::ptr::null_mut();
            let mut app: NvDrsApplicationV1 = zeroed();
            app.version = (1 << 16) | (size_of::<NvDrsApplicationV1>() as u32);
            if find_app(sess, exe_w.as_ptr(), &mut h_prof, &mut app) != 0 || h_prof.is_null() {
                return Err(0);
            }
            let mut prof: NvDrsProfile = zeroed();
            prof.version = (1 << 16) | (size_of::<NvDrsProfile>() as u32);
            if get_prof(sess, h_prof, &mut prof) != 0 {
                return Err(0);
            }
            let name = utf16_z_to_string(&prof.profile_name);
            if name.is_empty() {
                Err(0)
            } else {
                Ok(name)
            }
        })
        .ok()
    }
}

/// Enumerate all profile names from NVIDIA DRS (cached per process lifetime).
pub fn enum_profiles() -> Vec<String> {
    static CACHE: OnceLock<Mutex<Option<Vec<String>>>> = OnceLock::new();
    let lock = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = lock.lock() {
        if let Some(ref cached) = *guard {
            return cached.clone();
        }
    }

    let list = unsafe {
        with_drs_session(|qi, sess| {
            let enum_prof: extern "C" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
                query_fn(qi, 0xBC37_1EE0).ok_or(-2)?;
            let get_prof: extern "C" fn(*mut c_void, *mut c_void, *mut NvDrsProfile) -> i32 =
                query_fn(qi, 0x61CD_6FD6).ok_or(-2)?;

            let mut out = Vec::new();
            let mut idx: u32 = 0;
            loop {
                let mut h_prof: *mut c_void = std::ptr::null_mut();
                if enum_prof(sess, idx, &mut h_prof) != 0 || h_prof.is_null() {
                    break;
                }
                let mut prof: NvDrsProfile = zeroed();
                prof.version = (1 << 16) | (size_of::<NvDrsProfile>() as u32);
                if get_prof(sess, h_prof, &mut prof) == 0 {
                    let name = utf16_z_to_string(&prof.profile_name);
                    if !name.is_empty() {
                        out.push(name);
                    }
                }
                idx += 1;
            }
            out.sort_by_key(|a| a.to_ascii_lowercase());
            out.dedup();
            Ok(out)
        })
        .unwrap_or_default()
    };

    if !list.is_empty() {
        if let Ok(mut guard) = lock.lock() {
            *guard = Some(list.clone());
        }
    }
    list
}

/// Find the first executable name inside an existing NVIDIA DRS profile (cached per profile).
pub fn find_first_exe_in_profile(profile_name: &str) -> Option<String> {
    use std::collections::HashMap;
    static EXE_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    let key = profile_name.to_ascii_lowercase();
    let lock = EXE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = lock.lock() {
        if let Some(hit) = guard.get(&key) {
            return hit.clone();
        }
    }

    let found = unsafe {
        with_drs_session(|qi, sess| {
            let find_prof: extern "C" fn(*mut c_void, *const u16, *mut *mut c_void) -> i32 =
                query_fn(qi, 0x7E4A_9A0B).ok_or(-2)?;
            let enum_apps: extern "C" fn(*mut c_void, *mut c_void, u32, *mut u32, *mut NvDrsApplicationV1) -> i32 =
                query_fn(qi, 0x7FA2_173A).ok_or(-2)?;

            let prof_w: Vec<u16> = profile_name.encode_utf16().chain(std::iter::once(0)).collect();
            let mut h_prof: *mut c_void = std::ptr::null_mut();
            if find_prof(sess, prof_w.as_ptr(), &mut h_prof) != 0 || h_prof.is_null() {
                return Err(0);
            }
            let mut count: u32 = 1;
            let mut app: NvDrsApplicationV1 = zeroed();
            app.version = (1 << 16) | (size_of::<NvDrsApplicationV1>() as u32);
            if enum_apps(sess, h_prof, 0, &mut count, &mut app) == 0 && count > 0 {
                let s = utf16_z_to_string(&app.app_name);
                if !s.is_empty() {
                    return Ok(s);
                }
            }
            Err(0)
        })
        .ok()
    };

    if let Ok(mut guard) = lock.lock() {
        guard.insert(key, found.clone());
    }
    found
}
