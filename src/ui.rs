//! Liquid Frosted Glass 4-page native Win32 UI for rust-optimizer.
//!
//! Architecture:
//!   - Frameless true rounded window (WS_POPUP + SetWindowRgn + DWM rounded corners)
//!   - 32-bit BGRA software liquid-glass compositor (real Gaussian-blurred ambient
//!     backdrop, frosted milk glass alpha blending, diagonal specular rim highlights,
//!     animated light sheen sweeps, soft ambient drop shadows, sub-pixel SDF corners)
//!   - Left vertical frosted-glass banner: 优化 / 安装 / 工具 / 日志 with sliding pill
//!   - Minimalist single-CTA hero stage on 优化 / 安装 / 工具 (single English `Start` button)
//!     and spacious frosted-glass console on 日志 (`Export` CTA)
//!   - Top-right animated Settings gear icon opening a slide-in frosted-glass drawer
//!     containing all toggles (default ON), per-item Run/Install/Site, and tool controls
//!   - Full smooth animations: page cross-fade & slide, sliding nav indicator, settings
//!     drawer slide, per-button hover sheen & press compression, sliding toggle knobs,
//!     rotating gear icon, and subtle breathing/progress halo ring around `Start`

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWCP_ROUND, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::Graphics::Gdi::{
    AlphaBlend, BeginPaint, BitBlt, CreateBitmap, CreateCompatibleDC, CreateDIBSection,
    CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteDC, DeleteObject,
    DrawTextW, EndPaint, GetMonitorInfoW, InvalidateRect, LineTo, MonitorFromPoint, MoveToEx, Polygon, Polyline,
    ScreenToClient, SelectClipRgn, SelectObject, SetBkColor, SetBkMode, SetTextColor, SetWindowRgn,
    AC_SRC_ALPHA, AC_SRC_OVER, BACKGROUND_MODE, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    BLENDFUNCTION, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT, DT_SINGLELINE,
    DT_VCENTER, DT_WORDBREAK, FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, HBITMAP, HBRUSH, HDC, HFONT,
    MONITORINFO, MONITOR_DEFAULTTOPRIMARY, OPAQUE, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID,
    SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Controls::RichEdit::{
    CFE_BOLD, CFM_BOLD, CFM_COLOR, CHARFORMAT2W, EM_EXLIMITTEXT, EM_SETBKGNDCOLOR,
    EM_SETCHARFORMAT, SCF_SELECTION,
};
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, EM_REPLACESEL, EM_SETLIMITTEXT, EM_SETRECT, EM_SETSEL,
    ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, WM_MOUSELEAVE,
};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, FOS_FILEMUSTEXIST,
    FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::apps::{self, APPS, APP_COUNT};
use crate::logger::{self, Level};
use crate::tasks::{self, StepOutcome, STEP_COUNT, STEP_META};
use crate::tools::{self, OverlayMode};

// ---------------------------------------------------------------- constants

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const ICON_SIZE: i32 = 48;

// External WM_COMMAND IDs (kept stable for scripts/ui-smoke.ps1)
const ID_NAV_OPT: i32 = 50;
const ID_NAV_TOOLS: i32 = 51;
const ID_NAV_APPS: i32 = 52;
const ID_NAV_LOGS: i32 = 53;
const ID_SETTINGS_TOGGLE: i32 = 60;

// Native child control IDs
const ID_LOG: i32 = 302;
const ID_REC_EDIT: i32 = 410;
const ID_NPI_EXE_EDIT: i32 = 422;
const ID_NPI_LIST: i32 = 428;

// Virtual canvas control IDs (hit-tested & animated directly on GlassCanvas)
const VID_WIN_MIN: i32 = 10;
const VID_WIN_CLOSE: i32 = 11;
const VID_HERO_START: i32 = 20;
const VID_SETTINGS_CLOSE: i32 = 61;
const VID_SETTINGS_BACKDROP: i32 = 62;

const VID_OPT_ALL: i32 = 100;
const VID_OPT_NONE: i32 = 101;
const VID_OPT_SYS: i32 = 102;
const VID_OPT_TOGGLE_BASE: i32 = 110; // ..124
const VID_OPT_RUN_BASE: i32 = 140;    // ..154
const VID_OPT_NVIDIA_APP: i32 = 170;

const VID_APP_ALL: i32 = 200;
const VID_APP_NONE: i32 = 201;
const VID_APP_SILENT: i32 = 202;
const VID_APP_TOGGLE_BASE: i32 = 210;  // ..223
const VID_APP_INSTALL_BASE: i32 = 240; // ..253
const VID_APP_SITE_BASE: i32 = 270;    // ..283

const VID_TOOL_BSOD_SCAN: i32 = 300;
const VID_TOOL_BSOD_OPEN: i32 = 301;
const VID_TOOL_REC_BROWSE: i32 = 302;
const VID_TOOL_REC_MOVE: i32 = 303;
const VID_TOOL_REC_TEMP: i32 = 304;
const VID_TOOL_REC_APPLY: i32 = 305;
const VID_TOOL_REC_REFRESH: i32 = 306;
const VID_TOOL_NPI_DL: i32 = 307;
const VID_TOOL_NPI_OPEN: i32 = 308;
const VID_TOOL_NPI_BROWSE: i32 = 309;
const VID_TOOL_NPI_SCAN: i32 = 310;
const VID_TOOL_NPI_DISABLE: i32 = 311;
const VID_TOOL_NPI_WHITELIST: i32 = 312;
const VID_TOOL_NPI_DEFAULT: i32 = 313;

const VID_LOG_COPY: i32 = 400;
const VID_LOG_EXPORT: i32 = 401;
const VID_LOG_DIR: i32 = 402;
const VID_LOG_CLEAR: i32 = 403;

const WM_APP_UPDATE: u32 = WM_APP + 1;
const TIMER_ANIM_ID: usize = 1;
const ANIM_INTERVAL_MS: u32 = 16;
const CF_UNICODETEXT_FMT: u32 = 13;

// Logical baseline @ 96 DPI — fits cleanly inside 1024x768 with rounded corners visible
const BASE_CLIENT_W: i32 = 980;
const BASE_CLIENT_H: i32 = 640;
const MIN_CLIENT_W: i32 = 860;
const MIN_CLIENT_H: i32 = 560;
const WIN_CORNER_R: i32 = 20;
const OUTER_PAD: i32 = 14;
const SIDEBAR_W: i32 = 152;
const DRAWER_W: i32 = 376;

// ---------------------------------------------------------------- palette (Cool Pearl Liquid Glass)

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

#[derive(Clone, Copy)]
struct Rgb(u8, u8, u8);

const COL_TEXT: COLORREF = rgb(0x1B, 0x22, 0x2C);
const COL_TEXT_SUB: COLORREF = rgb(0x4F, 0x59, 0x67);
const COL_TEXT_MUTED: COLORREF = rgb(0x7B, 0x85, 0x95);

const RGB_WHITE: Rgb = Rgb(0xFF, 0xFF, 0xFF);
const RGB_INK: Rgb = Rgb(0x28, 0x31, 0x3F);        // Deep smoked slate-charcoal
const RGB_INK_SOFT: Rgb = Rgb(0x45, 0x51, 0x63);
const RGB_TOGGLE_ON: Rgb = Rgb(0x3F, 0x86, 0x62);  // Calm muted sage green
const RGB_TOGGLE_OFF: Rgb = Rgb(0xCB, 0xD2, 0xDC);
const RGB_STEEL: Rgb = Rgb(0x4A, 0x6B, 0x8A);      // Restrained steel blue (active progress)
const RGB_AMBER: Rgb = Rgb(0xC9, 0x7A, 0x16);
const RGB_DANGER: Rgb = Rgb(0xC8, 0x43, 0x43);
const RGB_SHADOW: Rgb = Rgb(0x1E, 0x29, 0x3B);

// Frosted light-neutral console surface
const COL_LOG_BG: COLORREF = rgb(0xF3, 0xF5, 0xF8);
const COL_LOG_TEXT: COLORREF = rgb(0x2A, 0x33, 0x40);
const COL_LOG_TIME: COLORREF = rgb(0x88, 0x92, 0xA1);
const COL_LOG_BLUE: COLORREF = rgb(0x2E, 0x5F, 0x93);
const COL_LOG_GREEN: COLORREF = rgb(0x2F, 0x7D, 0x54);
const COL_LOG_AMBER: COLORREF = rgb(0xA9, 0x65, 0x14);
const COL_LOG_RED: COLORREF = rgb(0xB8, 0x3B, 0x3B);
const COL_INPUT_BG: COLORREF = rgb(0xFA, 0xFB, 0xFD);

// ---------------------------------------------------------------- easing helpers

fn clamp01(v: f32) -> f32 {
    if v < 0.0 { 0.0 } else if v > 1.0 { 1.0 } else { v }
}

fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - clamp01(t);
    1.0 - u * u * u
}

fn lerp_f(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = clamp01(t);
    Rgb(
        (a.0 as f32 + (b.0 as f32 - a.0 as f32) * t).round() as u8,
        (a.1 as f32 + (b.1 as f32 - a.1 as f32) * t).round() as u8,
        (a.2 as f32 + (b.2 as f32 - a.2 as f32) * t).round() as u8,
    )
}

fn move_toward(cur: f32, target: f32, step: f32) -> f32 {
    if (target - cur).abs() <= step {
        target
    } else if target > cur {
        cur + step
    } else {
        cur - step
    }
}

fn pt_in_rect(rc: RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

fn sc(val: i32, dpi: u32) -> i32 {
    ((val as f32 * dpi as f32) / 96.0).round() as i32
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ---------------------------------------------------------------- software liquid-glass surface

struct GlassSurface {
    w: i32,
    h: i32,
    bmp: HBITMAP,
    bits: *mut u32,
    backdrop: Vec<u32>,
    backdrop_blur: Vec<u32>,
    clip_y: Option<(i32, i32)>,
}

impl Default for GlassSurface {
    fn default() -> Self {
        Self {
            w: 0,
            h: 0,
            bmp: HBITMAP::default(),
            bits: std::ptr::null_mut(),
            backdrop: Vec::new(),
            backdrop_blur: Vec::new(),
            clip_y: None,
        }
    }
}

impl GlassSurface {
    unsafe fn destroy(&mut self) {
        if !self.bmp.is_invalid() {
            let _ = DeleteObject(self.bmp);
            self.bmp = HBITMAP::default();
        }
        self.bits = std::ptr::null_mut();
        self.w = 0;
        self.h = 0;
        self.backdrop.clear();
        self.backdrop_blur.clear();
    }

    unsafe fn ensure_size(&mut self, w: i32, h: i32) {
        let w = w.max(1);
        let h = h.max(1);
        if self.w == w && self.h == h && !self.bmp.is_invalid() && !self.bits.is_null() {
            return;
        }
        self.destroy();
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        if let Ok(hbmp) = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            self.bmp = hbmp;
            self.bits = bits as *mut u32;
            self.w = w;
            self.h = h;
            self.build_backdrops(w as usize, h as usize);
        }
    }

    /// Build a refined, organic cool pearl-silver & mist-slate liquid glass backdrop
    /// plus a heavily blurred copy sampled through every frosted glass surface.
    fn build_backdrops(&mut self, w: usize, h: usize) {
        let n = w * h;
        let mut buf = vec![0u32; n];
        let wf = w.max(1) as f32;
        let hf = h.max(1) as f32;

        // Soft organic ambient light pools (cool neutral pearl / glacial slate / soft silver)
        let orbs: [(f32, f32, f32, f32, f32, f32); 6] = [
            // (cx, cy, radius_frac, dr, dg, db)
            (0.14, 0.16, 0.56, 255.0, 255.0, 255.0),
            (0.78, 0.18, 0.62, 186.0, 206.0, 228.0),
            (0.28, 0.86, 0.58, 198.0, 209.0, 224.0),
            (0.84, 0.82, 0.54, 210.0, 208.0, 224.0),
            (0.50, 0.48, 0.48, 246.0, 248.0, 251.0),
            (0.56, 0.72, 0.42, 190.0, 214.0, 208.0),
        ];

        // Deterministic ultra-subtle frosted glass grain hash
        let hash = |x: usize, y: usize| -> f32 {
            let mut v = (x as u32).wrapping_mul(374761393).wrapping_add((y as u32).wrapping_mul(668265263));
            v = (v ^ (v >> 13)).wrapping_mul(1274126177);
            v ^= v >> 16;
            ((v & 0xFF) as f32 / 255.0 - 0.5) * 3.4
        };

        for y in 0..h {
            let ny = y as f32 / hf;
            // Base vertical silk gradient (#E7ECF2 -> #DAE1EB)
            let br_base = 231.0 * (1.0 - ny) + 216.0 * ny;
            let bg_base = 236.0 * (1.0 - ny) + 223.0 * ny;
            let bb_base = 242.0 * (1.0 - ny) + 233.0 * ny;
            let row = y * w;
            for x in 0..w {
                let nx = x as f32 / wf;
                let mut r = br_base;
                let mut g = bg_base;
                let mut b = bb_base;
                for &(cx, cy, rad, or, og, ob) in &orbs {
                    let dx = (nx - cx) * 1.15;
                    let dy = ny - cy;
                    let d2 = dx * dx + dy * dy;
                    let r2 = rad * rad;
                    if d2 < r2 {
                        let fall = 1.0 - d2 / r2;
                        let wt = fall * fall * 0.44;
                        r = r * (1.0 - wt) + or * wt;
                        g = g * (1.0 - wt) + og * wt;
                        b = b * (1.0 - wt) + ob * wt;
                    }
                }
                // Delicate liquid ribbon curve across the stage so glass refraction is visible
                let wave = (nx * 4.2 + ny * 1.8).sin() * 0.14 + 0.50;
                let dist_w = (ny - wave).abs();
                if dist_w < 0.24 {
                    let wt = 1.0 - dist_w / 0.24;
                    let wt = wt * wt * 0.16;
                    r = r * (1.0 - wt) + 255.0 * wt;
                    g = g * (1.0 - wt) + 255.0 * wt;
                    b = b * (1.0 - wt) + 255.0 * wt;
                }
                let n_v = hash(x, y);
                let ru = (r + n_v).clamp(0.0, 255.0) as u32;
                let gu = (g + n_v).clamp(0.0, 255.0) as u32;
                let bu = (b + n_v).clamp(0.0, 255.0) as u32;
                buf[row + x] = 0xFF00_0000 | (ru << 16) | (gu << 8) | bu;
            }
        }

        // Build frosted blurred copy via separable fast box blur (2 passes, radius 9)
        let mut blurred = buf.clone();
        let mut tmp = vec![0u32; n];
        let rad = 9usize;
        for _ in 0..2 {
            // Horizontal pass
            for y in 0..h {
                let row = y * w;
                let mut sr = 0u32;
                let mut sg = 0u32;
                let mut sb = 0u32;
                let mut cnt = 0u32;
                let init_end = rad.min(w - 1);
                for x in 0..=init_end {
                    let p = blurred[row + x];
                    sr += (p >> 16) & 0xFF;
                    sg += (p >> 8) & 0xFF;
                    sb += p & 0xFF;
                    cnt += 1;
                }
                for x in 0..w {
                    tmp[row + x] = 0xFF00_0000 | ((sr / cnt) << 16) | ((sg / cnt) << 8) | (sb / cnt);
                    if x >= rad {
                        let p = blurred[row + x - rad];
                        sr -= (p >> 16) & 0xFF;
                        sg -= (p >> 8) & 0xFF;
                        sb -= p & 0xFF;
                        cnt -= 1;
                    }
                    if x + rad + 1 < w {
                        let p = blurred[row + x + rad + 1];
                        sr += (p >> 16) & 0xFF;
                        sg += (p >> 8) & 0xFF;
                        sb += p & 0xFF;
                        cnt += 1;
                    }
                }
            }
            // Vertical pass
            for x in 0..w {
                let mut sr = 0u32;
                let mut sg = 0u32;
                let mut sb = 0u32;
                let mut cnt = 0u32;
                let init_end = rad.min(h - 1);
                for y in 0..=init_end {
                    let p = tmp[y * w + x];
                    sr += (p >> 16) & 0xFF;
                    sg += (p >> 8) & 0xFF;
                    sb += p & 0xFF;
                    cnt += 1;
                }
                for y in 0..h {
                    blurred[y * w + x] = 0xFF00_0000 | ((sr / cnt) << 16) | ((sg / cnt) << 8) | (sb / cnt);
                    if y >= rad {
                        let p = tmp[(y - rad) * w + x];
                        sr -= (p >> 16) & 0xFF;
                        sg -= (p >> 8) & 0xFF;
                        sb -= p & 0xFF;
                        cnt -= 1;
                    }
                    if y + rad + 1 < h {
                        let p = tmp[(y + rad + 1) * w + x];
                        sr += (p >> 16) & 0xFF;
                        sg += (p >> 8) & 0xFF;
                        sb += p & 0xFF;
                        cnt += 1;
                    }
                }
            }
        }

        // Subtle grain restored on frosted blur so glass panels feel tactile
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let p = blurred[row + x];
                let nv = hash(x.wrapping_add(17), y.wrapping_add(31)) * 0.65;
                let r = (((p >> 16) & 0xFF) as f32 + nv).clamp(0.0, 255.0) as u32;
                let g = (((p >> 8) & 0xFF) as f32 + nv).clamp(0.0, 255.0) as u32;
                let b = ((p & 0xFF) as f32 + nv).clamp(0.0, 255.0) as u32;
                blurred[row + x] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
            }
        }

        self.backdrop = buf;
        self.backdrop_blur = blurred;
    }

    #[inline]
    fn pixels_mut(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }

    fn copy_backdrop(&mut self) {
        if self.bits.is_null() || self.backdrop.is_empty() {
            return;
        }
        let n = (self.w * self.h) as usize;
        if self.backdrop.len() == n {
            unsafe {
                std::ptr::copy_nonoverlapping(self.backdrop.as_ptr(), self.bits, n);
            }
        }
    }

    #[inline]
    fn blend_px(dst: u32, r: f32, g: f32, b: f32, a: f32) -> u32 {
        let a = a.clamp(0.0, 1.0);
        let inv = 1.0 - a;
        let dr = ((dst >> 16) & 0xFF) as f32;
        let dg = ((dst >> 8) & 0xFF) as f32;
        let db = (dst & 0xFF) as f32;
        let rr = (dr * inv + r * a).clamp(0.0, 255.0) as u32;
        let gg = (dg * inv + g * a).clamp(0.0, 255.0) as u32;
        let bb = (db * inv + b * a).clamp(0.0, 255.0) as u32;
        0xFF00_0000 | (rr << 16) | (gg << 8) | bb
    }

    #[inline]
    fn sdf_round_rect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
        let qx = (px - cx).abs() - (hw - r);
        let qy = (py - cy).abs() - (hh - r);
        let ox = qx.max(0.0);
        let oy = qy.max(0.0);
        (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
    }

    #[inline]
    fn clip_y_bounds(&self, y0: i32, y1: i32) -> (i32, i32) {
        let (cy0, cy1) = self.clip_y.unwrap_or((0, self.h));
        (y0.max(0).max(cy0), y1.min(self.h).min(cy1))
    }

    fn fill_rect_alpha(&mut self, rc: RECT, color: Rgb, alpha: f32) {
        if alpha <= 0.001 || self.bits.is_null() {
            return;
        }
        let w = self.w;
        let x0 = rc.left.max(0);
        let x1 = rc.right.min(w);
        let (y0, y1) = self.clip_y_bounds(rc.top, rc.bottom);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let dst = self.pixels_mut();
        for y in y0..y1 {
            let row = (y * w) as usize;
            for x in x0..x1 {
                let idx = row + x as usize;
                dst[idx] = Self::blend_px(dst[idx], color.0 as f32, color.1 as f32, color.2 as f32, alpha);
            }
        }
    }

    fn draw_round_rect(&mut self, rc: RECT, radius: f32, color: Rgb, alpha: f32) {
        if alpha <= 0.001 || self.bits.is_null() {
            return;
        }
        let w = self.w;
        let x0 = (rc.left - 1).max(0);
        let x1 = (rc.right + 1).min(w);
        let (y0, y1) = self.clip_y_bounds(rc.top - 1, rc.bottom + 1);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let cx = (rc.left + rc.right) as f32 * 0.5;
        let cy = (rc.top + rc.bottom) as f32 * 0.5;
        let hw = (rc.right - rc.left) as f32 * 0.5;
        let hh = (rc.bottom - rc.top) as f32 * 0.5;
        let r = radius.min(hw).min(hh).max(0.0);
        let dst = self.pixels_mut();
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            let row = (y * w) as usize;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let d = Self::sdf_round_rect(px, py, cx, cy, hw, hh, r);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let idx = row + x as usize;
                    dst[idx] = Self::blend_px(dst[idx], color.0 as f32, color.1 as f32, color.2 as f32, alpha * cov);
                }
            }
        }
    }

    fn draw_round_shadow(&mut self, rc: RECT, radius: f32, spread: f32, dy: f32, max_alpha: f32) {
        if max_alpha <= 0.001 || spread <= 0.5 || self.bits.is_null() {
            return;
        }
        let w = self.w;
        let pad = spread.ceil() as i32 + 2;
        let x0 = (rc.left - pad).max(0);
        let x1 = (rc.right + pad).min(w);
        let (y0, y1) = self.clip_y_bounds(rc.top - pad + dy as i32, rc.bottom + pad + dy as i32);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let cx = (rc.left + rc.right) as f32 * 0.5;
        let cy = (rc.top + rc.bottom) as f32 * 0.5 + dy;
        let hw = (rc.right - rc.left) as f32 * 0.5;
        let hh = (rc.bottom - rc.top) as f32 * 0.5;
        let r = radius.min(hw).min(hh).max(0.0);
        let dst = self.pixels_mut();
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            let row = (y * w) as usize;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let d = Self::sdf_round_rect(px, py, cx, cy, hw, hh, r);
                if d > -1.0 && d < spread {
                    let t = 1.0 - (d / spread).clamp(0.0, 1.0);
                    let a = t * t * max_alpha;
                    let idx = row + x as usize;
                    dst[idx] = Self::blend_px(dst[idx], RGB_SHADOW.0 as f32, RGB_SHADOW.1 as f32, RGB_SHADOW.2 as f32, a);
                }
            }
        }
    }

    /// Composite a real frosted liquid-glass panel:
    /// blurred backdrop refraction + translucent tint + top glossy inner gradient
    /// + optional diagonal liquid sheen sweep + crisp specular rim highlight.
    #[allow(clippy::too_many_arguments)]
    fn draw_glass_panel(
        &mut self,
        rc: RECT,
        radius: f32,
        tint: Rgb,
        fill_alpha: f32,
        rim_bright: f32,
        sheen: Option<f32>,
        opacity: f32,
        shadow_alpha: f32,
    ) {
        if opacity <= 0.005 || self.bits.is_null() {
            return;
        }
        if shadow_alpha > 0.002 {
            self.draw_round_shadow(rc, radius, 16.0, 6.0, shadow_alpha * opacity);
        }
        let w = self.w;
        let x0 = (rc.left - 1).max(0);
        let x1 = (rc.right + 1).min(w);
        let (y0, y1) = self.clip_y_bounds(rc.top - 1, rc.bottom + 1);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let cw = (rc.right - rc.left).max(1) as f32;
        let ch = (rc.bottom - rc.top).max(1) as f32;
        let cx = (rc.left + rc.right) as f32 * 0.5;
        let cy = (rc.top + rc.bottom) as f32 * 0.5;
        let hw = cw * 0.5;
        let hh = ch * 0.5;
        let r = radius.min(hw).min(hh).max(0.0);

        let dst_ptr = self.bits;
        let blur = &self.backdrop_blur;

        for y in y0..y1 {
            let py = y as f32 + 0.5;
            let v = ((py - rc.top as f32) / ch).clamp(0.0, 1.0);
            let row = (y * w) as usize;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let d = Self::sdf_round_rect(px, py, cx, cy, hw, hh, r);
                let cov = (0.5 - d).clamp(0.0, 1.0) * opacity;
                if cov <= 0.001 {
                    continue;
                }
                let idx = row + x as usize;
                let bpx = blur[idx];
                let mut fr = ((bpx >> 16) & 0xFF) as f32;
                let mut fg = ((bpx >> 8) & 0xFF) as f32;
                let mut fb = (bpx & 0xFF) as f32;

                // Subtle frosted milk tint over the blurred ambient backdrop
                let fa = fill_alpha.clamp(0.0, 1.0);
                fr = fr * (1.0 - fa) + tint.0 as f32 * fa;
                fg = fg * (1.0 - fa) + tint.1 as f32 * fa;
                fb = fb * (1.0 - fa) + tint.2 as f32 * fa;

                // Top specular glass highlight band (soft liquid curvature)
                if v < 0.36 {
                    let g_t = 1.0 - v / 0.36;
                    let gloss = g_t * g_t * 0.14;
                    fr = fr * (1.0 - gloss) + 255.0 * gloss;
                    fg = fg * (1.0 - gloss) + 255.0 * gloss;
                    fb = fb * (1.0 - gloss) + 255.0 * gloss;
                }

                // Animated diagonal liquid sheen sweep (used on hovered buttons)
                if let Some(sp) = sheen {
                    let u = ((px - rc.left as f32) / cw).clamp(0.0, 1.0);
                    let diag = u * 0.8 + v * 0.2;
                    let dist = (diag - sp).abs();
                    if dist < 0.22 {
                        let s_t = 1.0 - dist / 0.22;
                        let sa = s_t * s_t * 0.34;
                        fr = fr * (1.0 - sa) + 255.0 * sa;
                        fg = fg * (1.0 - sa) + 255.0 * sa;
                        fb = fb * (1.0 - sa) + 255.0 * sa;
                    }
                }

                // Crisp 1.3px directional specular rim (bright white top-left, cool subtle shadow bottom-right)
                if d > -1.35 && d < 0.55 {
                    let u = ((px - rc.left as f32) / cw).clamp(0.0, 1.0);
                    let diag_l = (1.0 - (u * 0.55 + v * 0.45)).clamp(0.0, 1.0);
                    let edge_w = (1.0 - ((d + 0.35).abs() / 0.95)).clamp(0.0, 1.0);
                    if diag_l > 0.35 {
                        let ra = edge_w * (diag_l - 0.15) * rim_bright;
                        let ra = ra.clamp(0.0, 0.95);
                        fr = fr * (1.0 - ra) + 255.0 * ra;
                        fg = fg * (1.0 - ra) + 255.0 * ra;
                        fb = fb * (1.0 - ra) + 255.0 * ra;
                    } else {
                        let ra = edge_w * 0.22;
                        fr = fr * (1.0 - ra) + 128.0 * ra;
                        fg = fg * (1.0 - ra) + 142.0 * ra;
                        fb = fb * (1.0 - ra) + 162.0 * ra;
                    }
                }

                unsafe {
                    let cur = *dst_ptr.add(idx);
                    *dst_ptr.add(idx) = Self::blend_px(cur, fr, fg, fb, cov);
                }
            }
        }
    }

    fn draw_circle_ring(&mut self, cx: f32, cy: f32, radius: f32, thickness: f32, color: Rgb, alpha: f32) {
        if alpha <= 0.001 || self.bits.is_null() {
            return;
        }
        let w = self.w;
        let h = self.h;
        let pad = (radius + thickness + 2.0).ceil() as i32;
        let x0 = (cx as i32 - pad).max(0);
        let y0 = (cy as i32 - pad).max(0);
        let x1 = (cx as i32 + pad).min(w);
        let y1 = (cy as i32 + pad).min(h);
        let half_t = thickness * 0.5;
        let dst = self.pixels_mut();
        for y in y0..y1 {
            let dy = (y as f32 + 0.5) - cy;
            let row = (y * w) as usize;
            for x in x0..x1 {
                let dx = (x as f32 + 0.5) - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                let d_ring = (dist - radius).abs() - half_t;
                let cov = (0.5 - d_ring).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let idx = row + x as usize;
                    dst[idx] = Self::blend_px(dst[idx], color.0 as f32, color.1 as f32, color.2 as f32, alpha * cov);
                }
            }
        }
    }

    fn draw_round_rect_border(&mut self, rc: RECT, radius: f32, thickness: f32, color: Rgb, alpha: f32) {
        if alpha <= 0.001 || self.bits.is_null() {
            return;
        }
        let w = self.w;
        let pad = thickness.ceil() as i32 + 2;
        let x0 = (rc.left - pad).max(0);
        let x1 = (rc.right + pad).min(w);
        let (y0, y1) = self.clip_y_bounds(rc.top - pad, rc.bottom + pad);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let cx = (rc.left + rc.right) as f32 * 0.5;
        let cy = (rc.top + rc.bottom) as f32 * 0.5;
        let hw = (rc.right - rc.left) as f32 * 0.5;
        let hh = (rc.bottom - rc.top) as f32 * 0.5;
        let r = radius.min(hw).min(hh).max(0.0);
        let half_t = thickness * 0.5;
        let dst = self.pixels_mut();
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            let row = (y * w) as usize;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let d = Self::sdf_round_rect(px, py, cx, cy, hw, hh, r);
                let bd = d.abs() - half_t;
                let cov = (0.5 - bd).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let idx = row + x as usize;
                    dst[idx] = Self::blend_px(dst[idx], color.0 as f32, color.1 as f32, color.2 as f32, alpha * cov);
                }
            }
        }
    }

    fn draw_window_outer_rim(&mut self, radius: f32) {
        let rc = RECT { left: 0, top: 0, right: self.w, bottom: self.h };
        self.draw_round_rect_border(rc, radius, 1.5, RGB_WHITE, 0.72);
    }
}

// ---------------------------------------------------------------- GDI helpers

unsafe fn draw_icon(hdc: HDC, hbmp: HBITMAP, x: i32, y: i32, size: i32) {
    if hbmp.is_invalid() {
        return;
    }
    let mem = CreateCompatibleDC(hdc);
    if mem.is_invalid() {
        return;
    }
    let old = SelectObject(mem, hbmp);
    let bf = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let _ = AlphaBlend(hdc, x, y, size, size, mem, 0, 0, ICON_SIZE, ICON_SIZE, bf);
    SelectObject(mem, old);
    let _ = DeleteDC(mem);
}

unsafe fn draw_rect_text(
    hdc: HDC,
    text: &str,
    r: RECT,
    font: HFONT,
    color: COLORREF,
    flags: u32,
) {
    let old_font = SelectObject(hdc, font);
    let old_mode = SetBkMode(hdc, BACKGROUND_MODE(TRANSPARENT.0 as u32));
    let old_color = SetTextColor(hdc, color);
    let mut w = wide(text);
    let n = w.len() - 1;
    let slice = &mut w[..n];
    let mut rc = r;
    DrawTextW(hdc, slice, &mut rc, DRAW_TEXT_FORMAT(flags));
    SetTextColor(hdc, old_color);
    SetBkMode(hdc, BACKGROUND_MODE(old_mode as u32));
    SelectObject(hdc, old_font);
}

unsafe fn draw_nav_icon(hdc: HDC, id: i32, cx: i32, cy: i32, d: u32, color: COLORREF) {
    let s = |v: i32| sc(v, d);
    let pw = s(2).clamp(1, 2);
    match id {
        ID_NAV_OPT => {
            let pts = [
                POINT { x: cx + s(1), y: cy - s(7) },
                POINT { x: cx - s(5), y: cy + s(1) },
                POINT { x: cx, y: cy + s(1) },
                POINT { x: cx - s(1), y: cy + s(7) },
                POINT { x: cx + s(5), y: cy - s(1) },
                POINT { x: cx, y: cy - s(1) },
            ];
            let br = CreateSolidBrush(color);
            let pn = CreatePen(PS_SOLID, 1, color);
            let ob = SelectObject(hdc, br);
            let op = SelectObject(hdc, pn);
            let _ = Polygon(hdc, &pts);
            SelectObject(hdc, op);
            SelectObject(hdc, ob);
            let _ = DeleteObject(pn);
            let _ = DeleteObject(br);
        }
        ID_NAV_APPS => {
            let pn = CreatePen(PS_SOLID, pw, color);
            let op = SelectObject(hdc, pn);
            let _ = MoveToEx(hdc, cx, cy - s(6), None);
            let _ = LineTo(hdc, cx, cy + s(2));
            let chev = [
                POINT { x: cx - s(4), y: cy - s(1) },
                POINT { x: cx, y: cy + s(3) },
                POINT { x: cx + s(4), y: cy - s(1) },
            ];
            let _ = Polyline(hdc, &chev);
            let tray = [
                POINT { x: cx - s(6), y: cy + s(3) },
                POINT { x: cx - s(6), y: cy + s(6) },
                POINT { x: cx + s(6), y: cy + s(6) },
                POINT { x: cx + s(6), y: cy + s(3) },
            ];
            let _ = Polyline(hdc, &tray);
            SelectObject(hdc, op);
            let _ = DeleteObject(pn);
        }
        ID_NAV_TOOLS => {
            let pn = CreatePen(PS_SOLID, pw, color);
            let op = SelectObject(hdc, pn);
            let _ = MoveToEx(hdc, cx - s(6), cy - s(4), None);
            let _ = LineTo(hdc, cx + s(6), cy - s(4));
            let _ = MoveToEx(hdc, cx - s(6), cy, None);
            let _ = LineTo(hdc, cx + s(6), cy);
            let _ = MoveToEx(hdc, cx - s(6), cy + s(4), None);
            let _ = LineTo(hdc, cx + s(6), cy + s(4));
            SelectObject(hdc, op);
            let _ = DeleteObject(pn);
        }
        _ => {
            let pn = CreatePen(PS_SOLID, pw, color);
            let op = SelectObject(hdc, pn);
            let chev = [
                POINT { x: cx - s(5), y: cy - s(4) },
                POINT { x: cx - s(1), y: cy },
                POINT { x: cx - s(5), y: cy + s(4) },
            ];
            let _ = Polyline(hdc, &chev);
            let _ = MoveToEx(hdc, cx + s(1), cy + s(4), None);
            let _ = LineTo(hdc, cx + s(6), cy + s(4));
            SelectObject(hdc, op);
            let _ = DeleteObject(pn);
        }
    }
}

/// Crisp rotating vector gear icon (8 rounded teeth + center ring).
unsafe fn draw_gear_icon(hdc: HDC, cx: f32, cy: f32, r_out: f32, angle: f32, color: COLORREF, pw: i32) {
    let pn = CreatePen(PS_SOLID, pw.max(1), color);
    let op = SelectObject(hdc, pn);
    let teeth = 8;
    let r_in = r_out * 0.72;
    let mut pts = Vec::with_capacity(teeth * 4 + 1);
    for i in 0..teeth {
        let base = angle + (i as f32) * std::f32::consts::TAU / teeth as f32;
        let a0 = base - 0.14;
        let a1 = base - 0.08;
        let a2 = base + 0.08;
        let a3 = base + 0.14;
        pts.push(POINT { x: (cx + r_in * a0.cos()).round() as i32, y: (cy + r_in * a0.sin()).round() as i32 });
        pts.push(POINT { x: (cx + r_out * a1.cos()).round() as i32, y: (cy + r_out * a1.sin()).round() as i32 });
        pts.push(POINT { x: (cx + r_out * a2.cos()).round() as i32, y: (cy + r_out * a2.sin()).round() as i32 });
        pts.push(POINT { x: (cx + r_in * a3.cos()).round() as i32, y: (cy + r_in * a3.sin()).round() as i32 });
    }
    if let Some(&first) = pts.first() {
        pts.push(first);
    }
    let _ = Polyline(hdc, &pts);
    // Center ring
    let r_c = r_out * 0.34;
    let mut cpts = Vec::with_capacity(17);
    for i in 0..=16 {
        let a = (i as f32) * std::f32::consts::TAU / 16.0;
        cpts.push(POINT { x: (cx + r_c * a.cos()).round() as i32, y: (cy + r_c * a.sin()).round() as i32 });
    }
    let _ = Polyline(hdc, &cpts);
    SelectObject(hdc, op);
    let _ = DeleteObject(pn);
}

unsafe fn draw_win_icon(hdc: HDC, id: i32, cx: i32, cy: i32, d: u32, color: COLORREF) {
    let s = |v: i32| sc(v, d);
    let pn = CreatePen(PS_SOLID, s(1).max(1), color);
    let op = SelectObject(hdc, pn);
    match id {
        VID_WIN_MIN => {
            let _ = MoveToEx(hdc, cx - s(5), cy, None);
            let _ = LineTo(hdc, cx + s(5), cy);
        }
        _ => {
            let _ = MoveToEx(hdc, cx - s(4), cy - s(4), None);
            let _ = LineTo(hdc, cx + s(5), cy + s(5));
            let _ = MoveToEx(hdc, cx + s(4), cy - s(4), None);
            let _ = LineTo(hdc, cx - s(5), cy + s(5));
        }
    }
    SelectObject(hdc, op);
    let _ = DeleteObject(pn);
}

// ---------------------------------------------------------------- icons & fonts

unsafe fn create_app_window_icon() -> HICON {
    let sz = 32i32;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: sz,
            biHeight: -sz,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    let Ok(color_bmp) = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
        return HICON::default();
    };
    if bits.is_null() {
        let _ = DeleteObject(color_bmp);
        return HICON::default();
    }
    let px = std::slice::from_raw_parts_mut(bits as *mut u32, (sz * sz) as usize);
    let radius = 8.0f32;
    let half = sz as f32 * 0.5;
    let bolt: [(f32, f32); 6] = [
        (19.0, 5.0),
        (9.5, 17.5),
        (15.5, 17.5),
        (13.0, 27.0),
        (22.5, 14.5),
        (16.5, 14.5),
    ];
    let in_bolt = |x: f32, y: f32| -> bool {
        let mut inside = false;
        let mut j = bolt.len() - 1;
        for i in 0..bolt.len() {
            let (xi, yi) = bolt[i];
            let (xj, yj) = bolt[j];
            if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / ((yj - yi) + 1e-6) + xi) {
                inside = !inside;
            }
            j = i;
        }
        inside
    };
    for y in 0..sz {
        for x in 0..sz {
            let mut r_a = 0.0f32;
            let mut g_a = 0.0f32;
            let mut b_a = 0.0f32;
            let mut a_a = 0.0f32;
            for sy in 0..2 {
                for sx in 0..2 {
                    let fx = x as f32 + (sx as f32 + 0.5) * 0.5;
                    let fy = y as f32 + (sy as f32 + 0.5) * 0.5;
                    let d = GlassSurface::sdf_round_rect(fx, fy, half, half, half - 1.0, half - 1.0, radius);
                    if d <= 0.0 {
                        a_a += 1.0;
                        if in_bolt(fx, fy) {
                            r_a += 255.0;
                            g_a += 255.0;
                            b_a += 255.0;
                        } else {
                            let t = (fy / sz as f32).clamp(0.0, 1.0);
                            r_a += 72.0 * (1.0 - t) + 40.0 * t;
                            g_a += 84.0 * (1.0 - t) + 49.0 * t;
                            b_a += 102.0 * (1.0 - t) + 63.0 * t;
                        }
                    }
                }
            }
            let a = (a_a * 0.25 * 255.0).round() as u32;
            let (r, g, b) = if a_a > 0.0 {
                ((r_a / a_a).round() as u32, (g_a / a_a).round() as u32, (b_a / a_a).round() as u32)
            } else {
                (0, 0, 0)
            };
            px[(y * sz + x) as usize] = (a << 24) | (r << 16) | (g << 8) | b;
        }
    }
    let mask_bytes = vec![0u8; ((sz * sz) / 8) as usize];
    let mask_bmp = CreateBitmap(sz, sz, 1, 1, Some(mask_bytes.as_ptr() as *const _));
    let ii = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask_bmp,
        hbmColor: color_bmp,
    };
    let hicon = CreateIconIndirect(&ii).unwrap_or_default();
    let _ = DeleteObject(mask_bmp);
    let _ = DeleteObject(color_bmp);
    hicon
}

unsafe fn create_app_icon_bitmaps() -> [HBITMAP; APP_COUNT] {
    let mut out = [HBITMAP::default(); APP_COUNT];
    let raw = match zstd::bulk::decompress(tasks::payload::APP_ICONS, 200_000) {
        Ok(b) => b,
        Err(_) => return out,
    };
    let bytes_per_icon = (ICON_SIZE * ICON_SIZE * 4) as usize;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: ICON_SIZE,
            biHeight: -ICON_SIZE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    for i in 0..APP_COUNT {
        let start = i * bytes_per_icon;
        let end = start + bytes_per_icon;
        if end > raw.len() {
            break;
        }
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        if let Ok(hbmp) = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            if !bits.is_null() {
                std::ptr::copy_nonoverlapping(raw[start..end].as_ptr(), bits as *mut u8, bytes_per_icon);
            }
            out[i] = hbmp;
        }
    }
    out
}

#[derive(Clone, Copy)]
struct Fonts {
    hero: HFONT,
    title: HFONT,
    section: HFONT,
    body: HFONT,
    body_bold: HFONT,
    small: HFONT,
    small_bold: HFONT,
    log: HFONT,
}

impl Fonts {
    unsafe fn create(dpi: u32) -> Self {
        let mk = |pt: f32, weight: i32, face: PCWSTR| -> HFONT {
            let h = -((pt * dpi as f32 / 72.0).round() as i32);
            CreateFontW(
                h,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32,
                CLEARTYPE_QUALITY.0 as u32,
                (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
                face,
            )
        };
        let ui = w!("Microsoft YaHei UI");
        let en = w!("Segoe UI");
        let mono = w!("Consolas");
        Self {
            hero: mk(16.0, FW_SEMIBOLD.0 as i32, en),
            title: mk(14.5, FW_SEMIBOLD.0 as i32, ui),
            section: mk(9.5, FW_SEMIBOLD.0 as i32, ui),
            body: mk(9.0, FW_NORMAL.0 as i32, ui),
            body_bold: mk(9.0, FW_SEMIBOLD.0 as i32, ui),
            small: mk(8.0, FW_NORMAL.0 as i32, ui),
            small_bold: mk(8.0, FW_SEMIBOLD.0 as i32, ui),
            log: mk(9.0, FW_NORMAL.0 as i32, mono),
        }
    }

    unsafe fn destroy(&mut self) {
        for h in [
            &mut self.hero,
            &mut self.title,
            &mut self.section,
            &mut self.body,
            &mut self.body_bold,
            &mut self.small,
            &mut self.small_bold,
            &mut self.log,
        ] {
            if !h.is_invalid() {
                let _ = DeleteObject(*h);
                *h = HFONT::default();
            }
        }
    }
}

struct Brushes {
    input_bg: HBRUSH,
    log_bg: HBRUSH,
}

impl Brushes {
    unsafe fn create() -> Self {
        Self {
            input_bg: CreateSolidBrush(COL_INPUT_BG),
            log_bg: CreateSolidBrush(COL_LOG_BG),
        }
    }
    unsafe fn destroy(&mut self) {
        for b in [&mut self.input_bg, &mut self.log_bg] {
            if !b.is_invalid() {
                let _ = DeleteObject(*b);
                *b = HBRUSH::default();
            }
        }
    }
}

// ---------------------------------------------------------------- shell dialogs & clipboard

unsafe fn pick_folder(hwnd: HWND, title: &str) -> Option<String> {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let result = (|| -> Option<String> {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = dialog.GetOptions().ok()?;
        dialog
            .SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
            .ok()?;
        let tw = wide(title);
        let _ = dialog.SetTitle(PCWSTR(tw.as_ptr()));
        dialog.Show(hwnd).ok()?;
        let item = dialog.GetResult().ok()?;
        let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = pwstr.to_string().ok()?;
        CoTaskMemFree(Some(pwstr.0 as *const _));
        Some(s)
    })();
    CoUninitialize();
    result
}

unsafe fn pick_exe_file(hwnd: HWND, title: &str) -> Option<String> {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let result = (|| -> Option<String> {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = dialog.GetOptions().ok()?;
        dialog.SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST).ok()?;
        let tw = wide(title);
        let _ = dialog.SetTitle(PCWSTR(tw.as_ptr()));
        let spec_name = wide("可执行程序 (*.exe)");
        let spec_pat = wide("*.exe");
        let spec_all = wide("所有文件 (*.*)");
        let spec_all_pat = wide("*.*");
        let filters = [
            COMDLG_FILTERSPEC { pszName: PCWSTR(spec_name.as_ptr()), pszSpec: PCWSTR(spec_pat.as_ptr()) },
            COMDLG_FILTERSPEC { pszName: PCWSTR(spec_all.as_ptr()), pszSpec: PCWSTR(spec_all_pat.as_ptr()) },
        ];
        let _ = dialog.SetFileTypes(&filters);
        dialog.Show(hwnd).ok()?;
        let item = dialog.GetResult().ok()?;
        let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = pwstr.to_string().ok()?;
        CoTaskMemFree(Some(pwstr.0 as *const _));
        Some(s)
    })();
    CoUninitialize();
    result
}

unsafe fn pick_save_log_file(hwnd: HWND, default_name: &str) -> Option<String> {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let result = (|| -> Option<String> {
        let dialog: IFileSaveDialog =
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = dialog.GetOptions().ok()?;
        dialog.SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT).ok()?;
        let tw = wide("导出诊断日志");
        let _ = dialog.SetTitle(PCWSTR(tw.as_ptr()));
        let dn = wide(default_name);
        let _ = dialog.SetFileName(PCWSTR(dn.as_ptr()));
        let ext = wide("log");
        let _ = dialog.SetDefaultExtension(PCWSTR(ext.as_ptr()));
        let n1 = wide("日志文件 (*.log)");
        let p1 = wide("*.log");
        let n2 = wide("文本文件 (*.txt)");
        let p2 = wide("*.txt");
        let filters = [
            COMDLG_FILTERSPEC { pszName: PCWSTR(n1.as_ptr()), pszSpec: PCWSTR(p1.as_ptr()) },
            COMDLG_FILTERSPEC { pszName: PCWSTR(n2.as_ptr()), pszSpec: PCWSTR(p2.as_ptr()) },
        ];
        let _ = dialog.SetFileTypes(&filters);
        dialog.Show(hwnd).ok()?;
        let item = dialog.GetResult().ok()?;
        let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = pwstr.to_string().ok()?;
        CoTaskMemFree(Some(pwstr.0 as *const _));
        Some(s)
    })();
    CoUninitialize();
    result
}

unsafe fn copy_to_clipboard(hwnd: HWND, text: &str) -> bool {
    if OpenClipboard(hwnd).is_err() {
        return false;
    }
    let _ = EmptyClipboard();
    let normalized = text.replace("\r\n", "\n").replace('\n', "\r\n");
    let w = wide(&normalized);
    let bytes = w.len() * std::mem::size_of::<u16>();
    let ok = match GlobalAlloc(GMEM_MOVEABLE, bytes) {
        Ok(hmem) => {
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(w.as_ptr(), ptr, w.len());
                let _ = GlobalUnlock(hmem);
                SetClipboardData(CF_UNICODETEXT_FMT, windows::Win32::Foundation::HANDLE(hmem.0))
                    .is_ok()
            } else {
                false
            }
        }
        Err(_) => false,
    };
    let _ = CloseClipboard();
    ok
}

unsafe fn set_font(hwnd: HWND, font: HFONT) {
    SendMessageW(hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
}

unsafe fn set_text(hwnd: HWND, text: &str) {
    let w = wide(text);
    let _ = SetWindowTextW(hwnd, PCWSTR(w.as_ptr()));
}

unsafe fn get_text(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let got = GetWindowTextW(hwnd, &mut buf);
    String::from_utf16_lossy(&buf[..got as usize])
}

unsafe fn show_hwnd(hwnd: HWND, visible: bool) {
    let _ = ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
}

unsafe fn create_control(
    class: PCWSTR,
    text: &str,
    style: WINDOW_STYLE,
    parent: HWND,
    id: i32,
    instance: HINSTANCE,
    font: HFONT,
) -> HWND {
    let text_w = wide(text);
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        class,
        PCWSTR(text_w.as_ptr()),
        style | WS_CHILD,
        0,
        0,
        10,
        10,
        parent,
        HMENU(id as isize as *mut _),
        instance,
        None,
    )
    .unwrap_or_default();
    set_font(hwnd, font);
    hwnd
}

unsafe fn rich_append(hwnd: HWND, text: &str, color: COLORREF, bold: bool) {
    SendMessageW(hwnd, EM_SETSEL, WPARAM(i32::MAX as usize), LPARAM(i32::MAX as isize));
    let mut cf = CHARFORMAT2W::default();
    cf.Base.cbSize = std::mem::size_of::<CHARFORMAT2W>() as u32;
    cf.Base.dwMask = CFM_COLOR | CFM_BOLD;
    cf.Base.dwEffects = if bold { CFE_BOLD } else { Default::default() };
    cf.Base.crTextColor = color;
    SendMessageW(hwnd, EM_SETCHARFORMAT, WPARAM(SCF_SELECTION as usize), LPARAM(&cf as *const _ as isize));
    let w = wide(text);
    SendMessageW(hwnd, EM_REPLACESEL, WPARAM(0), LPARAM(w.as_ptr() as isize));
}

// ---------------------------------------------------------------- events & state

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Optimize,
    Apps,
    Tools,
    Logs,
}

impl Page {
    fn index(self) -> usize {
        match self {
            Page::Optimize => 0,
            Page::Apps => 1,
            Page::Tools => 2,
            Page::Logs => 3,
        }
    }
    fn nav_id(self) -> i32 {
        match self {
            Page::Optimize => ID_NAV_OPT,
            Page::Apps => ID_NAV_APPS,
            Page::Tools => ID_NAV_TOOLS,
            Page::Logs => ID_NAV_LOGS,
        }
    }
    fn title(self) -> (&'static str, &'static str) {
        match self {
            Page::Optimize => ("优化", "Optimize"),
            Page::Apps => ("安装", "Install"),
            Page::Tools => ("工具", "Tools"),
            Page::Logs => ("日志", "Logs"),
        }
    }
}

const NAV_PAGES: [Page; 4] = [Page::Optimize, Page::Apps, Page::Tools, Page::Logs];

enum UiEvent {
    Log(String),
    StepStart(usize),
    StepDone { step_idx: usize, outcome: StepOutcome },
    JobDone,
    BsodStatus(String),
    RecPath(String),
    NpiChanged,
    AppsInstalled([bool; APP_COUNT]),
    ToolDone(String),
    AppProgress { done: usize, total: usize },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StepState {
    Idle,
    Queued,
    Running,
    Done(StepOutcome),
}

#[derive(Clone, Copy)]
struct HitZone {
    id: i32,
    rc: RECT,
}

#[derive(Clone, Copy, Default)]
struct BtnAnim {
    hover: f32,
    press: f32,
    sheen: f32,
}

static EVENT_TX: OnceLock<Sender<UiEvent>> = OnceLock::new();
static EVENT_RX: OnceLock<Mutex<Receiver<UiEvent>>> = OnceLock::new();
static RUNNING: AtomicBool = AtomicBool::new(false);

struct AppState {
    hwnd: HWND,
    app_icon: HICON,
    dpi: u32,
    rich_edit: bool,
    client_w: i32,
    client_h: i32,

    fonts: Fonts,
    brushes: Brushes,
    surface: GlassSurface,
    app_icons: [HBITMAP; APP_COUNT],

    page: Page,
    // Page & drawer transition animations
    page_anim: f32,          // 0 -> 1 on page switch
    nav_ind_pos: f32,        // smoothly eases 0..3
    settings_open: bool,
    settings_anim: f32,      // 0 (closed) -> 1 (open)
    gear_angle: f32,         // smooth rotation for settings icon
    pulse_phase: f32,        // subtle breathing / running halo phase
    scroll_y: [f32; 4],
    scroll_target: [f32; 4],
    max_scroll: [f32; 4],

    // Per-control hover/press/sheen tweens
    hovered_id: i32,
    pressed_id: i32,
    tracking_mouse: bool,
    btn_anims: HashMap<i32, BtnAnim>,
    step_toggle_anim: [f32; STEP_COUNT],
    nvidia_toggle_anim: f32,
    app_toggle_anim: [f32; APP_COUNT],
    silent_toggle_anim: f32,
    rec_move_anim: f32,
    rec_temp_anim: f32,

    // Hit-test zones built each frame
    hits: Vec<HitZone>,
    timer_active: bool,

    // Native child controls
    edit_rec_target: HWND,
    edit_npi_exe: HWND,
    list_npi_rules: HWND,
    log: HWND,

    // Optimization state (all default ON per user spec)
    step_checked: [bool; STEP_COUNT],
    nvidia_checked: bool,
    states: [StepState; STEP_COUNT],

    // Tools state
    bsod_status: String,
    rec_current_path: String,
    rec_move_checked: bool,
    rec_temp_checked: bool,
    npi_ready: bool,
    npi_rules: Vec<(String, OverlayMode)>,

    // Apps state (all default ON per user spec)
    app_checked: [bool; APP_COUNT],
    app_installed: [bool; APP_COUNT],
    app_silent_checked: bool,

    // Log status line
    last_log_ts: String,
    last_log_text: String,
    last_log_level: Level,

    // Active job state
    running: bool,
    job_total: usize,
    job_done: usize,
    job_label: String,
    current_step: Option<usize>,
}

thread_local! {
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy)]
struct LogTarget {
    hwnd: HWND,
    log: HWND,
    rich_edit: bool,
}

unsafe fn append_log_detached(t: LogTarget, line: &str) -> (String, Level) {
    let (ts, level) = logger::record_ui_line(line);
    let full = format!("[{ts}] {line}\r\n");
    let (col, bold) = match level {
        Level::Step => (COL_LOG_BLUE, true),
        Level::Ok => (COL_LOG_GREEN, line.starts_with('✔')),
        Level::Err => (COL_LOG_RED, line.starts_with('✘')),
        Level::Warn => (COL_LOG_AMBER, line.starts_with('▲')),
        Level::Skip => (COL_LOG_AMBER, line.starts_with('⊘')),
        Level::Cmd | Level::Info => (COL_LOG_TEXT, false),
    };
    if t.rich_edit {
        rich_append(t.log, &format!("[{ts}] "), COL_LOG_TIME, false);
        rich_append(t.log, &format!("{line}\r\n"), col, bold);
    } else {
        let len = GetWindowTextLengthW(t.log);
        SendMessageW(t.log, EM_SETSEL, WPARAM(len as usize), LPARAM(len as isize));
        let w = wide(&full);
        SendMessageW(t.log, EM_REPLACESEL, WPARAM(0), LPARAM(w.as_ptr() as isize));
    }
    SendMessageW(t.log, WM_VSCROLL, WPARAM(SB_BOTTOM.0 as usize), LPARAM(0));
    let _ = InvalidateRect(t.hwnd, None, false);
    (ts, level)
}

unsafe fn clear_log_detached(t: LogTarget) -> (String, Level) {
    logger::reset_ui_counters();
    let _ = SetWindowTextW(t.log, w!(""));
    if t.rich_edit {
        SendMessageW(t.log, EM_SETBKGNDCOLOR, WPARAM(0), LPARAM(COL_LOG_BG.0 as isize));
    }
    append_log_detached(t, "界面日志已清空（完整会话记录仍保留在磁盘日志文件中）。")
}

unsafe fn reload_npi_rules_detached(list_hwnd: HWND, rules: &[(String, OverlayMode)]) {
    SendMessageW(list_hwnd, LB_RESETCONTENT, WPARAM(0), LPARAM(0));
    for (exe, mode) in rules {
        let row = wide(&format!("{exe}  —  {}", mode.label()));
        SendMessageW(list_hwnd, LB_ADDSTRING, WPARAM(0), LPARAM(row.as_ptr() as isize));
    }
}

// ---------------------------------------------------------------- AppState helpers

impl AppState {
    fn log_target(&self) -> LogTarget {
        LogTarget { hwnd: self.hwnd, log: self.log, rich_edit: self.rich_edit }
    }

    fn append_log(&mut self, line: &str) {
        let (ts, lvl) = unsafe { append_log_detached(self.log_target(), line) };
        self.last_log_ts = ts;
        self.last_log_text = line.to_string();
        self.last_log_level = lvl;
    }

    fn reload_npi_rules(&mut self) {
        self.npi_rules = tools::load_overlay_rules();
        unsafe { reload_npi_rules_detached(self.list_npi_rules, &self.npi_rules); }
    }

    fn selected_opt_count(&self) -> usize {
        self.step_checked.iter().filter(|&&v| v).count()
    }

    fn selected_app_count(&self) -> usize {
        self.app_checked.iter().filter(|&&v| v).count()
    }

    fn summary_counts(&self) -> (usize, usize, usize) {
        let mut ok = 0;
        let mut skip = 0;
        let mut issue = 0;
        for s in self.states {
            match s {
                StepState::Done(StepOutcome::Success) => ok += 1,
                StepState::Done(StepOutcome::Skipped) => skip += 1,
                StepState::Done(StepOutcome::Warning | StepOutcome::Failed) => issue += 1,
                _ => {}
            }
        }
        (ok, skip, issue)
    }

    fn s(&self, v: i32) -> i32 {
        sc(v, self.dpi)
    }

    fn sidebar_rect(&self) -> RECT {
        let pad = self.s(OUTER_PAD);
        RECT { left: pad, top: pad, right: pad + self.s(SIDEBAR_W), bottom: self.client_h - pad }
    }

    fn stage_rect(&self) -> RECT {
        let pad = self.s(OUTER_PAD);
        let sb_r = pad + self.s(SIDEBAR_W);
        RECT { left: sb_r + pad, top: pad, right: self.client_w - pad, bottom: self.client_h - pad }
    }

    fn drawer_rect_at(&self, anim: f32) -> RECT {
        let pad = self.s(OUTER_PAD);
        let dw = self.s(DRAWER_W).min(self.client_w - self.s(SIDEBAR_W) - pad * 3);
        let closed_x = self.client_w + self.s(18);
        let open_x = self.client_w - pad - dw;
        let x = lerp_f(closed_x as f32, open_x as f32, ease_out_cubic(anim)).round() as i32;
        RECT { left: x, top: pad, right: x + dw, bottom: self.client_h - pad }
    }

    fn start_timer(&mut self) {
        if !self.timer_active {
            unsafe { SetTimer(self.hwnd, TIMER_ANIM_ID, ANIM_INTERVAL_MS, None); }
            self.timer_active = true;
        }
    }

    fn sync_native_children(&self) {
        unsafe {
            let show_log = self.page == Page::Logs && self.page_anim > 0.35;
            show_hwnd(self.log, show_log);
            if show_log {
                let stage = self.stage_rect();
                let header_h = self.s(54);
                let btn_area = self.s(56);
                let card_rc = RECT {
                    left: stage.left,
                    top: stage.top + header_h,
                    right: stage.right,
                    bottom: stage.bottom - btn_area,
                };
                let pad = self.s(14);
                let lw = (card_rc.right - card_rc.left - pad * 2).max(self.s(120));
                let lh = (card_rc.bottom - card_rc.top - pad * 2).max(self.s(80));
                let _ = MoveWindow(self.log, card_rc.left + pad, card_rc.top + pad, lw, lh, true);
                let inner = RECT { left: self.s(8), top: self.s(6), right: (lw - self.s(8)).max(40), bottom: (lh - self.s(6)).max(40) };
                SendMessageW(self.log, EM_SETRECT, WPARAM(0), LPARAM(&inner as *const _ as isize));
            }

            let show_tools = self.page == Page::Tools && self.settings_open && self.settings_anim > 0.92;
            show_hwnd(self.edit_rec_target, show_tools);
            show_hwnd(self.edit_npi_exe, show_tools);
            show_hwnd(self.list_npi_rules, show_tools);
            if show_tools {
                let dr = self.drawer_rect_at(self.settings_anim);
                let cp = self.s(20);
                let sy = self.scroll_y[Page::Tools.index()].round() as i32;
                let base_y = dr.top + self.s(58) - sy;
                let inner_w = dr.right - dr.left - cp * 2;
                let browse_w = self.s(64);

                // Recording target edit
                let rec_y = base_y + self.s(154);
                let rec_ew = (inner_w - browse_w - self.s(8)).max(self.s(100));
                let _ = MoveWindow(self.edit_rec_target, dr.left + cp + self.s(8), rec_y + self.s(6), rec_ew - self.s(16), self.s(18), true);

                // NPI exe edit
                let npi_y = base_y + self.s(338);
                let npi_ew = (inner_w - self.s(134)).max(self.s(80));
                let _ = MoveWindow(self.edit_npi_exe, dr.left + cp + self.s(8), npi_y + self.s(6), npi_ew - self.s(16), self.s(18), true);

                // Rules listbox
                let list_y = base_y + self.s(418);
                let list_h = (dr.bottom - self.s(22) - list_y).max(self.s(76));
                let _ = MoveWindow(self.list_npi_rules, dr.left + cp + self.s(6), list_y + self.s(5), inner_w - self.s(12), list_h - self.s(10), true);
            }
        }
    }

    fn switch_page(&mut self, p: Page) {
        if self.page == p {
            return;
        }
        self.page = p;
        self.page_anim = 0.0;
        self.settings_open = false;
        self.hovered_id = -1;
        self.sync_native_children();
        self.start_timer();
        unsafe { let _ = InvalidateRect(self.hwnd, None, false); }
    }

    fn toggle_settings(&mut self) {
        self.settings_open = !self.settings_open;
        self.hovered_id = -1;
        self.sync_native_children();
        self.start_timer();
        unsafe { let _ = InvalidateRect(self.hwnd, None, false); }
    }

    /// Advance all active spring/cubic animations; return true if any changed.
    fn tick_animations(&mut self) -> bool {
        let mut active = false;

        // Smooth page transition (~220ms)
        if self.page_anim < 1.0 {
            self.page_anim = (self.page_anim + 0.085).min(1.0);
            active = true;
        }

        // Smooth sliding sidebar indicator
        let nav_target = self.page.index() as f32;
        if (self.nav_ind_pos - nav_target).abs() > 0.004 {
            self.nav_ind_pos += (nav_target - self.nav_ind_pos) * 0.24;
            active = true;
        } else {
            self.nav_ind_pos = nav_target;
        }

        // Smooth settings drawer open/close
        let s_target = if self.settings_open { 1.0 } else { 0.0 };
        if (self.settings_anim - s_target).abs() > 0.004 {
            self.settings_anim = move_toward(self.settings_anim, s_target, 0.095);
            active = true;
        } else {
            self.settings_anim = s_target;
        }

        // Settings gear rotation (turns 60deg when open + gentle hover nudge)
        let g_hover = self.btn_anims.get(&ID_SETTINGS_TOGGLE).map(|a| a.hover).unwrap_or(0.0);
        let g_target = if self.settings_open { 1.05 } else { g_hover * 0.45 };
        if (self.gear_angle - g_target).abs() > 0.004 {
            self.gear_angle += (g_target - self.gear_angle) * 0.20;
            active = true;
        } else {
            self.gear_angle = g_target;
        }

        // Smooth scroll inside settings drawer
        let pi = self.page.index();
        self.scroll_target[pi] = self.scroll_target[pi].clamp(0.0, self.max_scroll[pi]);
        if (self.scroll_y[pi] - self.scroll_target[pi]).abs() > 0.3 {
            self.scroll_y[pi] += (self.scroll_target[pi] - self.scroll_y[pi]) * 0.28;
            active = true;
        } else {
            self.scroll_y[pi] = self.scroll_target[pi];
        }

        // Running job halo phase
        if self.running {
            self.pulse_phase = (self.pulse_phase + 0.06) % std::f32::consts::TAU;
            active = true;
        }

        // Toggle switch knob tweens
        for i in 0..STEP_COUNT {
            let t = if self.step_checked[i] { 1.0 } else { 0.0 };
            if (self.step_toggle_anim[i] - t).abs() > 0.01 {
                self.step_toggle_anim[i] += (t - self.step_toggle_anim[i]) * 0.28;
                active = true;
            } else {
                self.step_toggle_anim[i] = t;
            }
        }
        let nt = if self.nvidia_checked { 1.0 } else { 0.0 };
        if (self.nvidia_toggle_anim - nt).abs() > 0.01 {
            self.nvidia_toggle_anim += (nt - self.nvidia_toggle_anim) * 0.28;
            active = true;
        } else {
            self.nvidia_toggle_anim = nt;
        }
        for i in 0..APP_COUNT {
            let t = if self.app_checked[i] { 1.0 } else { 0.0 };
            if (self.app_toggle_anim[i] - t).abs() > 0.01 {
                self.app_toggle_anim[i] += (t - self.app_toggle_anim[i]) * 0.28;
                active = true;
            } else {
                self.app_toggle_anim[i] = t;
            }
        }
        let st = if self.app_silent_checked { 1.0 } else { 0.0 };
        if (self.silent_toggle_anim - st).abs() > 0.01 {
            self.silent_toggle_anim += (st - self.silent_toggle_anim) * 0.28;
            active = true;
        } else {
            self.silent_toggle_anim = st;
        }
        let rmt = if self.rec_move_checked { 1.0 } else { 0.0 };
        if (self.rec_move_anim - rmt).abs() > 0.01 {
            self.rec_move_anim += (rmt - self.rec_move_anim) * 0.28;
            active = true;
        } else {
            self.rec_move_anim = rmt;
        }
        let rtt = if self.rec_temp_checked { 1.0 } else { 0.0 };
        if (self.rec_temp_anim - rtt).abs() > 0.01 {
            self.rec_temp_anim += (rtt - self.rec_temp_anim) * 0.28;
            active = true;
        } else {
            self.rec_temp_anim = rtt;
        }

        // Per-button hover / press / diagonal sheen animations
        let hovered = self.hovered_id;
        let pressed = self.pressed_id;
        let mut ensure_ids = Vec::with_capacity(2);
        if hovered > 0 && !self.btn_anims.contains_key(&hovered) {
            ensure_ids.push(hovered);
        }
        if pressed > 0 && !self.btn_anims.contains_key(&pressed) {
            ensure_ids.push(pressed);
        }
        for id in ensure_ids {
            self.btn_anims.insert(id, BtnAnim::default());
        }
        let mut dead = Vec::new();
        for (&id, a) in self.btn_anims.iter_mut() {
            let h_t = if id == hovered { 1.0 } else { 0.0 };
            let p_t = if id == pressed { 1.0 } else { 0.0 };
            let prev_h = a.hover;
            if (a.hover - h_t).abs() > 0.01 {
                a.hover = move_toward(a.hover, h_t, 0.14);
                active = true;
            } else {
                a.hover = h_t;
            }
            if (a.press - p_t).abs() > 0.01 {
                a.press = move_toward(a.press, p_t, 0.26);
                active = true;
            } else {
                a.press = p_t;
            }
            // Trigger fresh specular sheen sweep when hover begins
            if h_t > 0.5 && prev_h < 0.05 {
                a.sheen = -0.25;
            }
            if a.sheen < 1.35 && a.hover > 0.05 {
                a.sheen += 0.065;
                active = true;
            }
            if a.hover == 0.0 && a.press == 0.0 {
                dead.push(id);
            }
        }
        for id in dead {
            self.btn_anims.remove(&id);
        }

        // Keep native controls synced when drawer settles or scrolls
        self.sync_native_children();

        if !active && self.timer_active {
            unsafe { let _ = KillTimer(self.hwnd, TIMER_ANIM_ID); }
            self.timer_active = false;
        }
        true
    }

    fn anim(&self, id: i32) -> BtnAnim {
        self.btn_anims.get(&id).copied().unwrap_or_default()
    }

    fn btn_rect_press(&self, rc: RECT, a: BtnAnim) -> RECT {
        let inset = (a.press * self.s(2) as f32).round() as i32;
        let lift = (a.hover * self.s(1) as f32).round() as i32 - (a.press * self.s(1) as f32).round() as i32;
        RECT {
            left: rc.left + inset,
            top: rc.top + inset - lift,
            right: rc.right - inset,
            bottom: rc.bottom - inset - lift,
        }
    }

    unsafe fn paint_toggle(&mut self, hdc_dummy: Option<HDC>, rc: RECT, t: f32, hovered: f32, opacity: f32) {
        let _ = hdc_dummy;
        let tw = (rc.right - rc.left) as f32;
        let th = (rc.bottom - rc.top) as f32;
        let r = th * 0.5;
        let track = lerp_rgb(RGB_TOGGLE_OFF, RGB_TOGGLE_ON, t);
        let fill_a = (0.86 + hovered * 0.12) * opacity;
        self.surface.draw_round_rect(rc, r, track, fill_a);
        self.surface.draw_round_rect_border(rc, r, 1.0, RGB_WHITE, 0.45 * opacity);

        let knob = th - self.s(4) as f32;
        let kx = rc.left as f32 + self.s(2) as f32 + (tw - knob - self.s(4) as f32) * t;
        let ky = rc.top as f32 + self.s(2) as f32;
        let krc = RECT {
            left: kx.round() as i32,
            top: ky.round() as i32,
            right: (kx + knob).round() as i32,
            bottom: (ky + knob).round() as i32,
        };
        self.surface.draw_round_shadow(krc, knob * 0.5, 4.0, 1.0, 0.16 * opacity);
        self.surface.draw_round_rect(krc, knob * 0.5, RGB_WHITE, 0.98 * opacity);
    }

    unsafe fn paint_glass_button(
        &mut self,
        hdc: HDC,
        id: i32,
        rc: RECT,
        label: &str,
        font: HFONT,
        fg: COLORREF,
        tint: Rgb,
        base_alpha: f32,
        opacity: f32,
    ) {
        let a = self.anim(id);
        let brc = self.btn_rect_press(rc, a);
        let r = ((brc.bottom - brc.top) as f32 * 0.5).min(self.s(12) as f32);
        let fill = (base_alpha + a.hover * 0.16 - a.press * 0.06).clamp(0.20, 0.96);
        let rim = (0.72 + a.hover * 0.25).clamp(0.0, 1.0);
        let sheen = if a.hover > 0.05 && a.sheen > -0.2 && a.sheen < 1.3 { Some(a.sheen) } else { None };
        let sh = 0.06 + a.hover * 0.05 - a.press * 0.04;
        self.surface.draw_glass_panel(brc, r, tint, fill, rim, sheen, opacity, sh.max(0.0));
        if opacity > 0.12 && !label.is_empty() {
            draw_rect_text(hdc, label, brc, font, fg, (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0);
        }
    }

    unsafe fn paint(&mut self, hdc_screen: HDC) {
        let w = self.client_w.max(1);
        let h = self.client_h.max(1);
        self.surface.ensure_size(w, h);
        if self.surface.bits.is_null() {
            return;
        }
        self.hits.clear();

        // 1. Ambient blurred liquid-glass wallpaper
        self.surface.copy_backdrop();

        // 2. Left vertical frosted-glass banner
        let sb = self.sidebar_rect();
        self.surface.draw_glass_panel(sb, self.s(16) as f32, RGB_WHITE, 0.62, 0.92, None, 1.0, 0.08);

        // Sliding liquid-glass active nav pill
        let nav_y0 = sb.top + self.s(86);
        let nav_h = self.s(40);
        let nav_step = self.s(48);
        let ind_y = nav_y0 as f32 + self.nav_ind_pos * nav_step as f32;
        let ind_rc = RECT {
            left: sb.left + self.s(10),
            top: ind_y.round() as i32,
            right: sb.right - self.s(10),
            bottom: (ind_y + nav_h as f32).round() as i32,
        };
        self.surface.draw_glass_panel(ind_rc, self.s(12) as f32, RGB_WHITE, 0.78, 0.95, None, 1.0, 0.06);

        // Prepare GDI DC attached to our 32-bit DIB
        let mem_dc = CreateCompatibleDC(hdc_screen);
        let old_bmp = SelectObject(mem_dc, self.surface.bmp);

        // Pre-collect text/icon draws on sidebar so pixel blending & text stay layered cleanly
        // Brand square
        let badge = RECT { left: sb.left + self.s(16), top: sb.top + self.s(18), right: sb.left + self.s(48), bottom: sb.top + self.s(50) };
        self.surface.draw_round_shadow(badge, self.s(10) as f32, 6.0, 2.0, 0.14);
        self.surface.draw_round_rect(badge, self.s(10) as f32, RGB_INK, 0.92);
        self.surface.draw_round_rect_border(badge, self.s(10) as f32, 1.0, RGB_WHITE, 0.35);

        // Nav hover tints (under text)
        for (i, &pg) in NAV_PAGES.iter().enumerate() {
            let id = pg.nav_id();
            let nr = RECT { left: sb.left + self.s(10), top: nav_y0 + i as i32 * nav_step, right: sb.right - self.s(10), bottom: nav_y0 + i as i32 * nav_step + nav_h };
            let a = self.anim(id);
            if pg != self.page && a.hover > 0.01 {
                self.surface.draw_round_rect(nr, self.s(12) as f32, RGB_WHITE, 0.36 * a.hover);
            }
            self.hits.push(HitZone { id, rc: nr });
        }

        // Sidebar status dot
        let (ok, skip, issue) = self.summary_counts();
        let dot_col = if self.running { RGB_STEEL } else if issue > 0 { RGB_AMBER } else { RGB_TOGGLE_ON };
        let sb_dot_rc = RECT { left: sb.left + self.s(18), top: sb.bottom - self.s(42), right: sb.left + self.s(25), bottom: sb.bottom - self.s(35) };
        self.surface.draw_round_rect(sb_dot_rc, self.s(4) as f32, dot_col, 0.95);

        // 3. Stage header icons (Settings Gear + Minimize + Close)
        let stage = self.stage_rect();
        let icon_sz = self.s(32);
        let icon_gap = self.s(8);
        let close_rc = RECT { left: stage.right - icon_sz, top: stage.top + self.s(6), right: stage.right, bottom: stage.top + self.s(6) + icon_sz };
        let min_rc = RECT { left: close_rc.left - icon_gap - icon_sz, top: close_rc.top, right: close_rc.left - icon_gap, bottom: close_rc.bottom };
        let gear_rc = RECT { left: min_rc.left - icon_gap - icon_sz, top: close_rc.top, right: min_rc.left - icon_gap, bottom: close_rc.bottom };

        // Draw circular/rounded glass header buttons
        let a_gear = self.anim(ID_SETTINGS_TOGGLE);
        let g_rc = self.btn_rect_press(gear_rc, a_gear);
        let g_fill = if self.settings_open { 0.88 } else { 0.56 + a_gear.hover * 0.24 };
        let g_sheen = if a_gear.hover > 0.05 && a_gear.sheen > -0.2 && a_gear.sheen < 1.3 { Some(a_gear.sheen) } else { None };
        self.surface.draw_glass_panel(g_rc, icon_sz as f32 * 0.5, RGB_WHITE, g_fill, 0.90, g_sheen, 1.0, 0.07);

        let a_min = self.anim(VID_WIN_MIN);
        let m_rc = self.btn_rect_press(min_rc, a_min);
        self.surface.draw_glass_panel(m_rc, icon_sz as f32 * 0.5, RGB_WHITE, 0.44 + a_min.hover * 0.28, 0.82, None, 1.0, 0.04);

        let a_cls = self.anim(VID_WIN_CLOSE);
        let c_rc = self.btn_rect_press(close_rc, a_cls);
        let c_tint = lerp_rgb(RGB_WHITE, RGB_DANGER, a_cls.hover * 0.85);
        self.surface.draw_glass_panel(c_rc, icon_sz as f32 * 0.5, c_tint, 0.44 + a_cls.hover * 0.38, 0.82, None, 1.0, 0.04);

        // 4. Main stage page content (animated cross-fade + vertical slide)
        let pe = ease_out_cubic(self.page_anim);
        let slide_y = ((1.0 - pe) * self.s(14) as f32).round() as i32;
        let is_hero = self.page != Page::Logs;

        if is_hero {
            let cx = (stage.left + stage.right) as f32 * 0.5;
            let cy = (stage.top + stage.bottom) as f32 * 0.5 - self.s(6) as f32 + slide_y as f32;

            // Subtle concentric liquid-glass halo ring behind the Start button
            let a_start = self.anim(VID_HERO_START);
            let breath = if self.running { (self.pulse_phase.sin() * 0.5 + 0.5) * 6.0 } else { 0.0 };
            let outer_w = self.s(268) as f32 + a_start.hover * self.s(10) as f32 + breath;
            let outer_h = self.s(110) as f32 + a_start.hover * self.s(6) as f32 + breath * 0.6;
            let halo_rc = RECT {
                left: (cx - outer_w * 0.5).round() as i32,
                top: (cy - outer_h * 0.5).round() as i32,
                right: (cx + outer_w * 0.5).round() as i32,
                bottom: (cy + outer_h * 0.5).round() as i32,
            };
            self.surface.draw_glass_panel(halo_rc, outer_h * 0.5, RGB_WHITE, 0.24 + a_start.hover * 0.08, 0.68, None, pe, 0.05);

            // Hero SINGLE Liquid Glass `Start` button
            let bw = self.s(216);
            let bh = self.s(66);
            let start_rc = RECT {
                left: (cx - bw as f32 * 0.5).round() as i32,
                top: (cy - bh as f32 * 0.5).round() as i32,
                right: (cx + bw as f32 * 0.5).round() as i32,
                bottom: (cy + bh as f32 * 0.5).round() as i32,
            };
            let sb_rc = self.btn_rect_press(start_rc, a_start);
            let s_sheen = if a_start.hover > 0.04 && a_start.sheen > -0.2 && a_start.sheen < 1.35 {
                Some(a_start.sheen)
            } else {
                None
            };
            let s_fill = 0.72 + a_start.hover * 0.16 - a_start.press * 0.06;
            self.surface.draw_glass_panel(
                sb_rc,
                (sb_rc.bottom - sb_rc.top) as f32 * 0.5,
                RGB_WHITE,
                s_fill.clamp(0.55, 0.94),
                0.96,
                s_sheen,
                pe,
                (0.11 + a_start.hover * 0.05 - a_start.press * 0.05).max(0.02),
            );

            // Running progress bar subtly tucked right beneath the Start capsule
            if self.running {
                let p_w = self.s(180);
                let p_y = start_rc.bottom + self.s(24);
                let ptr = RECT { left: (cx as i32) - p_w / 2, top: p_y, right: (cx as i32) + p_w / 2, bottom: p_y + self.s(4) };
                self.surface.draw_round_rect(ptr, 2.0, RGB_TOGGLE_OFF, 0.8 * pe);
                let frac = if self.job_total > 0 {
                    (self.job_done as f32 / self.job_total as f32).clamp(0.06, 0.98)
                } else {
                    0.25
                };
                let fw = (p_w as f32 * frac).round() as i32;
                self.surface.draw_round_rect(RECT { left: ptr.left, top: ptr.top, right: ptr.left + fw, bottom: ptr.bottom }, 2.0, RGB_STEEL, 0.92 * pe);
            }

            if self.settings_anim < 0.05 {
                self.hits.push(HitZone { id: VID_HERO_START, rc: start_rc });
            }
        } else {
            // Logs page: frosted glass console frame + single Export pill button
            let header_h = self.s(54);
            let btn_area = self.s(56);
            let card_rc = RECT {
                left: stage.left,
                top: stage.top + header_h + slide_y,
                right: stage.right,
                bottom: stage.bottom - btn_area + slide_y,
            };
            self.surface.draw_glass_panel(card_rc, self.s(16) as f32, RGB_WHITE, 0.72, 0.90, None, pe, 0.07);

            let exp_w = self.s(132);
            let exp_h = self.s(36);
            let exp_rc = RECT {
                left: (stage.left + stage.right - exp_w) / 2,
                top: stage.bottom - exp_h - self.s(6) + slide_y,
                right: (stage.left + stage.right + exp_w) / 2,
                bottom: stage.bottom - self.s(6) + slide_y,
            };
            self.paint_glass_button(mem_dc, VID_LOG_EXPORT, exp_rc, "Export", self.fonts.body_bold, COL_TEXT, RGB_WHITE, 0.72, pe);
            if self.settings_anim < 0.05 {
                self.hits.push(HitZone { id: VID_LOG_EXPORT, rc: exp_rc });
            }
        }

        // Now paint crisp GDI text & vector icons for sidebar, header & hero stage
        let bx = badge.left;
        let by = badge.top;
        let bolt = [
            POINT { x: bx + self.s(18), y: by + self.s(6) },
            POINT { x: bx + self.s(9), y: by + self.s(18) },
            POINT { x: bx + self.s(15), y: by + self.s(18) },
            POINT { x: bx + self.s(13), y: by + self.s(26) },
            POINT { x: bx + self.s(22), y: by + self.s(14) },
            POINT { x: bx + self.s(16), y: by + self.s(14) },
        ];
        let wb = CreateSolidBrush(rgb(0xFF, 0xFF, 0xFF));
        let wp = CreatePen(PS_SOLID, 1, rgb(0xFF, 0xFF, 0xFF));
        let ob = SelectObject(mem_dc, wb);
        let op = SelectObject(mem_dc, wp);
        let _ = Polygon(mem_dc, &bolt);
        SelectObject(mem_dc, op);
        SelectObject(mem_dc, ob);
        let _ = DeleteObject(wp);
        let _ = DeleteObject(wb);

        draw_rect_text(
            mem_dc,
            "一键优化",
            RECT { left: sb.left + self.s(56), top: sb.top + self.s(18), right: sb.right - self.s(8), bottom: sb.top + self.s(36) },
            self.fonts.section,
            COL_TEXT,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );
        draw_rect_text(
            mem_dc,
            &format!("v{APP_VERSION}"),
            RECT { left: sb.left + self.s(56), top: sb.top + self.s(34), right: sb.right - self.s(8), bottom: sb.top + self.s(50) },
            self.fonts.small,
            COL_TEXT_MUTED,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );

        let nav_labels = ["优化", "安装", "工具", "日志"];
        for (i, &pg) in NAV_PAGES.iter().enumerate() {
            let active = pg == self.page;
            let nr = RECT {
                left: sb.left + self.s(10),
                top: nav_y0 + i as i32 * nav_step,
                right: sb.right - self.s(10),
                bottom: nav_y0 + i as i32 * nav_step + nav_h,
            };
            let fg = if active { COL_TEXT } else { COL_TEXT_SUB };
            draw_nav_icon(mem_dc, pg.nav_id(), nr.left + self.s(22), (nr.top + nr.bottom) / 2, self.dpi, fg);
            draw_rect_text(
                mem_dc,
                nav_labels[i],
                RECT { left: nr.left + self.s(42), top: nr.top, right: nr.right - self.s(18), bottom: nr.bottom },
                if active { self.fonts.body_bold } else { self.fonts.body },
                fg,
                (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
            );
            if pg == Page::Logs {
                let (_l, w_cnt, e_cnt) = logger::stats();
                if e_cnt > 0 || w_cnt > 0 {
                    let dot = RECT { left: nr.right - self.s(16), top: (nr.top + nr.bottom) / 2 - self.s(3), right: nr.right - self.s(10), bottom: (nr.top + nr.bottom) / 2 + self.s(3) };
                    let dc = if e_cnt > 0 { RGB_DANGER } else { RGB_AMBER };
                    let db = CreateSolidBrush(rgb(dc.0, dc.1, dc.2));
                    let dp = CreatePen(PS_SOLID, 1, rgb(dc.0, dc.1, dc.2));
                    let ob2 = SelectObject(mem_dc, db);
                    let op2 = SelectObject(mem_dc, dp);
                    let _ = windows::Win32::Graphics::Gdi::Ellipse(mem_dc, dot.left, dot.top, dot.right, dot.bottom);
                    SelectObject(mem_dc, op2);
                    SelectObject(mem_dc, ob2);
                    let _ = DeleteObject(dp);
                    let _ = DeleteObject(db);
                }
            }
        }

        // Sidebar bottom status
        let sb_status = if self.running {
            format!("执行中 {}/{}", (self.job_done + 1).min(self.job_total.max(1)), self.job_total.max(1))
        } else if issue > 0 {
            format!("完成 {ok} · 提示 {issue}")
        } else if ok + skip > 0 {
            format!("完成 {ok} · 跳过 {skip}")
        } else {
            "Ready · 管理员".to_string()
        };
        draw_rect_text(
            mem_dc,
            &sb_status,
            RECT { left: sb.left + self.s(32), top: sb.bottom - self.s(49), right: sb.right - self.s(10), bottom: sb.bottom - self.s(28) },
            self.fonts.small,
            COL_TEXT_SUB,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );
        draw_rect_text(
            mem_dc,
            "Administrator",
            RECT { left: sb.left + self.s(18), top: sb.bottom - self.s(29), right: sb.right - self.s(10), bottom: sb.bottom - self.s(12) },
            self.fonts.small,
            COL_TEXT_MUTED,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );

        // Stage Header title
        let (pt_cn, pt_en) = self.page.title();
        draw_rect_text(
            mem_dc,
            pt_cn,
            RECT { left: stage.left + self.s(6), top: stage.top + self.s(4), right: stage.left + self.s(76), bottom: stage.top + self.s(38) },
            self.fonts.title,
            COL_TEXT,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );
        draw_rect_text(
            mem_dc,
            pt_en,
            RECT { left: stage.left + self.s(54), top: stage.top + self.s(9), right: stage.left + self.s(180), bottom: stage.top + self.s(38) },
            self.fonts.small,
            COL_TEXT_MUTED,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );

        // Header icon glyphs
        draw_gear_icon(
            mem_dc,
            (g_rc.left + g_rc.right) as f32 * 0.5,
            (g_rc.top + g_rc.bottom) as f32 * 0.5,
            self.s(8) as f32,
            self.gear_angle,
            COL_TEXT,
            self.s(1).max(1),
        );
        draw_win_icon(mem_dc, VID_WIN_MIN, (m_rc.left + m_rc.right) / 2, (m_rc.top + m_rc.bottom) / 2, self.dpi, COL_TEXT_SUB);
        draw_win_icon(
            mem_dc,
            VID_WIN_CLOSE,
            (c_rc.left + c_rc.right) / 2,
            (c_rc.top + c_rc.bottom) / 2,
            self.dpi,
            if a_cls.hover > 0.35 { rgb(0xFF, 0xFF, 0xFF) } else { COL_TEXT_SUB },
        );

        // Hero page text (Start button label + calm caption + subtle bottom log line)
        if is_hero {
            let cx = (stage.left + stage.right) as f32 * 0.5;
            let cy = (stage.top + stage.bottom) as f32 * 0.5 - self.s(6) as f32 + slide_y as f32;
            let a_start = self.anim(VID_HERO_START);
            let bw = self.s(216);
            let bh = self.s(66);
            let start_rc = self.btn_rect_press(
                RECT {
                    left: (cx - bw as f32 * 0.5).round() as i32,
                    top: (cy - bh as f32 * 0.5).round() as i32,
                    right: (cx + bw as f32 * 0.5).round() as i32,
                    bottom: (cy + bh as f32 * 0.5).round() as i32,
                },
                a_start,
            );
            let start_txt = if self.running {
                format!("{}/{}", (self.job_done + 1).min(self.job_total.max(1)), self.job_total.max(1))
            } else {
                "Start".to_string()
            };
            let btn_fg = if self.running { rgb(RGB_STEEL.0, RGB_STEEL.1, RGB_STEEL.2) } else { COL_TEXT };
            draw_rect_text(mem_dc, &start_txt, start_rc, self.fonts.hero, btn_fg, (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0);

            let sub_txt = if self.running {
                self.job_label.clone()
            } else {
                match self.page {
                    Page::Optimize => {
                        if ok + skip + issue > 0 {
                            format!("Done {ok}  ·  Skip {skip}  ·  Issue {issue}")
                        } else {
                            format!("{} / {STEP_COUNT} items enabled", self.selected_opt_count())
                        }
                    }
                    Page::Apps => {
                        let inst = self.app_installed.iter().filter(|&&v| v).count();
                        format!("{} / {APP_COUNT} selected  ·  {inst} installed", self.selected_app_count())
                    }
                    Page::Tools => self.bsod_status.clone(),
                    Page::Logs => String::new(),
                }
            };
            draw_rect_text(
                mem_dc,
                &sub_txt,
                RECT {
                    left: stage.left + self.s(32),
                    top: (cy + bh as f32 * 0.5).round() as i32 + self.s(34),
                    right: stage.right - self.s(32),
                    bottom: (cy + bh as f32 * 0.5).round() as i32 + self.s(56),
                },
                self.fonts.small,
                COL_TEXT_MUTED,
                (DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
            );

            // Quiet latest log line floating softly at the bottom
            let log_line = if self.last_log_ts.is_empty() {
                self.last_log_text.clone()
            } else {
                format!("[{}]  {}", self.last_log_ts, self.last_log_text)
            };
            draw_rect_text(
                mem_dc,
                &log_line,
                RECT { left: stage.left + self.s(14), top: stage.bottom - self.s(26), right: stage.right - self.s(14), bottom: stage.bottom - self.s(6) },
                self.fonts.small,
                COL_TEXT_MUTED,
                (DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
            );
        }

        // Always allow clicking header buttons when drawer is closed or open
        self.hits.push(HitZone { id: ID_SETTINGS_TOGGLE, rc: gear_rc });
        self.hits.push(HitZone { id: VID_WIN_MIN, rc: min_rc });
        self.hits.push(HitZone { id: VID_WIN_CLOSE, rc: close_rc });

        // 5. Slide-in frosted liquid-glass Settings drawer (overlays right side cleanly)
        if self.settings_anim > 0.01 {
            let sa = ease_out_cubic(self.settings_anim);
            let dr = self.drawer_rect_at(self.settings_anim);

            // Subtle frosted veil over the stage behind the drawer (click to close)
            self.surface.fill_rect_alpha(
                RECT { left: sb.right, top: 0, right: w, bottom: h },
                Rgb(0xD8, 0xDF, 0xE8),
                0.24 * sa,
            );
            self.hits.clear();
            self.hits.push(HitZone { id: VID_SETTINGS_BACKDROP, rc: RECT { left: 0, top: 0, right: dr.left, bottom: h } });
            self.hits.push(HitZone { id: VID_WIN_MIN, rc: min_rc });
            self.hits.push(HitZone { id: VID_WIN_CLOSE, rc: close_rc });
            self.hits.push(HitZone { id: ID_SETTINGS_TOGGLE, rc: gear_rc });

            // Floating liquid-glass drawer panel
            self.surface.draw_glass_panel(dr, self.s(16) as f32, RGB_WHITE, 0.78, 0.96, None, sa, 0.16);
            self.paint_settings_drawer(mem_dc, dr, sa);
        }

        // Subtle crisp outer rim highlight for true rounded liquid-glass window feel
        self.surface.draw_window_outer_rim(self.s(WIN_CORNER_R) as f32);

        let _ = BitBlt(hdc_screen, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        let _ = DeleteDC(mem_dc);
    }

    unsafe fn paint_settings_drawer(&mut self, hdc: HDC, dr: RECT, op: f32) {
        let cp = self.s(20);
        let hdr_h = self.s(54);
        let close_sz = self.s(28);
        let cls_rc = RECT {
            left: dr.right - cp - close_sz,
            top: dr.top + (hdr_h - close_sz) / 2,
            right: dr.right - cp,
            bottom: dr.top + (hdr_h + close_sz) / 2,
        };
        let a_cls = self.anim(VID_SETTINGS_CLOSE);
        let c_rc = self.btn_rect_press(cls_rc, a_cls);
        self.surface.draw_glass_panel(c_rc, close_sz as f32 * 0.5, RGB_WHITE, 0.55 + a_cls.hover * 0.30, 0.85, None, op, 0.04);
        draw_win_icon(hdc, VID_WIN_CLOSE, (c_rc.left + c_rc.right) / 2, (c_rc.top + c_rc.bottom) / 2, self.dpi, COL_TEXT_SUB);
        self.hits.push(HitZone { id: VID_SETTINGS_CLOSE, rc: cls_rc });

        let (hdr_title, hdr_meta) = match self.page {
            Page::Optimize => ("优化项设置", format!("{}/{} 已开启", self.selected_opt_count(), STEP_COUNT)),
            Page::Apps => ("软件安装设置", format!("{}/{} 已勾选", self.selected_app_count(), APP_COUNT)),
            Page::Tools => ("工具配置", "3 项实用工具".to_string()),
            Page::Logs => ("日志操作", {
                let (l, w_c, e_c) = logger::stats();
                format!("{l} 行 · {w_c} 警 · {e_c} 错")
            }),
        };
        draw_rect_text(
            hdc,
            hdr_title,
            RECT { left: dr.left + cp, top: dr.top + self.s(10), right: cls_rc.left - self.s(8), bottom: dr.top + self.s(30) },
            self.fonts.section,
            COL_TEXT,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );
        draw_rect_text(
            hdc,
            &hdr_meta,
            RECT { left: dr.left + cp, top: dr.top + self.s(28), right: cls_rc.left - self.s(8), bottom: dr.top + self.s(46) },
            self.fonts.small,
            COL_TEXT_MUTED,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );
        // Header hairline divider
        self.surface.fill_rect_alpha(
            RECT { left: dr.left + cp, top: dr.top + hdr_h, right: dr.right - cp, bottom: dr.top + hdr_h + 1 },
            Rgb(0x9A, 0xA6, 0xB8),
            0.22 * op,
        );

        let content_top = dr.top + hdr_h + self.s(10);
        let content_bot = dr.bottom - self.s(14);
        let content_h = (content_bot - content_top).max(1);
        let inner_w = dr.right - dr.left - cp * 2;
        let pi = self.page.index();

        match self.page {
            Page::Optimize => {
                // Quick selection chips
                let chip_h = self.s(26);
                let chips = [
                    (VID_OPT_ALL, "All", self.s(54)),
                    (VID_OPT_NONE, "None", self.s(62)),
                    (VID_OPT_SYS, "System", self.s(72)),
                ];
                let mut cx = dr.left + cp;
                for (cid, clbl, cw) in chips {
                    let crc = RECT { left: cx, top: content_top, right: cx + cw, bottom: content_top + chip_h };
                    self.paint_glass_button(hdc, cid, crc, clbl, self.fonts.small_bold, COL_TEXT_SUB, RGB_WHITE, 0.58, op);
                    self.hits.push(HitZone { id: cid, rc: crc });
                    cx += cw + self.s(8);
                }

                let list_top = content_top + chip_h + self.s(12);
                let list_h = (content_bot - list_top).max(1);
                let row_h = self.s(46);
                let sub_h = self.s(32);
                let total_h = STEP_COUNT as i32 * row_h + sub_h;
                self.max_scroll[pi] = (total_h - list_h).max(0) as f32;
                let sy = self.scroll_y[pi].round() as i32;

                let clip = CreateRoundRectRgn(dr.left + 4, list_top, dr.right - 4, content_bot, 8, 8);
                SelectClipRgn(hdc, clip);
                self.surface.clip_y = Some((list_top, content_bot));
                let mut ry = list_top - sy;
                for i in 0..STEP_COUNT {
                    let r_bot = ry + row_h;
                    if r_bot >= list_top && ry <= content_bot {
                        let tw = self.s(36);
                        let th = self.s(20);
                        let tgl_rc = RECT { left: dr.right - cp - tw, top: ry + (row_h - th) / 2, right: dr.right - cp, bottom: ry + (row_h + th) / 2 };
                        let run_w = self.s(38);
                        let run_h = self.s(22);
                        let run_rc = RECT { left: tgl_rc.left - self.s(8) - run_w, top: ry + (row_h - run_h) / 2, right: tgl_rc.left - self.s(8), bottom: ry + (row_h + run_h) / 2 };
                        let text_r = run_rc.left - self.s(8);

                        if i > 0 {
                            self.surface.fill_rect_alpha(
                                RECT { left: dr.left + cp, top: ry, right: dr.right - cp, bottom: ry + 1 },
                                Rgb(0x9A, 0xA6, 0xB8),
                                0.16 * op,
                            );
                        }
                        draw_rect_text(
                            hdc,
                            STEP_META[i].label,
                            RECT { left: dr.left + cp, top: ry + self.s(5), right: text_r, bottom: ry + row_h / 2 + self.s(2) },
                            self.fonts.small_bold,
                            if self.step_checked[i] { COL_TEXT } else { COL_TEXT_MUTED },
                            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
                        );
                        draw_rect_text(
                            hdc,
                            STEP_META[i].hint,
                            RECT { left: dr.left + cp, top: ry + row_h / 2, right: text_r, bottom: r_bot - self.s(4) },
                            self.fonts.small,
                            COL_TEXT_MUTED,
                            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
                        );

                        self.paint_glass_button(hdc, VID_OPT_RUN_BASE + i as i32, run_rc, "Run", self.fonts.small_bold, COL_TEXT_SUB, RGB_WHITE, 0.56, op);
                        let t_anim = self.anim(VID_OPT_TOGGLE_BASE + i as i32);
                        self.paint_toggle(None, tgl_rc, self.step_toggle_anim[i], t_anim.hover, op);

                        if ry >= list_top - self.s(12) && r_bot <= content_bot + self.s(12) {
                            self.hits.push(HitZone { id: VID_OPT_RUN_BASE + i as i32, rc: run_rc });
                            self.hits.push(HitZone { id: VID_OPT_TOGGLE_BASE + i as i32, rc: tgl_rc });
                        }
                    }
                    ry = r_bot;
                    if i == 11 {
                        let s_bot = ry + sub_h;
                        if s_bot >= list_top && ry <= content_bot {
                            let tw = self.s(32);
                            let th = self.s(18);
                            let tgl_rc = RECT { left: dr.right - cp - tw, top: ry + (sub_h - th) / 2, right: dr.right - cp, bottom: ry + (sub_h + th) / 2 };
                            draw_rect_text(
                                hdc,
                                "↳ Include NVIDIA App",
                                RECT { left: dr.left + cp + self.s(8), top: ry, right: tgl_rc.left - self.s(8), bottom: s_bot },
                                self.fonts.small,
                                COL_TEXT_SUB,
                                (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
                            );
                            let nt_a = self.anim(VID_OPT_NVIDIA_APP);
                            self.paint_toggle(None, tgl_rc, self.nvidia_toggle_anim, nt_a.hover, op);
                            if ry >= list_top && s_bot <= content_bot {
                                self.hits.push(HitZone { id: VID_OPT_NVIDIA_APP, rc: tgl_rc });
                            }
                        }
                        ry = s_bot;
                    }
                }
                self.surface.clip_y = None;
                SelectClipRgn(hdc, None);
                let _ = DeleteObject(clip);
            }
            Page::Apps => {
                let chip_h = self.s(26);
                let all_rc = RECT { left: dr.left + cp, top: content_top, right: dr.left + cp + self.s(54), bottom: content_top + chip_h };
                let none_rc = RECT { left: all_rc.right + self.s(8), top: content_top, right: all_rc.right + self.s(70), bottom: content_top + chip_h };
                self.paint_glass_button(hdc, VID_APP_ALL, all_rc, "All", self.fonts.small_bold, COL_TEXT_SUB, RGB_WHITE, 0.58, op);
                self.paint_glass_button(hdc, VID_APP_NONE, none_rc, "None", self.fonts.small_bold, COL_TEXT_SUB, RGB_WHITE, 0.58, op);
                self.hits.push(HitZone { id: VID_APP_ALL, rc: all_rc });
                self.hits.push(HitZone { id: VID_APP_NONE, rc: none_rc });

                let stw = self.s(34);
                let sth = self.s(18);
                let stgl = RECT { left: dr.right - cp - stw, top: content_top + (chip_h - sth) / 2, right: dr.right - cp, bottom: content_top + (chip_h + sth) / 2 };
                draw_rect_text(
                    hdc,
                    "Silent",
                    RECT { left: none_rc.right + self.s(8), top: content_top, right: stgl.left - self.s(6), bottom: content_top + chip_h },
                    self.fonts.small,
                    COL_TEXT_SUB,
                    (DT_RIGHT | DT_VCENTER | DT_SINGLELINE).0,
                );
                let sa = self.anim(VID_APP_SILENT);
                self.paint_toggle(None, stgl, self.silent_toggle_anim, sa.hover, op);
                self.hits.push(HitZone { id: VID_APP_SILENT, rc: stgl });

                let list_top = content_top + chip_h + self.s(12);
                let list_h = (content_bot - list_top).max(1);
                let row_h = self.s(48);
                let total_h = APP_COUNT as i32 * row_h;
                self.max_scroll[pi] = (total_h - list_h).max(0) as f32;
                let sy = self.scroll_y[pi].round() as i32;

                let clip = CreateRoundRectRgn(dr.left + 4, list_top, dr.right - 4, content_bot, 8, 8);
                SelectClipRgn(hdc, clip);
                self.surface.clip_y = Some((list_top, content_bot));
                let icon_sz = self.s(26);
                let mut ry = list_top - sy;
                for i in 0..APP_COUNT {
                    let r_bot = ry + row_h;
                    if r_bot >= list_top && ry <= content_bot {
                        if i > 0 {
                            self.surface.fill_rect_alpha(
                                RECT { left: dr.left + cp, top: ry, right: dr.right - cp, bottom: ry + 1 },
                                Rgb(0x9A, 0xA6, 0xB8),
                                0.16 * op,
                            );
                        }
                        let ix = dr.left + cp;
                        let iy = ry + (row_h - icon_sz) / 2;
                        draw_icon(hdc, self.app_icons[i], ix, iy, icon_sz);

                        let tw = self.s(34);
                        let th = self.s(19);
                        let tgl_rc = RECT { left: dr.right - cp - tw, top: ry + (row_h - th) / 2, right: dr.right - cp, bottom: ry + (row_h + th) / 2 };
                        let inst_w = self.s(42);
                        let inst_h = self.s(22);
                        let inst_rc = RECT { left: tgl_rc.left - self.s(8) - inst_w, top: ry + (row_h - inst_h) / 2, right: tgl_rc.left - self.s(8), bottom: ry + (row_h + inst_h) / 2 };
                        let site_w = self.s(36);
                        let site_rc = RECT { left: inst_rc.left - self.s(6) - site_w, top: ry + (row_h - inst_h) / 2, right: inst_rc.left - self.s(6), bottom: ry + (row_h + inst_h) / 2 };

                        let tx = ix + icon_sz + self.s(10);
                        let tr = site_rc.left - self.s(6);
                        draw_rect_text(
                            hdc,
                            APPS[i].name,
                            RECT { left: tx, top: ry + self.s(6), right: tr, bottom: ry + row_h / 2 + self.s(2) },
                            self.fonts.small_bold,
                            COL_TEXT,
                            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
                        );
                        let sub = if self.app_installed[i] { "Installed" } else { APPS[i].tag };
                        draw_rect_text(
                            hdc,
                            sub,
                            RECT { left: tx, top: ry + row_h / 2, right: tr, bottom: r_bot - self.s(5) },
                            self.fonts.small,
                            if self.app_installed[i] { rgb(0x2F, 0x7D, 0x54) } else { COL_TEXT_MUTED },
                            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
                        );

                        self.paint_glass_button(hdc, VID_APP_SITE_BASE + i as i32, site_rc, "Web", self.fonts.small, COL_TEXT_MUTED, RGB_WHITE, 0.40, op);
                        self.paint_glass_button(hdc, VID_APP_INSTALL_BASE + i as i32, inst_rc, "Get", self.fonts.small_bold, COL_TEXT, RGB_WHITE, 0.62, op);
                        let ta = self.anim(VID_APP_TOGGLE_BASE + i as i32);
                        self.paint_toggle(None, tgl_rc, self.app_toggle_anim[i], ta.hover, op);

                        if ry >= list_top - self.s(10) && r_bot <= content_bot + self.s(10) {
                            self.hits.push(HitZone { id: VID_APP_SITE_BASE + i as i32, rc: site_rc });
                            self.hits.push(HitZone { id: VID_APP_INSTALL_BASE + i as i32, rc: inst_rc });
                            self.hits.push(HitZone { id: VID_APP_TOGGLE_BASE + i as i32, rc: tgl_rc });
                        }
                    }
                    ry = r_bot;
                }
                self.surface.clip_y = None;
                SelectClipRgn(hdc, None);
                let _ = DeleteObject(clip);
            }
            Page::Tools => {
                self.max_scroll[pi] = 0.0;
                let base_y = dr.top + hdr_h + self.s(4);

                // Section 1: BSOD
                draw_rect_text(
                    hdc,
                    "蓝屏分析 · Minidump / Event 1001",
                    RECT { left: dr.left + cp, top: base_y + self.s(8), right: dr.right - cp, bottom: base_y + self.s(26) },
                    self.fonts.small_bold,
                    COL_TEXT,
                    (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
                );
                draw_rect_text(
                    hdc,
                    &self.bsod_status,
                    RECT { left: dr.left + cp, top: base_y + self.s(28), right: dr.right - cp, bottom: base_y + self.s(48) },
                    self.fonts.small,
                    COL_TEXT_MUTED,
                    (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
                );
                let b1 = RECT { left: dr.left + cp, top: base_y + self.s(54), right: dr.left + cp + self.s(96), bottom: base_y + self.s(82) };
                let b2 = RECT { left: b1.right + self.s(8), top: b1.top, right: b1.right + self.s(132), bottom: b1.bottom };
                self.paint_glass_button(hdc, VID_TOOL_BSOD_SCAN, b1, "Scan BSOD", self.fonts.small_bold, COL_TEXT, RGB_WHITE, 0.72, op);
                self.paint_glass_button(hdc, VID_TOOL_BSOD_OPEN, b2, "Open Minidump", self.fonts.small_bold, COL_TEXT_SUB, RGB_WHITE, 0.56, op);
                self.hits.push(HitZone { id: VID_TOOL_BSOD_SCAN, rc: b1 });
                self.hits.push(HitZone { id: VID_TOOL_BSOD_OPEN, rc: b2 });

                // Divider
                self.surface.fill_rect_alpha(
                    RECT { left: dr.left + cp, top: base_y + self.s(98), right: dr.right - cp, bottom: base_y + self.s(99) },
                    Rgb(0x9A, 0xA6, 0xB8),
                    0.20 * op,
                );

                // Section 2: NVIDIA Recording Path
                draw_rect_text(
                    hdc,
                    "NVIDIA App 录制路径迁移",
                    RECT { left: dr.left + cp, top: base_y + self.s(110), right: dr.right - cp, bottom: base_y + self.s(128) },
                    self.fonts.small_bold,
                    COL_TEXT,
                    (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
                );
                draw_rect_text(
                    hdc,
                    &self.rec_current_path,
                    RECT { left: dr.left + cp, top: base_y + self.s(130), right: dr.right - cp, bottom: base_y + self.s(148) },
                    self.fonts.small,
                    COL_TEXT_MUTED,
                    (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
                );
                let browse_w = self.s(64);
                let rec_y = base_y + self.s(154);
                let rec_ew = (inner_w - browse_w - self.s(8)).max(self.s(100));
                self.surface.draw_round_rect(RECT { left: dr.left + cp, top: rec_y, right: dr.left + cp + rec_ew, bottom: rec_y + self.s(30) }, self.s(8) as f32, Rgb(0xFA, 0xFB, 0xFD), 0.96 * op);
                self.surface.draw_round_rect_border(RECT { left: dr.left + cp, top: rec_y, right: dr.left + cp + rec_ew, bottom: rec_y + self.s(30) }, self.s(8) as f32, 1.0, Rgb(0xC5, 0xCE, 0xDB), 0.85 * op);
                let rb = RECT { left: dr.left + cp + rec_ew + self.s(8), top: rec_y, right: dr.right - cp, bottom: rec_y + self.s(30) };
                self.paint_glass_button(hdc, VID_TOOL_REC_BROWSE, rb, "Browse", self.fonts.small_bold, COL_TEXT_SUB, RGB_WHITE, 0.58, op);
                self.hits.push(HitZone { id: VID_TOOL_REC_BROWSE, rc: rb });

                // Two compact toggles
                let ty = rec_y + self.s(38);
                let tw = self.s(32);
                let th = self.s(18);
                let m_tgl = RECT { left: dr.left + cp, top: ty, right: dr.left + cp + tw, bottom: ty + th };
                let t_tgl = RECT { left: dr.left + cp + inner_w / 2, top: ty, right: dr.left + cp + inner_w / 2 + tw, bottom: ty + th };
                self.paint_toggle(None, m_tgl, self.rec_move_anim, self.anim(VID_TOOL_REC_MOVE).hover, op);
                self.paint_toggle(None, t_tgl, self.rec_temp_anim, self.anim(VID_TOOL_REC_TEMP).hover, op);
                draw_rect_text(hdc, "Move files", RECT { left: m_tgl.right + self.s(6), top: ty, right: t_tgl.left - self.s(4), bottom: ty + th }, self.fonts.small, COL_TEXT_SUB, (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0);
                draw_rect_text(hdc, "Sync Temp", RECT { left: t_tgl.right + self.s(6), top: ty, right: dr.right - cp, bottom: ty + th }, self.fonts.small, COL_TEXT_SUB, (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0);
                self.hits.push(HitZone { id: VID_TOOL_REC_MOVE, rc: m_tgl });
                self.hits.push(HitZone { id: VID_TOOL_REC_TEMP, rc: t_tgl });

                let ra = RECT { left: dr.left + cp, top: ty + self.s(26), right: dr.left + cp + self.s(96), bottom: ty + self.s(54) };
                let rr = RECT { left: ra.right + self.s(8), top: ra.top, right: ra.right + self.s(86), bottom: ra.bottom };
                self.paint_glass_button(hdc, VID_TOOL_REC_APPLY, ra, "Apply", self.fonts.small_bold, COL_TEXT, RGB_WHITE, 0.72, op);
                self.paint_glass_button(hdc, VID_TOOL_REC_REFRESH, rr, "Refresh", self.fonts.small_bold, COL_TEXT_SUB, RGB_WHITE, 0.56, op);
                self.hits.push(HitZone { id: VID_TOOL_REC_APPLY, rc: ra });
                self.hits.push(HitZone { id: VID_TOOL_REC_REFRESH, rc: rr });

                // Divider
                self.surface.fill_rect_alpha(
                    RECT { left: dr.left + cp, top: base_y + self.s(260), right: dr.right - cp, bottom: base_y + self.s(261) },
                    Rgb(0x9A, 0xA6, 0xB8),
                    0.20 * op,
                );

                // Section 3: NVIDIA Overlay (NPI)
                draw_rect_text(
                    hdc,
                    "NVIDIA 覆盖层开关 (NPI)",
                    RECT { left: dr.left + cp, top: base_y + self.s(272), right: dr.right - cp, bottom: base_y + self.s(290) },
                    self.fonts.small_bold,
                    COL_TEXT,
                    (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
                );
                let nd = RECT { left: dr.left + cp, top: base_y + self.s(296), right: dr.left + cp + self.s(86), bottom: base_y + self.s(322) };
                let no = RECT { left: nd.right + self.s(8), top: nd.top, right: nd.right + self.s(86), bottom: nd.bottom };
                let dl_lbl = if tools::has_embedded_npi() { "Extract" } else { "Download" };
                self.paint_glass_button(hdc, VID_TOOL_NPI_DL, nd, dl_lbl, self.fonts.small_bold, COL_TEXT_SUB, RGB_WHITE, 0.58, op);
                self.paint_glass_button(hdc, VID_TOOL_NPI_OPEN, no, "Open NPI", self.fonts.small_bold, COL_TEXT_SUB, RGB_WHITE, 0.58, op);
                self.hits.push(HitZone { id: VID_TOOL_NPI_DL, rc: nd });
                self.hits.push(HitZone { id: VID_TOOL_NPI_OPEN, rc: no });

                let npi_y = base_y + self.s(338);
                let npi_ew = (inner_w - self.s(134)).max(self.s(80));
                self.surface.draw_round_rect(RECT { left: dr.left + cp, top: npi_y, right: dr.left + cp + npi_ew, bottom: npi_y + self.s(30) }, self.s(8) as f32, Rgb(0xFA, 0xFB, 0xFD), 0.96 * op);
                self.surface.draw_round_rect_border(RECT { left: dr.left + cp, top: npi_y, right: dr.left + cp + npi_ew, bottom: npi_y + self.s(30) }, self.s(8) as f32, 1.0, Rgb(0xC5, 0xCE, 0xDB), 0.85 * op);
                let nb = RECT { left: dr.left + cp + npi_ew + self.s(8), top: npi_y, right: dr.left + cp + npi_ew + self.s(66), bottom: npi_y + self.s(30) };
                let ns = RECT { left: nb.right + self.s(6), top: npi_y, right: dr.right - cp, bottom: npi_y + self.s(30) };
                self.paint_glass_button(hdc, VID_TOOL_NPI_BROWSE, nb, "EXE", self.fonts.small_bold, COL_TEXT_SUB, RGB_WHITE, 0.58, op);
                self.paint_glass_button(hdc, VID_TOOL_NPI_SCAN, ns, "Scan", self.fonts.small_bold, COL_TEXT_SUB, RGB_WHITE, 0.58, op);
                self.hits.push(HitZone { id: VID_TOOL_NPI_BROWSE, rc: nb });
                self.hits.push(HitZone { id: VID_TOOL_NPI_SCAN, rc: ns });

                let ab_y = base_y + self.s(378);
                let ab_w = (inner_w - self.s(16)) / 3;
                let a1 = RECT { left: dr.left + cp, top: ab_y, right: dr.left + cp + ab_w, bottom: ab_y + self.s(28) };
                let a2 = RECT { left: a1.right + self.s(8), top: ab_y, right: a1.right + self.s(8) + ab_w, bottom: ab_y + self.s(28) };
                let a3 = RECT { left: a2.right + self.s(8), top: ab_y, right: dr.right - cp, bottom: ab_y + self.s(28) };
                self.paint_glass_button(hdc, VID_TOOL_NPI_DISABLE, a1, "Disable", self.fonts.small_bold, rgb(0xA8, 0x34, 0x34), Rgb(0xFD, 0xEC, 0xEC), 0.72, op);
                self.paint_glass_button(hdc, VID_TOOL_NPI_WHITELIST, a2, "Allow", self.fonts.small_bold, rgb(0x2D, 0x5B, 0x88), Rgb(0xEC, 0xF3, 0xFC), 0.72, op);
                self.paint_glass_button(hdc, VID_TOOL_NPI_DEFAULT, a3, "Default", self.fonts.small_bold, COL_TEXT_SUB, RGB_WHITE, 0.58, op);
                self.hits.push(HitZone { id: VID_TOOL_NPI_DISABLE, rc: a1 });
                self.hits.push(HitZone { id: VID_TOOL_NPI_WHITELIST, rc: a2 });
                self.hits.push(HitZone { id: VID_TOOL_NPI_DEFAULT, rc: a3 });

                let list_y = base_y + self.s(418);
                let list_h = (dr.bottom - self.s(22) - list_y).max(self.s(76));
                self.surface.draw_round_rect(RECT { left: dr.left + cp, top: list_y, right: dr.right - cp, bottom: list_y + list_h }, self.s(10) as f32, Rgb(0xFA, 0xFB, 0xFD), 0.94 * op);
                self.surface.draw_round_rect_border(RECT { left: dr.left + cp, top: list_y, right: dr.right - cp, bottom: list_y + list_h }, self.s(10) as f32, 1.0, Rgb(0xD0, 0xD7, 0xE2), 0.80 * op);
            }
            Page::Logs => {
                self.max_scroll[pi] = 0.0;
                let mut y = content_top + self.s(8);
                let btn_h = self.s(40);
                let btns = [
                    (VID_LOG_COPY, "Copy All Logs"),
                    (VID_LOG_EXPORT, "Export to File…"),
                    (VID_LOG_DIR, "Open Log Folder"),
                    (VID_LOG_CLEAR, "Clear View"),
                ];
                for (id, lbl) in btns {
                    let rc = RECT { left: dr.left + cp, top: y, right: dr.right - cp, bottom: y + btn_h };
                    let fg = if id == VID_LOG_CLEAR { rgb(0xA8, 0x34, 0x34) } else { COL_TEXT };
                    self.paint_glass_button(hdc, id, rc, lbl, self.fonts.body_bold, fg, RGB_WHITE, 0.64, op);
                    self.hits.push(HitZone { id, rc });
                    y += btn_h + self.s(10);
                }
                let path_txt = format!("File:\n{}", logger::current_log_path().display());
                draw_rect_text(
                    hdc,
                    &path_txt,
                    RECT { left: dr.left + cp, top: y + self.s(10), right: dr.right - cp, bottom: content_bot.min(y + self.s(90)) },
                    self.fonts.small,
                    COL_TEXT_MUTED,
                    (DT_LEFT | DT_WORDBREAK).0,
                );
            }
        }
        let _ = content_h;
    }

    fn hit_test(&self, x: i32, y: i32) -> i32 {
        // Iterate backwards so overlaid drawer buttons win over background elements
        for hz in self.hits.iter().rev() {
            if pt_in_rect(hz.rc, x, y) {
                return hz.id;
            }
        }
        -1
    }
}

// ---------------------------------------------------------------- background workers

fn post_event(hwnd: HWND, ev: UiEvent) {
    if let Some(tx) = EVENT_TX.get() {
        let _ = tx.send(ev);
    }
    unsafe { let _ = PostMessageW(hwnd, WM_APP_UPDATE, WPARAM(0), LPARAM(0)); }
}

fn begin_busy(label: &str, total: usize) -> Option<usize> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        let log_t = APP.with(|cell| cell.try_borrow().ok().and_then(|g| g.as_ref().map(|a| a.log_target())));
        if let Some(t) = log_t {
            let (ts, lvl) = unsafe { append_log_detached(t, "已有任务正在运行，请等待完成后再操作。") };
            APP.with(|cell| {
                if let Ok(mut g) = cell.try_borrow_mut() {
                    if let Some(a) = g.as_mut() {
                        a.last_log_ts = ts;
                        a.last_log_text = "已有任务正在运行，请等待完成后再操作。".to_string();
                        a.last_log_level = lvl;
                    }
                }
            });
        }
        return None;
    }
    let hwnd_val = APP.with(|cell| {
        if let Ok(mut g) = cell.try_borrow_mut() {
            if let Some(app) = g.as_mut() {
                app.running = true;
                app.job_total = total;
                app.job_done = 0;
                app.job_label = label.to_string();
                app.pulse_phase = 0.0;
                app.start_timer();
                unsafe { let _ = InvalidateRect(app.hwnd, None, false); }
                return Some(app.hwnd.0 as usize);
            }
        }
        None
    });
    if hwnd_val.is_none() {
        RUNNING.store(false, Ordering::SeqCst);
    }
    hwnd_val
}

fn start_opt_job(steps: Vec<usize>, nvidia_app: bool) {
    let Some(hwnd_val) = begin_busy("Running optimization…", steps.len()) else { return; };
    APP.with(|cell| {
        if let Ok(mut g) = cell.try_borrow_mut() {
            if let Some(app) = g.as_mut() {
                for &idx in &steps {
                    app.states[idx] = StepState::Queued;
                }
            }
        }
    });
    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_val as *mut _);
        for idx in steps {
            post_event(hwnd, UiEvent::StepStart(idx));
            let outcome = tasks::run_step(idx, nvidia_app, &|msg| post_event(hwnd, UiEvent::Log(msg)));
            post_event(hwnd, UiEvent::StepDone { step_idx: idx, outcome });
        }
        post_event(hwnd, UiEvent::JobDone);
        RUNNING.store(false, Ordering::SeqCst);
    });
}

fn start_tool_job<F>(label: &str, work: F)
where
    F: FnOnce(&dyn Fn(String), HWND) + Send + 'static,
{
    let Some(hwnd_val) = begin_busy(label, 1) else { return; };
    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_val as *mut _);
        let log = |msg: String| post_event(hwnd, UiEvent::Log(msg));
        work(&log, hwnd);
        post_event(hwnd, UiEvent::ToolDone(String::new()));
        RUNNING.store(false, Ordering::SeqCst);
    });
}

fn start_apps_job(indices: Vec<usize>, silent: bool) {
    let total = indices.len();
    let Some(hwnd_val) = begin_busy(&format!("Installing {total} apps…"), total) else { return; };
    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_val as *mut _);
        let log = |msg: String| post_event(hwnd, UiEvent::Log(msg));
        for (pos, idx) in indices.into_iter().enumerate() {
            post_event(hwnd, UiEvent::AppProgress { done: pos, total });
            apps::download_and_install(idx, silent, &log);
        }
        post_event(hwnd, UiEvent::AppProgress { done: total, total });
        let mut installed = [false; APP_COUNT];
        for i in 0..APP_COUNT {
            installed[i] = apps::is_app_installed(i);
        }
        post_event(hwnd, UiEvent::AppsInstalled(installed));
        post_event(hwnd, UiEvent::ToolDone("所选软件下载安装任务已结束。".into()));
        RUNNING.store(false, Ordering::SeqCst);
    });
}

// ---------------------------------------------------------------- command dispatch

unsafe fn dispatch_action(hwnd: HWND, id: i32) {
    enum Action {
        None,
        Opt(Vec<usize>, bool),
        BsodScan,
        RecMigrate(String, bool, bool),
        RecRefresh,
        NpiDownload,
        NpiApply(String, OverlayMode),
        NpiScan,
        AppsBatch(Vec<usize>, bool),
        BrowseRec,
        BrowseExe,
        ExportLog,
        CopyLog,
        OpenLogDir,
        ClearLog,
        OpenMinidump,
        OpenNpiGui,
        OpenAppSite(usize),
    }

    let ctx = APP.with(|cell| {
        cell.try_borrow().ok().and_then(|g| {
            g.as_ref().map(|a| (a.log_target(), a.page, a.edit_rec_target, a.edit_npi_exe))
        })
    });
    let Some((log_t, cur_page, edit_rec, edit_npi)) = ctx else { return; };

    let push_log = |msg: &str| {
        let (ts, lvl) = append_log_detached(log_t, msg);
        APP.with(|cell| {
            if let Ok(mut g) = cell.try_borrow_mut() {
                if let Some(a) = g.as_mut() {
                    a.last_log_ts = ts;
                    a.last_log_text = msg.to_string();
                    a.last_log_level = lvl;
                }
            }
        });
    };

    let mut act = Action::None;
    match id {
        VID_WIN_MIN => { let _ = ShowWindow(hwnd, SW_MINIMIZE); }
        VID_WIN_CLOSE => { let _ = DestroyWindow(hwnd); }
        ID_NAV_OPT => APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.switch_page(Page::Optimize); } } }),
        ID_NAV_APPS => APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.switch_page(Page::Apps); } } }),
        ID_NAV_TOOLS => APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.switch_page(Page::Tools); } } }),
        ID_NAV_LOGS => APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.switch_page(Page::Logs); } } }),
        ID_SETTINGS_TOGGLE => APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.toggle_settings(); } } }),
        VID_SETTINGS_CLOSE | VID_SETTINGS_BACKDROP => APP.with(|c| {
            if let Ok(mut g) = c.try_borrow_mut() {
                if let Some(a) = g.as_mut() {
                    if a.settings_open { a.toggle_settings(); }
                }
            }
        }),
        VID_HERO_START => {
            if RUNNING.load(Ordering::SeqCst) {
                return;
            }
            match cur_page {
                Page::Optimize => {
                    let (steps, nv) = APP.with(|c| {
                        c.try_borrow().ok().and_then(|g| g.as_ref().map(|a| {
                            ((0..STEP_COUNT).filter(|&i| a.step_checked[i]).collect::<Vec<_>>(), a.nvidia_checked)
                        })).unwrap_or_default()
                    });
                    if steps.is_empty() {
                        push_log("请先在右上角设置中开启至少 1 项优化。");
                    } else {
                        act = Action::Opt(steps, nv);
                    }
                }
                Page::Apps => {
                    let (idxs, silent) = APP.with(|c| {
                        c.try_borrow().ok().and_then(|g| g.as_ref().map(|a| {
                            ((0..APP_COUNT).filter(|&i| a.app_checked[i]).collect::<Vec<_>>(), a.app_silent_checked)
                        })).unwrap_or_default()
                    });
                    if idxs.is_empty() {
                        push_log("请先在右上角设置中开启至少 1 款软件。");
                    } else {
                        act = Action::AppsBatch(idxs, silent);
                    }
                }
                Page::Tools => act = Action::BsodScan,
                Page::Logs => act = Action::ExportLog,
            }
        }
        VID_OPT_ALL => APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.step_checked = [true; STEP_COUNT]; a.start_timer(); } } }),
        VID_OPT_NONE => APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.step_checked = [false; STEP_COUNT]; a.start_timer(); } } }),
        VID_OPT_SYS => APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { for i in 0..STEP_COUNT { a.step_checked[i] = i < 8; } a.start_timer(); } } }),
        VID_OPT_NVIDIA_APP => APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.nvidia_checked = !a.nvidia_checked; a.start_timer(); } } }),
        x if (VID_OPT_TOGGLE_BASE..VID_OPT_TOGGLE_BASE + STEP_COUNT as i32).contains(&x) => {
            let idx = (x - VID_OPT_TOGGLE_BASE) as usize;
            APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.step_checked[idx] = !a.step_checked[idx]; a.start_timer(); } } });
        }
        x if (VID_OPT_RUN_BASE..VID_OPT_RUN_BASE + STEP_COUNT as i32).contains(&x) => {
            let idx = (x - VID_OPT_RUN_BASE) as usize;
            let nv = APP.with(|c| c.try_borrow().ok().and_then(|g| g.as_ref().map(|a| a.nvidia_checked)).unwrap_or(true));
            act = Action::Opt(vec![idx], nv);
        }
        VID_APP_ALL => APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.app_checked = [true; APP_COUNT]; a.start_timer(); } } }),
        VID_APP_NONE => APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.app_checked = [false; APP_COUNT]; a.start_timer(); } } }),
        VID_APP_SILENT => APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.app_silent_checked = !a.app_silent_checked; a.start_timer(); } } }),
        x if (VID_APP_TOGGLE_BASE..VID_APP_TOGGLE_BASE + APP_COUNT as i32).contains(&x) => {
            let idx = (x - VID_APP_TOGGLE_BASE) as usize;
            APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.app_checked[idx] = !a.app_checked[idx]; a.start_timer(); } } });
        }
        x if (VID_APP_INSTALL_BASE..VID_APP_INSTALL_BASE + APP_COUNT as i32).contains(&x) => {
            let idx = (x - VID_APP_INSTALL_BASE) as usize;
            let silent = APP.with(|c| c.try_borrow().ok().and_then(|g| g.as_ref().map(|a| a.app_silent_checked)).unwrap_or(false));
            act = Action::AppsBatch(vec![idx], silent);
        }
        x if (VID_APP_SITE_BASE..VID_APP_SITE_BASE + APP_COUNT as i32).contains(&x) => {
            act = Action::OpenAppSite((x - VID_APP_SITE_BASE) as usize);
        }
        VID_TOOL_BSOD_SCAN => act = Action::BsodScan,
        VID_TOOL_BSOD_OPEN => act = Action::OpenMinidump,
        VID_TOOL_REC_BROWSE => act = Action::BrowseRec,
        VID_TOOL_REC_REFRESH => act = Action::RecRefresh,
        VID_TOOL_REC_MOVE => APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.rec_move_checked = !a.rec_move_checked; a.start_timer(); } } }),
        VID_TOOL_REC_TEMP => APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.rec_temp_checked = !a.rec_temp_checked; a.start_timer(); } } }),
        VID_TOOL_REC_APPLY => {
            let (mv, tmp) = APP.with(|c| c.try_borrow().ok().and_then(|g| g.as_ref().map(|a| (a.rec_move_checked, a.rec_temp_checked))).unwrap_or((true, true)));
            act = Action::RecMigrate(get_text(edit_rec), mv, tmp);
        }
        VID_TOOL_NPI_DL => act = Action::NpiDownload,
        VID_TOOL_NPI_OPEN => act = Action::OpenNpiGui,
        VID_TOOL_NPI_BROWSE => act = Action::BrowseExe,
        VID_TOOL_NPI_SCAN => act = Action::NpiScan,
        VID_TOOL_NPI_DISABLE => act = Action::NpiApply(get_text(edit_npi), OverlayMode::Disable),
        VID_TOOL_NPI_WHITELIST => act = Action::NpiApply(get_text(edit_npi), OverlayMode::Whitelist),
        VID_TOOL_NPI_DEFAULT => act = Action::NpiApply(get_text(edit_npi), OverlayMode::Default),
        VID_LOG_COPY => act = Action::CopyLog,
        VID_LOG_EXPORT => act = Action::ExportLog,
        VID_LOG_DIR => act = Action::OpenLogDir,
        VID_LOG_CLEAR => act = Action::ClearLog,
        _ => {}
    }

    match act {
        Action::None => {}
        Action::CopyLog => {
            let t = logger::full_export_text();
            if copy_to_clipboard(hwnd, &t) {
                push_log(&format!("✔ 已复制完整诊断日志到剪贴板（{} 字节）。", t.len()));
            } else {
                push_log("✘ 复制日志失败：无法打开剪贴板。");
            }
        }
        Action::ExportLog => {
            let default_name = logger::default_export_filename();
            if let Some(dest) = pick_save_log_file(hwnd, &default_name) {
                match logger::export_to_file(std::path::Path::new(&dest)) {
                    Ok(bytes) => push_log(&format!("✔ 完整诊断日志已导出: {dest} ({bytes} 字节)")),
                    Err(e) => push_log(&format!("✘ 导出日志失败: {e}")),
                }
            }
        }
        Action::OpenLogDir => {
            let dir = logger::current_logs_dir();
            let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
            push_log(&format!("已打开日志目录: {}", dir.display()));
        }
        Action::ClearLog => {
            let (ts, lvl) = clear_log_detached(log_t);
            APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.last_log_ts = ts; a.last_log_text = "界面日志已清空。".into(); a.last_log_level = lvl; } } });
        }
        Action::OpenMinidump => {
            let msgs = RefCell::new(Vec::new());
            tools::open_minidump_folder(&|m| msgs.borrow_mut().push(m));
            for m in msgs.into_inner() { push_log(&m); }
        }
        Action::OpenNpiGui => {
            let msgs = RefCell::new(Vec::new());
            tools::launch_npi_gui(&|m| msgs.borrow_mut().push(m));
            for m in msgs.into_inner() { push_log(&m); }
        }
        Action::OpenAppSite(idx) => {
            let msgs = RefCell::new(Vec::new());
            apps::open_official_page(idx, &|m| msgs.borrow_mut().push(m));
            for m in msgs.into_inner() { push_log(&m); }
        }
        Action::Opt(steps, nv) => start_opt_job(steps, nv),
        Action::BsodScan => start_tool_job("Analyzing BSOD dumps…", |log, h| {
            let summary = tools::run_bsod_analysis(log);
            post_event(h, UiEvent::BsodStatus(summary));
        }),
        Action::RecRefresh => start_tool_job("Refreshing recording path…", |log, h| {
            let p = tools::get_nvidia_recording_path();
            log(format!("当前 NVIDIA App 录制路径: {p}"));
            post_event(h, UiEvent::RecPath(p));
        }),
        Action::RecMigrate(target, mv, tmp) => start_tool_job("Migrating recording path…", move |log, h| {
            tools::migrate_nvidia_recording_path(&target, mv, tmp, log);
            let p = tools::get_nvidia_recording_path();
            post_event(h, UiEvent::RecPath(p));
        }),
        Action::NpiDownload => start_tool_job("Preparing NPI…", |log, h| {
            let _ = tools::ensure_npi_downloaded(log);
            post_event(h, UiEvent::NpiChanged);
        }),
        Action::NpiApply(exe, mode) => start_tool_job("Updating overlay rule…", move |log, h| {
            tools::apply_overlay_rule(&exe, mode, log);
            post_event(h, UiEvent::NpiChanged);
        }),
        Action::NpiScan => start_tool_job("Scanning running apps…", |log, _| {
            let list = tools::scan_running_apps();
            if list.is_empty() {
                log("未扫描到带窗口的第三方程序。".into());
            } else {
                log(format!("发现 {} 个运行中的程序: {}", list.len(), list.join("、")));
            }
        }),
        Action::AppsBatch(idxs, silent) => start_apps_job(idxs, silent),
        Action::BrowseRec => {
            if let Some(dir) = pick_folder(hwnd, "选择 NVIDIA App 视频录制目标文件夹") {
                set_text(edit_rec, &dir);
            }
        }
        Action::BrowseExe => {
            if let Some(exe) = pick_exe_file(hwnd, "选择要开关 NVIDIA 覆盖层的程序 (.exe)") {
                set_text(edit_npi, &exe);
            }
        }
    }
    let _ = InvalidateRect(hwnd, None, false);
}

// ---------------------------------------------------------------- window procedure

unsafe fn update_rounded_region(hwnd: HWND, cw: i32, ch: i32, dpi: u32) {
    let rad = sc(WIN_CORNER_R * 2, dpi);
    let rgn = CreateRoundRectRgn(0, 0, cw + 1, ch + 1, rad, rad);
    let _ = SetWindowRgn(hwnd, rgn, true);
}

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                let pref = DWMWCP_ROUND;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &pref as *const _ as *const _,
                    std::mem::size_of_val(&pref) as u32,
                );
                let app_icon = create_app_window_icon();
                if !app_icon.is_invalid() {
                    SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(app_icon.0 as isize));
                    SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_SMALL as usize), LPARAM(app_icon.0 as isize));
                }

                let dpi = {
                    let d = GetDpiForWindow(hwnd);
                    if d == 0 { 96 } else { d }
                };
                let fonts = Fonts::create(dpi);
                let brushes = Brushes::create();
                let app_icons = create_app_icon_bitmaps();
                let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
                let rich_ok = LoadLibraryW(w!("Msftedit.dll")).is_ok();

                let edit_rec_target = create_control(w!("EDIT"), "", WINDOW_STYLE(ES_AUTOHSCROLL as u32) | WS_TABSTOP, hwnd, ID_REC_EDIT, instance, fonts.small);
                let rec_ph = wide("D:\\Videos\\NVIDIA");
                SendMessageW(edit_rec_target, 0x1501, WPARAM(1), LPARAM(rec_ph.as_ptr() as isize));

                let edit_npi_exe = create_control(w!("EDIT"), "", WINDOW_STYLE(ES_AUTOHSCROLL as u32) | WS_TABSTOP, hwnd, ID_NPI_EXE_EDIT, instance, fonts.small);
                let npi_ph = wide("cs2.exe");
                SendMessageW(edit_npi_exe, 0x1501, WPARAM(1), LPARAM(npi_ph.as_ptr() as isize));

                let list_npi_rules = create_control(w!("LISTBOX"), "", WINDOW_STYLE(LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32) | WS_VSCROLL | WS_TABSTOP, hwnd, ID_NPI_LIST, instance, fonts.small);

                let log_class = if rich_ok { w!("RICHEDIT50W") } else { w!("EDIT") };
                let log = create_control(log_class, "", WINDOW_STYLE(ES_MULTILINE as u32 | ES_READONLY as u32 | ES_AUTOVSCROLL as u32) | WS_VSCROLL, hwnd, ID_LOG, instance, fonts.log);
                if rich_ok {
                    SendMessageW(log, EM_SETBKGNDCOLOR, WPARAM(0), LPARAM(COL_LOG_BG.0 as isize));
                    SendMessageW(log, EM_EXLIMITTEXT, WPARAM(0), LPARAM(0));
                } else {
                    SendMessageW(log, EM_SETLIMITTEXT, WPARAM(0), LPARAM(0));
                }

                let mut cr = RECT::default();
                let _ = GetClientRect(hwnd, &mut cr);
                let cw = (cr.right - cr.left).max(sc(BASE_CLIENT_W, dpi));
                let ch = (cr.bottom - cr.top).max(sc(BASE_CLIENT_H, dpi));
                update_rounded_region(hwnd, cw, ch, dpi);

                let mut state = AppState {
                    hwnd,
                    app_icon,
                    dpi,
                    rich_edit: rich_ok,
                    client_w: cw,
                    client_h: ch,
                    fonts,
                    brushes,
                    surface: GlassSurface::default(),
                    app_icons,
                    page: Page::Optimize,
                    page_anim: 1.0,
                    nav_ind_pos: 0.0,
                    settings_open: false,
                    settings_anim: 0.0,
                    gear_angle: 0.0,
                    pulse_phase: 0.0,
                    scroll_y: [0.0; 4],
                    scroll_target: [0.0; 4],
                    max_scroll: [0.0; 4],
                    hovered_id: -1,
                    pressed_id: -1,
                    tracking_mouse: false,
                    btn_anims: HashMap::new(),
                    step_toggle_anim: [1.0; STEP_COUNT],
                    nvidia_toggle_anim: 1.0,
                    app_toggle_anim: [1.0; APP_COUNT],
                    silent_toggle_anim: 0.0,
                    rec_move_anim: 1.0,
                    rec_temp_anim: 1.0,
                    hits: Vec::with_capacity(64),
                    timer_active: false,
                    edit_rec_target,
                    edit_npi_exe,
                    list_npi_rules,
                    log,
                    step_checked: [true; STEP_COUNT],
                    nvidia_checked: true,
                    states: [StepState::Idle; STEP_COUNT],
                    bsod_status: tools::bsod_quick_status(),
                    rec_current_path: "Loading…".into(),
                    rec_move_checked: true,
                    rec_temp_checked: true,
                    npi_ready: tools::find_npi_exe().is_some() || tools::has_embedded_npi(),
                    npi_rules: Vec::new(),
                    app_checked: [true; APP_COUNT],
                    app_installed: [false; APP_COUNT],
                    app_silent_checked: false,
                    last_log_ts: String::new(),
                    last_log_text: "Ready.".into(),
                    last_log_level: Level::Info,
                    running: false,
                    job_total: 0,
                    job_done: 0,
                    job_label: String::new(),
                    current_step: None,
                };
                state.reload_npi_rules();
                state.append_log("就绪。点击 Start 开始执行；右上角设置图标可调整启用项。");
                state.append_log(&format!("日志路径: {}", logger::current_log_path().display()));
                state.sync_native_children();

                APP.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        *g = Some(state);
                    }
                });
                logger::write_trace(Level::Info, "Liquid Glass UI WM_CREATE 完成，启动后台环境探测线程");

                let hwnd_val = hwnd.0 as usize;
                std::thread::spawn(move || {
                    let h = HWND(hwnd_val as *mut _);
                    let snap = logger::collect_system_snapshot(tasks::ps);
                    for line in snap {
                        logger::write_trace(Level::Info, &line);
                    }
                    let rec = tools::get_nvidia_recording_path();
                    post_event(h, UiEvent::RecPath(rec));
                    let mut installed = [false; APP_COUNT];
                    for i in 0..APP_COUNT {
                        installed[i] = apps::is_app_installed(i);
                    }
                    post_event(h, UiEvent::AppsInstalled(installed));
                });

                LRESULT(0)
            }
            WM_NCHITTEST => {
                let mut pt = POINT {
                    x: (lparam.0 & 0xffff) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xffff) as i16 as i32,
                };
                let _ = ScreenToClient(hwnd, &mut pt);
                let is_caption = APP.with(|cell| {
                    let Ok(g) = cell.try_borrow() else { return false; };
                    let Some(a) = g.as_ref() else { return false; };
                    if a.hit_test(pt.x, pt.y) != -1 {
                        return false;
                    }
                    let sb = a.sidebar_rect();
                    let top_bar_h = a.s(54);
                    // Allow dragging from top header band or blank sidebar space
                    (pt.y >= 0 && pt.y < top_bar_h) || (pt.x >= sb.left && pt.x <= sb.right && pt.y < sb.top + a.s(80))
                });
                if is_caption { LRESULT(HTCAPTION as isize) } else { LRESULT(HTCLIENT as isize) }
            }
            WM_SIZE => {
                let cw = (lparam.0 & 0xffff) as i16 as i32;
                let ch = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                if cw > 0 && ch > 0 {
                    let dpi = APP.with(|cell| {
                        if let Ok(mut g) = cell.try_borrow_mut() {
                            if let Some(a) = g.as_mut() {
                                a.client_w = cw;
                                a.client_h = ch;
                                a.sync_native_children();
                                return a.dpi;
                            }
                        }
                        96
                    });
                    update_rounded_region(hwnd, cw, ch, dpi);
                    let _ = InvalidateRect(hwnd, None, false);
                }
                LRESULT(0)
            }
            WM_GETMINMAXINFO => {
                let mmi = lparam.0 as *mut MINMAXINFO;
                if !mmi.is_null() {
                    let d = { let v = GetDpiForWindow(hwnd); if v == 0 { 96 } else { v } };
                    (*mmi).ptMinTrackSize = POINT { x: sc(MIN_CLIENT_W, d), y: sc(MIN_CLIENT_H, d) };
                }
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let new_dpi = (wparam.0 & 0xffff) as u32;
                let suggested = lparam.0 as *const RECT;
                let new_fonts = Fonts::create(new_dpi);
                let old_fonts = APP.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(a) = g.as_mut() {
                            a.dpi = new_dpi;
                            let prev = a.fonts;
                            a.fonts = new_fonts;
                            set_font(a.edit_rec_target, new_fonts.small);
                            set_font(a.edit_npi_exe, new_fonts.small);
                            set_font(a.list_npi_rules, new_fonts.small);
                            set_font(a.log, new_fonts.log);
                            return Some(prev);
                        }
                    }
                    None
                });
                if let Some(mut f) = old_fonts {
                    f.destroy();
                } else {
                    let mut f = new_fonts;
                    f.destroy();
                }
                if !suggested.is_null() {
                    let r = *suggested;
                    let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                }
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                APP.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(a) = g.as_mut() {
                            a.paint(hdc);
                        }
                    }
                });
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let (need_track, hit) = APP.with(|cell| {
                    let mut nt = false;
                    let mut h = -1;
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(a) = g.as_mut() {
                            if !a.tracking_mouse {
                                a.tracking_mouse = true;
                                nt = true;
                            }
                            h = a.hit_test(x, y);
                            if h != a.hovered_id {
                                a.hovered_id = h;
                                a.start_timer();
                                let _ = InvalidateRect(hwnd, None, false);
                            }
                        }
                    }
                    (nt, h)
                });
                if need_track {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                }
                if hit != -1 && hit != VID_SETTINGS_BACKDROP {
                    if let Ok(c) = LoadCursorW(None, IDC_HAND) { SetCursor(c); }
                } else if let Ok(c) = LoadCursorW(None, IDC_ARROW) {
                    SetCursor(c);
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                APP.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(a) = g.as_mut() {
                            a.tracking_mouse = false;
                            if a.hovered_id != -1 {
                                a.hovered_id = -1;
                                a.start_timer();
                            }
                        }
                    }
                });
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let hit = APP.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(a) = g.as_mut() {
                            let h = a.hit_test(x, y);
                            a.pressed_id = h;
                            if h != -1 {
                                a.start_timer();
                                let _ = InvalidateRect(hwnd, None, false);
                            }
                            return h;
                        }
                    }
                    -1
                });
                if hit != -1 {
                    SetCapture(hwnd);
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let fire_id = APP.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(a) = g.as_mut() {
                            let p = a.pressed_id;
                            a.pressed_id = -1;
                            if p != -1 {
                                a.start_timer();
                                let h = a.hit_test(x, y);
                                if h == p {
                                    return h;
                                }
                            }
                        }
                    }
                    -1
                });
                let _ = ReleaseCapture();
                if fire_id != -1 {
                    dispatch_action(hwnd, fire_id);
                }
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xffff) as u16 as i16 as f32;
                APP.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(a) = g.as_mut() {
                            if a.settings_open && a.max_scroll[a.page.index()] > 0.0 {
                                let pi = a.page.index();
                                a.scroll_target[pi] = (a.scroll_target[pi] - delta * 0.45).clamp(0.0, a.max_scroll[pi]);
                                a.start_timer();
                            }
                        }
                    }
                });
                LRESULT(0)
            }
            WM_TIMER => {
                if wparam.0 == TIMER_ANIM_ID {
                    let dirty = APP.with(|cell| {
                        cell.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(|a| a.tick_animations())).unwrap_or(false)
                    });
                    if dirty {
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
                LRESULT(0)
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let hdc = HDC(wparam.0 as *mut _);
                let ctrl = HWND(lparam.0 as *mut _);
                let ret = APP.with(|cell| {
                    let g = cell.try_borrow().ok()?;
                    let a = g.as_ref()?;
                    if ctrl == a.log {
                        SetTextColor(hdc, COL_LOG_TEXT);
                        SetBkColor(hdc, COL_LOG_BG);
                        SetBkMode(hdc, OPAQUE);
                        return Some(LRESULT(a.brushes.log_bg.0 as isize));
                    }
                    SetTextColor(hdc, COL_TEXT);
                    SetBkColor(hdc, COL_INPUT_BG);
                    SetBkMode(hdc, OPAQUE);
                    Some(LRESULT(a.brushes.input_bg.0 as isize))
                });
                ret.unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xffff) as i32;
                let code = ((wparam.0 >> 16) & 0xffff) as u32;
                if id == ID_NPI_LIST && code == LBN_SELCHANGE {
                    let info = APP.with(|c| c.try_borrow().ok().and_then(|g| g.as_ref().map(|a| (a.list_npi_rules, a.edit_npi_exe, a.npi_rules.clone()))));
                    if let Some((lh, eh, rules)) = info {
                        let idx = SendMessageW(lh, LB_GETCURSEL, WPARAM(0), LPARAM(0)).0;
                        if idx >= 0 {
                            if let Some((exe, _)) = rules.get(idx as usize) {
                                set_text(eh, exe);
                            }
                        }
                    }
                    return LRESULT(0);
                }
                // External WM_COMMAND support for scripts/ui-smoke.ps1
                if id == ID_NAV_OPT || id == ID_NAV_TOOLS || id == ID_NAV_APPS || id == ID_NAV_LOGS || id == ID_SETTINGS_TOGGLE {
                    dispatch_action(hwnd, id);
                    return LRESULT(0);
                }
                LRESULT(0)
            }
            WM_APP_UPDATE => {
                let mut events = Vec::new();
                if let Some(rx) = EVENT_RX.get() {
                    if let Ok(rx) = rx.try_lock() {
                        while let Ok(ev) = rx.try_recv() {
                            events.push(ev);
                        }
                    }
                }
                if events.is_empty() {
                    return LRESULT(0);
                }
                let mut pending_logs = Vec::new();
                let mut reload_npi = false;
                let (log_target, npi_lr) = APP.with(|cell| {
                    let mut lt = None;
                    let mut nr = None;
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(a) = g.as_mut() {
                            for ev in events {
                                match ev {
                                    UiEvent::Log(l) => pending_logs.push(l),
                                    UiEvent::StepStart(idx) => {
                                        a.current_step = Some(idx);
                                        a.states[idx] = StepState::Running;
                                        a.job_label = format!("Step {} / {STEP_COUNT}", idx + 1);
                                        a.start_timer();
                                    }
                                    UiEvent::StepDone { step_idx, outcome } => {
                                        a.states[step_idx] = StepState::Done(outcome);
                                        a.job_done += 1;
                                    }
                                    UiEvent::JobDone => {
                                        a.running = false;
                                        a.current_step = None;
                                        a.job_label.clear();
                                        let (ok, skip, issue) = a.summary_counts();
                                        pending_logs.push(format!("全部完成：成功 {ok}，跳过 {skip}，异常/提示 {issue}。"));
                                    }
                                    UiEvent::BsodStatus(s) => a.bsod_status = s,
                                    UiEvent::RecPath(p) => a.rec_current_path = p,
                                    UiEvent::NpiChanged => {
                                        a.npi_ready = tools::find_npi_exe().is_some() || tools::has_embedded_npi();
                                        reload_npi = true;
                                    }
                                    UiEvent::AppsInstalled(arr) => a.app_installed = arr,
                                    UiEvent::AppProgress { done, total } => {
                                        a.job_done = done;
                                        a.job_total = total;
                                        a.job_label = format!("Installing {}/{}", (done + 1).min(total), total);
                                        a.start_timer();
                                    }
                                    UiEvent::ToolDone(msg) => {
                                        a.running = false;
                                        a.job_done = a.job_total;
                                        a.job_label.clear();
                                        if !msg.is_empty() {
                                            pending_logs.push(msg);
                                        }
                                    }
                                }
                            }
                            if reload_npi {
                                a.npi_rules = tools::load_overlay_rules();
                                nr = Some((a.list_npi_rules, a.npi_rules.clone()));
                            }
                            if !pending_logs.is_empty() {
                                lt = Some(a.log_target());
                            }
                        }
                    }
                    (lt, nr)
                });
                if let Some((lh, rules)) = npi_lr {
                    reload_npi_rules_detached(lh, &rules);
                }
                if let Some(t) = log_target {
                    let mut last_meta = None;
                    for line in pending_logs {
                        let (ts, lvl) = append_log_detached(t, &line);
                        last_meta = Some((ts, line, lvl));
                    }
                    if let Some((ts, text, lvl)) = last_meta {
                        APP.with(|c| { if let Ok(mut g) = c.try_borrow_mut() { if let Some(a) = g.as_mut() { a.last_log_ts = ts; a.last_log_text = text; a.last_log_level = lvl; } } });
                    }
                }
                let _ = InvalidateRect(hwnd, None, false);
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = KillTimer(hwnd, TIMER_ANIM_ID);
                APP.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(mut a) = g.take() {
                            a.fonts.destroy();
                            a.brushes.destroy();
                            a.surface.destroy();
                            if !a.app_icon.is_invalid() {
                                let _ = DestroyIcon(a.app_icon);
                                a.app_icon = HICON::default();
                            }
                            for hbmp in &mut a.app_icons {
                                if !hbmp.is_invalid() {
                                    let _ = DeleteObject(*hbmp);
                                    *hbmp = HBITMAP::default();
                                }
                            }
                        }
                    }
                });
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

pub fn run() {
    let (tx, rx) = channel::<UiEvent>();
    let _ = EVENT_TX.set(tx);
    let _ = EVENT_RX.set(Mutex::new(rx));

    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);

        let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class_name = w!("RustOptimizerGlassWnd");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH::default(),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let sys_dpi = {
            let d = GetDpiForSystem();
            if d == 0 { 96 } else { d }
        };
        // Frameless rounded popup window with minimize & taskbar support
        let style = WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU | WS_CLIPCHILDREN;
        let win_w = sc(BASE_CLIENT_W, sys_dpi);
        let win_h = sc(BASE_CLIENT_H, sys_dpi);

        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let (x, y, fw, fh) = if GetMonitorInfoW(mon, &mut mi).as_bool() {
            let wa = mi.rcWork;
            let fw = win_w.min(wa.right - wa.left);
            let fh = win_h.min(wa.bottom - wa.top);
            (wa.left + ((wa.right - wa.left) - fw) / 2, wa.top + ((wa.bottom - wa.top) - fh) / 2, fw, fh)
        } else {
            (CW_USEDEFAULT, CW_USEDEFAULT, win_w, win_h)
        };

        let title = wide(&format!("Windows 一键优化 v{APP_VERSION}"));
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            PCWSTR(title.as_ptr()),
            style,
            x,
            y,
            fw,
            fh,
            HWND::default(),
            HMENU::default(),
            instance,
            None,
        )
        .unwrap_or_default();

        if hwnd.0.is_null() {
            logger::write_trace(Level::Err, "CreateWindowExW 返回空句柄，无法启动界面");
            return;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
