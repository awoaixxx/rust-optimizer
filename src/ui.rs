//! Modern 3-page native Win32 UI for rust-optimizer.
//!
//! Pages:
//!   0. 系统优化 — existing 13 Windows optimization steps (4 grouped cards)
//!   1. 实用工具 — BSOD analyzer, NVIDIA App recording path migration,
//!                 and per-app NVIDIA Overlay toggle via nvidiaProfileInspector
//!   2. 软件安装 — Official download & install grid for 14 apps with crisp
//!                 embedded anti-aliased branded icons (AlphaBlend)

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWCP_ROUND, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
    DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::Graphics::Gdi::{
    AlphaBlend, BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection,
    CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteDC, DeleteObject,
    DrawTextW, EndPaint, FillRect, GetMonitorInfoW, InvalidateRect, LineTo, MonitorFromPoint,
    MoveToEx, Polygon, RoundRect, SelectClipRgn, SelectObject, SetBkColor, SetBkMode, SetTextColor,
    AC_SRC_ALPHA, AC_SRC_OVER, BACKGROUND_MODE, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    BLENDFUNCTION, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT,
    DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, HBITMAP, HBRUSH, HDC,
    HFONT, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, NULL_BRUSH, OPAQUE, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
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
    InitCommonControlsEx, DRAWITEMSTRUCT, EM_REPLACESEL, EM_SETLIMITTEXT, EM_SETRECT, EM_SETSEL,
    ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, ODS_DISABLED, ODS_SELECTED, WM_MOUSELEAVE,
};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, IsWindowEnabled, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    DefSubclassProc, FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog,
    SetWindowSubclass, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT,
    FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::apps::{self, APPS, APP_COUNT};
use crate::logger::{self, Level};
use crate::tasks::{self, StepOutcome, CATEGORY_TITLES, STEP_COUNT, STEP_META};
use crate::tools::{self, OverlayMode};

// ---------------------------------------------------------------- constants

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const ICON_SIZE: i32 = 48;

// Sidebar navigation IDs
const ID_NAV_OPT: i32 = 50;
const ID_NAV_TOOLS: i32 = 51;
const ID_NAV_APPS: i32 = 52;

// Page 0: Optimization
const ID_CHECK_BASE: i32 = 100;
const ID_EXEC_BASE: i32 = 200;
const ID_NVIDIA_APP: i32 = 300;
const ID_ONE_CLICK: i32 = 301;
const ID_LOG: i32 = 302;
const ID_SELECT_ALL: i32 = 303;
const ID_SELECT_NONE: i32 = 304;
const ID_SELECT_SYSTEM: i32 = 305;
const ID_LOG_COPY: i32 = 306;
const ID_LOG_CLEAR: i32 = 307;
const ID_LOG_EXPORT: i32 = 308;
const ID_LOG_DIR: i32 = 309;

// Page 1: Tools
const ID_BSOD_SCAN: i32 = 400;
const ID_BSOD_OPEN: i32 = 401;
const ID_REC_EDIT: i32 = 410;
const ID_REC_BROWSE: i32 = 411;
const ID_REC_MOVE: i32 = 412;
const ID_REC_TEMP: i32 = 413;
const ID_REC_APPLY: i32 = 414;
const ID_REC_REFRESH: i32 = 415;
const ID_NPI_DOWNLOAD: i32 = 420;
const ID_NPI_OPEN: i32 = 421;
const ID_NPI_EXE_EDIT: i32 = 422;
const ID_NPI_BROWSE: i32 = 423;
const ID_NPI_SCAN: i32 = 424;
const ID_NPI_DISABLE: i32 = 425;
const ID_NPI_WHITELIST: i32 = 426;
const ID_NPI_DEFAULT: i32 = 427;
const ID_NPI_LIST: i32 = 428;

// Page 2: Apps
const ID_APP_CHECK_BASE: i32 = 500;
const ID_APP_INSTALL_BASE: i32 = 520;
const ID_APP_SITE_BASE: i32 = 540;
const ID_APP_ALL: i32 = 570;
const ID_APP_NONE: i32 = 571;
const ID_APP_SILENT: i32 = 572;

const WM_APP_UPDATE: u32 = WM_APP + 1;
const TIMER_ANIM_ID: usize = 1;
const CF_UNICODETEXT_FMT: u32 = 13;

// Logical baseline (at 96 DPI) — fits comfortably on 1366x768
const BASE_CLIENT_W: i32 = 1140;
const BASE_CLIENT_H: i32 = 668;
const MIN_CLIENT_W: i32 = 980;
const MIN_CLIENT_H: i32 = 626;
const SIDEBAR_W: i32 = 148;
const HEADER_H: i32 = 56;

// ---------------------------------------------------------------- palette (Apple macOS HIG)

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

// Surfaces & labels
const COL_BG: COLORREF = rgb(0xF5, 0xF5, 0xF7);
const COL_SIDEBAR: COLORREF = rgb(0xEB, 0xEB, 0xEF);
const COL_SIDEBAR_DIV: COLORREF = rgb(0xDC, 0xDC, 0xE1);
const COL_SIDEBAR_HOVER: COLORREF = rgb(0xDF, 0xDF, 0xE5);
const COL_SURFACE: COLORREF = rgb(0xFF, 0xFF, 0xFF);
const COL_SURFACE_HDR: COLORREF = rgb(0xFA, 0xFA, 0xFC);
const COL_BORDER: COLORREF = rgb(0xE5, 0xE5, 0xEA);
const COL_DIVIDER: COLORREF = rgb(0xEC, 0xEC, 0xF0);
const COL_ROW_DIV: COLORREF = rgb(0xF0, 0xF0, 0xF4);
const COL_TEXT: COLORREF = rgb(0x1D, 0x1D, 0x1F);
const COL_TEXT_SUB: COLORREF = rgb(0x6E, 0x6E, 0x73);
const COL_TEXT_MUTED: COLORREF = rgb(0x8E, 0x8E, 0x93);

// Apple System Blue
const COL_ACCENT: COLORREF = rgb(0x00, 0x7A, 0xFF);
const COL_ACCENT_HOVER: COLORREF = rgb(0x00, 0x66, 0xD6);
const COL_ACCENT_PRESS: COLORREF = rgb(0x00, 0x51, 0xB3);
const COL_ACCENT_SOFT: COLORREF = rgb(0xE8, 0xF2, 0xFF);
const COL_ACCENT_DISABLED: COLORREF = rgb(0x99, 0xC8, 0xFF);
const COL_ACCENT_SHIMMER: COLORREF = rgb(0x64, 0xB5, 0xFF);
const COL_ACCENT_SHEEN: COLORREF = rgb(0x2E, 0x96, 0xFF);

// Standard macOS push buttons
const COL_BTN_BG: COLORREF = rgb(0xFF, 0xFF, 0xFF);
const COL_BTN_HOVER: COLORREF = rgb(0xF2, 0xF2, 0xF7);
const COL_BTN_PRESS: COLORREF = rgb(0xE5, 0xE5, 0xEA);
const COL_BTN_BORDER: COLORREF = rgb(0xD1, 0xD1, 0xD6);
const COL_BTN_BORDER_HOVER: COLORREF = rgb(0xB8, 0xB8, 0xBF);
const COL_BTN_DISABLED_TEXT: COLORREF = rgb(0xAE, 0xAE, 0xB2);

// Destructive (Apple System Red)
const COL_DANGER_BG: COLORREF = rgb(0xFD, 0xEC, 0xEC);
const COL_DANGER_HOVER: COLORREF = rgb(0xFA, 0xD6, 0xD6);
const COL_DANGER_FG: COLORREF = rgb(0xD7, 0x00, 0x15);
const COL_DANGER_BORDER: COLORREF = rgb(0xF5, 0xBF, 0xC4);

const COL_TRACK: COLORREF = rgb(0xE5, 0xE5, 0xEA);
const COL_GUIDE: COLORREF = rgb(0xD1, 0xD1, 0xD6);

// Semantic pills
const COL_IDLE_BG: COLORREF = rgb(0xF2, 0xF2, 0xF7);
const COL_IDLE_FG: COLORREF = rgb(0x63, 0x63, 0x66);
const COL_QUEUE_BG: COLORREF = rgb(0xEE, 0xF2, 0xF8);
const COL_QUEUE_FG: COLORREF = rgb(0x48, 0x48, 0x4A);
const COL_RUN_BG: COLORREF = rgb(0xE8, 0xF2, 0xFF);
const COL_RUN_FG: COLORREF = rgb(0x00, 0x66, 0xD6);
const COL_OK_BG: COLORREF = rgb(0xE8, 0xF8, 0xEE);
const COL_OK_FG: COLORREF = rgb(0x1B, 0x87, 0x3F);
const COL_OK_BORDER: COLORREF = rgb(0xBC, 0xE8, 0xC9);
const COL_DOT_GREEN: COLORREF = rgb(0x34, 0xC7, 0x59);
const COL_WARN_BG: COLORREF = rgb(0xFF, 0xF4, 0xE5);
const COL_WARN_FG: COLORREF = rgb(0xB2, 0x50, 0x00);
const COL_WARN_BORDER: COLORREF = rgb(0xF7, 0xD9, 0xA8);
const COL_FAIL_BG: COLORREF = rgb(0xFD, 0xEC, 0xEC);
const COL_FAIL_FG: COLORREF = rgb(0xD7, 0x00, 0x15);

// macOS Dark Terminal / Xcode console
const COL_LOG_BG: COLORREF = rgb(0x1C, 0x1C, 0x1E);
const COL_LOG_HDR: COLORREF = rgb(0x2C, 0x2C, 0x2E);
const COL_LOG_BORDER: COLORREF = rgb(0x3A, 0x3A, 0x3C);
const COL_LOG_BTN_BG: COLORREF = rgb(0x3A, 0x3A, 0x3C);
const COL_LOG_BTN_HOVER: COLORREF = rgb(0x48, 0x48, 0x4A);
const COL_LOG_BTN_PRESS: COLORREF = rgb(0x54, 0x54, 0x58);
const COL_LOG_BTN_BORDER: COLORREF = rgb(0x4E, 0x4E, 0x52);
const COL_LOG_TEXT: COLORREF = rgb(0xE5, 0xE5, 0xEA);
const COL_LOG_TIME: COLORREF = rgb(0x8E, 0x8E, 0x93);
const COL_LOG_BLUE: COLORREF = rgb(0x64, 0xD2, 0xFF);
const COL_LOG_GREEN: COLORREF = rgb(0x30, 0xD1, 0x58);
const COL_LOG_AMBER: COLORREF = rgb(0xFF, 0xD6, 0x0A);
const COL_LOG_RED: COLORREF = rgb(0xFF, 0x45, 0x3A);

// Classic macOS window control dots
const COL_TRAFFIC_RED: COLORREF = rgb(0xFF, 0x5F, 0x57);
const COL_TRAFFIC_YELLOW: COLORREF = rgb(0xFE, 0xBC, 0x2E);
const COL_TRAFFIC_GREEN: COLORREF = rgb(0x28, 0xC8, 0x40);
const COL_NVIDIA_GREEN: COLORREF = rgb(0x5A, 0xB8, 0x00);

// ---------------------------------------------------------------- events & state

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Optimize,
    Tools,
    Apps,
}

enum UiEvent {
    Log(String),
    StepStart(usize),
    StepDone {
        step_idx: usize,
        outcome: StepOutcome,
    },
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

static EVENT_TX: OnceLock<Sender<UiEvent>> = OnceLock::new();
static EVENT_RX: OnceLock<Mutex<Receiver<UiEvent>>> = OnceLock::new();
static RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy)]
struct Fonts {
    title: HFONT,
    section: HFONT,
    body: HFONT,
    body_bold: HFONT,
    small: HFONT,
    small_bold: HFONT,
    cta: HFONT,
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
        let mono = w!("Consolas");
        Self {
            title: mk(14.0, FW_SEMIBOLD.0 as i32, ui),
            section: mk(10.0, FW_SEMIBOLD.0 as i32, ui),
            body: mk(9.0, FW_NORMAL.0 as i32, ui),
            body_bold: mk(9.0, FW_SEMIBOLD.0 as i32, ui),
            small: mk(8.0, FW_NORMAL.0 as i32, ui),
            small_bold: mk(8.0, FW_SEMIBOLD.0 as i32, ui),
            cta: mk(9.5, FW_SEMIBOLD.0 as i32, ui),
            log: mk(8.5, FW_NORMAL.0 as i32, mono),
        }
    }

    unsafe fn destroy(&mut self) {
        for h in [
            &mut self.title,
            &mut self.section,
            &mut self.body,
            &mut self.body_bold,
            &mut self.small,
            &mut self.small_bold,
            &mut self.cta,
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
    bg: HBRUSH,
    sidebar: HBRUSH,
    surface: HBRUSH,
    accent_soft: HBRUSH,
    log_bg: HBRUSH,
    log_hdr: HBRUSH,
}

impl Brushes {
    unsafe fn create() -> Self {
        Self {
            bg: CreateSolidBrush(COL_BG),
            sidebar: CreateSolidBrush(COL_SIDEBAR),
            surface: CreateSolidBrush(COL_SURFACE),
            accent_soft: CreateSolidBrush(COL_ACCENT_SOFT),
            log_bg: CreateSolidBrush(COL_LOG_BG),
            log_hdr: CreateSolidBrush(COL_LOG_HDR),
        }
    }
    unsafe fn destroy(&mut self) {
        for b in [
            &mut self.bg,
            &mut self.sidebar,
            &mut self.surface,
            &mut self.accent_soft,
            &mut self.log_bg,
            &mut self.log_hdr,
        ] {
            if !b.is_invalid() {
                let _ = DeleteObject(*b);
                *b = HBRUSH::default();
            }
        }
    }
}

struct Layout {
    client_w: i32,
    client_h: i32,
    sidebar_w: i32,
    header_h: i32,
    content_x: i32,
    content_w: i32,
    toolbar_y: i32,
    toolbar_h: i32,
    // Page 0
    cards: [RECT; 4],
    card_hdr_h: i32,
    row_rects: [RECT; STEP_COUNT],
    sub_row_rect: RECT,
    // Page 1
    tool_bsod_card: RECT,
    tool_rec_card: RECT,
    tool_npi_card: RECT,
    // Page 2
    app_cards: [RECT; APP_COUNT],
    // Right persistent column
    action_card: RECT,
    progress_rect: RECT,
    log_card: RECT,
    log_hdr_h: i32,
}

impl Default for Layout {
    fn default() -> Self {
        let z = RECT::default();
        Self {
            client_w: BASE_CLIENT_W,
            client_h: BASE_CLIENT_H,
            sidebar_w: SIDEBAR_W,
            header_h: HEADER_H,
            content_x: SIDEBAR_W + 14,
            content_w: 586,
            toolbar_y: HEADER_H + 12,
            toolbar_h: 26,
            cards: [z; 4],
            card_hdr_h: 23,
            row_rects: [z; STEP_COUNT],
            sub_row_rect: z,
            tool_bsod_card: z,
            tool_rec_card: z,
            tool_npi_card: z,
            app_cards: [z; APP_COUNT],
            action_card: z,
            progress_rect: z,
            log_card: z,
            log_hdr_h: 34,
        }
    }
}

struct AppState {
    hwnd: HWND,
    dpi: u32,
    rich_edit: bool,
    page: Page,
    fonts: Fonts,
    brushes: Brushes,
    layout: Layout,
    app_icons: [HBITMAP; APP_COUNT],

    // Navigation
    nav_btns: [HWND; 3],

    // Page 0: Optimization
    checks: [HWND; STEP_COUNT],
    exec_btns: [HWND; STEP_COUNT],
    nvidia_app: HWND,
    btn_all: HWND,
    btn_none: HWND,
    btn_sys: HWND,
    states: [StepState; STEP_COUNT],

    // Page 1: Tools
    bsod_status: String,
    btn_bsod_scan: HWND,
    btn_bsod_open: HWND,

    rec_current_path: String,
    edit_rec_target: HWND,
    btn_rec_browse: HWND,
    chk_rec_move: HWND,
    chk_rec_temp: HWND,
    btn_rec_apply: HWND,
    btn_rec_refresh: HWND,

    npi_ready: bool,
    btn_npi_dl: HWND,
    btn_npi_open: HWND,
    edit_npi_exe: HWND,
    btn_npi_browse: HWND,
    btn_npi_scan: HWND,
    btn_npi_disable: HWND,
    btn_npi_whitelist: HWND,
    btn_npi_default: HWND,
    list_npi_rules: HWND,
    npi_rules: Vec<(String, OverlayMode)>,

    // Page 2: Apps
    app_checks: [HWND; APP_COUNT],
    app_install_btns: [HWND; APP_COUNT],
    app_site_btns: [HWND; APP_COUNT],
    app_installed: [bool; APP_COUNT],
    btn_app_all: HWND,
    btn_app_none: HWND,
    chk_app_silent: HWND,

    // Right persistent column
    btn_cta: HWND,
    btn_copy: HWND,
    btn_export: HWND,
    btn_log_dir: HWND,
    btn_clear: HWND,
    log: HWND,

    // Job state
    running: bool,
    job_total: usize,
    job_done: usize,
    job_label: String,
    current_step: Option<usize>,
    anim_tick: i32,
}

thread_local! {
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct HoverState {
    hovered: bool,
}

// ---------------------------------------------------------------- helpers

fn sc(val: i32, dpi: u32) -> i32 {
    ((val as f32 * dpi as f32) / 96.0).round() as i32
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn set_font(hwnd: HWND, font: HFONT) {
    SendMessageW(hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
}

unsafe fn is_checked(hwnd: HWND) -> bool {
    SendMessageW(hwnd, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1
}

unsafe fn set_checked(hwnd: HWND, checked: bool) {
    SendMessageW(
        hwnd,
        BM_SETCHECK,
        WPARAM(if checked { 1 } else { 0 }),
        LPARAM(0),
    );
}

unsafe fn set_text(hwnd: HWND, text: &str) {
    let w = wide(text);
    let _ = SetWindowTextW(hwnd, PCWSTR(w.as_ptr()));
}

unsafe fn set_text_if_changed(hwnd: HWND, text: &str) {
    if get_text(hwnd) != text {
        set_text(hwnd, text);
    }
}

unsafe fn set_enabled_if_changed(hwnd: HWND, enabled: bool) {
    if IsWindowEnabled(hwnd).as_bool() != enabled {
        let _ = EnableWindow(hwnd, enabled);
    }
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
            biHeight: -ICON_SIZE, // top-down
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
                std::ptr::copy_nonoverlapping(
                    raw[start..end].as_ptr(),
                    bits as *mut u8,
                    bytes_per_icon,
                );
            }
            out[i] = hbmp;
        }
    }
    out
}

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

unsafe fn fill_round_rect(
    hdc: HDC,
    r: RECT,
    radius: i32,
    fill: COLORREF,
    border: Option<COLORREF>,
) {
    let brush = CreateSolidBrush(fill);
    let old_brush = SelectObject(hdc, brush);
    let pen = CreatePen(PS_SOLID, 1, border.unwrap_or(fill));
    let old_pen = SelectObject(hdc, pen);
    let _ = RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
    let _ = DeleteObject(pen);
    let _ = DeleteObject(brush);
}

unsafe fn draw_card_frame(
    hdc: HDC,
    rc: RECT,
    radius: i32,
    hdr_h: i32,
    hdr_col: COLORREF,
    body_col: COLORREF,
    div_col: COLORREF,
    border_col: COLORREF,
) {
    fill_round_rect(hdc, rc, radius, body_col, Some(border_col));
    if hdr_h > 0 {
        let clip = CreateRoundRectRgn(rc.left, rc.top, rc.right + 1, rc.bottom + 1, radius, radius);
        SelectClipRgn(hdc, clip);
        let hdr_br = CreateSolidBrush(hdr_col);
        FillRect(
            hdc,
            &RECT {
                left: rc.left + 1,
                top: rc.top + 1,
                right: rc.right - 1,
                bottom: rc.top + hdr_h,
            },
            hdr_br,
        );
        let _ = DeleteObject(hdr_br);
        let div_br = CreateSolidBrush(div_col);
        FillRect(
            hdc,
            &RECT {
                left: rc.left + 1,
                top: rc.top + hdr_h - 1,
                right: rc.right - 1,
                bottom: rc.top + hdr_h,
            },
            div_br,
        );
        let _ = DeleteObject(div_br);
        SelectClipRgn(hdc, None);
        let _ = DeleteObject(clip);

        let pen = CreatePen(PS_SOLID, 1, border_col);
        let op = SelectObject(hdc, pen);
        let nb = SelectObject(hdc, windows::Win32::Graphics::Gdi::GetStockObject(NULL_BRUSH));
        let _ = RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
        SelectObject(hdc, nb);
        SelectObject(hdc, op);
        let _ = DeleteObject(pen);
    }
}

unsafe fn fill_dot(hdc: HDC, cx: i32, cy: i32, diam: i32, color: COLORREF) {
    let half = diam / 2;
    let rc = RECT {
        left: cx - half,
        top: cy - half,
        right: cx - half + diam,
        bottom: cy - half + diam,
    };
    fill_round_rect(hdc, rc, diam, color, None);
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

unsafe fn measure_text_w(hdc: HDC, text: &str, font: HFONT) -> i32 {
    let old_font = SelectObject(hdc, font);
    let mut rc = RECT::default();
    let mut w = wide(text);
    let n = w.len() - 1;
    let slice = &mut w[..n];
    DrawTextW(hdc, slice, &mut rc, DT_CALCRECT | DT_SINGLELINE);
    SelectObject(hdc, old_font);
    rc.right - rc.left
}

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
        dialog
            .SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)
            .ok()?;
        let tw = wide(title);
        let _ = dialog.SetTitle(PCWSTR(tw.as_ptr()));
        let spec_name = wide("可执行程序 (*.exe)");
        let spec_pat = wide("*.exe");
        let spec_all = wide("所有文件 (*.*)");
        let spec_all_pat = wide("*.*");
        let filters = [
            COMDLG_FILTERSPEC {
                pszName: PCWSTR(spec_name.as_ptr()),
                pszSpec: PCWSTR(spec_pat.as_ptr()),
            },
            COMDLG_FILTERSPEC {
                pszName: PCWSTR(spec_all.as_ptr()),
                pszSpec: PCWSTR(spec_all_pat.as_ptr()),
            },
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
        dialog
            .SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT)
            .ok()?;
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

// ---------------------------------------------------------------- button subclass

extern "system" fn btn_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid: usize,
    ref_data: usize,
) -> LRESULT {
    unsafe {
        let state = ref_data as *mut HoverState;
        match msg {
            WM_MOUSEMOVE => {
                if !state.is_null() && !(*state).hovered {
                    (*state).hovered = true;
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            WM_MOUSELEAVE => {
                if !state.is_null() {
                    (*state).hovered = false;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            WM_SETCURSOR => {
                if IsWindowEnabled(hwnd).as_bool() {
                    if let Ok(hand) = LoadCursorW(None, IDC_HAND) {
                        SetCursor(hand);
                        return LRESULT(1);
                    }
                }
            }
            WM_NCDESTROY => {
                if !state.is_null() {
                    drop(Box::from_raw(state));
                }
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

unsafe fn is_btn_hovered(hwnd: HWND) -> bool {
    let mut pt = POINT::default();
    if GetCursorPos(&mut pt).is_err() {
        return false;
    }
    let mut rc = RECT::default();
    if GetWindowRect(hwnd, &mut rc).is_err() {
        return false;
    }
    pt.x >= rc.left && pt.x < rc.right && pt.y >= rc.top && pt.y < rc.bottom
}

unsafe fn create_control(
    class: PCWSTR,
    text: &str,
    style: WINDOW_STYLE,
    ex_style: WINDOW_EX_STYLE,
    parent: HWND,
    id: i32,
    instance: HINSTANCE,
    font: HFONT,
    subclass_hover: bool,
) -> HWND {
    let text_w = wide(text);
    let hwnd = CreateWindowExW(
        ex_style,
        class,
        PCWSTR(text_w.as_ptr()),
        style | WS_CHILD | WS_VISIBLE,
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
    if subclass_hover {
        let data = Box::into_raw(Box::new(HoverState::default())) as usize;
        let _ = SetWindowSubclass(hwnd, Some(btn_subclass_proc), 1, data);
    }
    hwnd
}

// ---------------------------------------------------------------- log helpers

unsafe fn rich_append(hwnd: HWND, text: &str, color: COLORREF, bold: bool) {
    SendMessageW(
        hwnd,
        EM_SETSEL,
        WPARAM(i32::MAX as usize),
        LPARAM(i32::MAX as isize),
    );
    let mut cf = CHARFORMAT2W::default();
    cf.Base.cbSize = std::mem::size_of::<CHARFORMAT2W>() as u32;
    cf.Base.dwMask = CFM_COLOR | CFM_BOLD;
    cf.Base.dwEffects = if bold { CFE_BOLD } else { Default::default() };
    cf.Base.crTextColor = color;
    SendMessageW(
        hwnd,
        EM_SETCHARFORMAT,
        WPARAM(SCF_SELECTION as usize),
        LPARAM(&cf as *const _ as isize),
    );
    let w = wide(text);
    SendMessageW(hwnd, EM_REPLACESEL, WPARAM(0), LPARAM(w.as_ptr() as isize));
}

// ---------------------------------------------------------------- AppState methods

#[derive(Clone, Copy)]
struct LogTarget {
    hwnd: HWND,
    log: HWND,
    rich_edit: bool,
    hdr_rc: RECT,
}

#[derive(Clone, Copy)]
struct UiHandles {
    hwnd: HWND,
    nav_btns: [HWND; 3],
    checks: [HWND; STEP_COUNT],
    exec_btns: [HWND; STEP_COUNT],
    nvidia_app: HWND,
    btn_all: HWND,
    btn_none: HWND,
    btn_sys: HWND,
    btn_bsod_scan: HWND,
    btn_bsod_open: HWND,
    edit_rec_target: HWND,
    btn_rec_browse: HWND,
    chk_rec_move: HWND,
    chk_rec_temp: HWND,
    btn_rec_apply: HWND,
    btn_rec_refresh: HWND,
    btn_npi_dl: HWND,
    btn_npi_open: HWND,
    edit_npi_exe: HWND,
    btn_npi_browse: HWND,
    btn_npi_scan: HWND,
    btn_npi_disable: HWND,
    btn_npi_whitelist: HWND,
    btn_npi_default: HWND,
    list_npi_rules: HWND,
    app_checks: [HWND; APP_COUNT],
    app_install_btns: [HWND; APP_COUNT],
    app_site_btns: [HWND; APP_COUNT],
    btn_app_all: HWND,
    btn_app_none: HWND,
    chk_app_silent: HWND,
    btn_cta: HWND,
    btn_copy: HWND,
    btn_export: HWND,
    btn_log_dir: HWND,
    btn_clear: HWND,
    log: HWND,
}

#[derive(Clone, Copy)]
struct RefreshSnapshot {
    handles: UiHandles,
    page: Page,
    running: bool,
    npi_ready: bool,
    job_done: usize,
    job_total: usize,
}

unsafe fn append_log_detached(t: LogTarget, line: &str) {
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
    let _ = InvalidateRect(t.hwnd, Some(&t.hdr_rc), false);
}

unsafe fn clear_log_detached(t: LogTarget) {
    logger::reset_ui_counters();
    let _ = SetWindowTextW(t.log, w!(""));
    if t.rich_edit {
        SendMessageW(t.log, EM_SETBKGNDCOLOR, WPARAM(0), LPARAM(COL_LOG_BG.0 as isize));
    }
    append_log_detached(t, "界面日志已清空（完整会话记录仍保留在磁盘日志文件中，可点「目录」查看）。");
}

unsafe fn reload_npi_rules_detached(list_hwnd: HWND, rules: &[(String, OverlayMode)]) {
    SendMessageW(list_hwnd, LB_RESETCONTENT, WPARAM(0), LPARAM(0));
    for (exe, mode) in rules {
        let row = wide(&format!("{exe}  —  {}", mode.label()));
        SendMessageW(list_hwnd, LB_ADDSTRING, WPARAM(0), LPARAM(row.as_ptr() as isize));
    }
}

unsafe fn apply_page_visibility_detached(page: Page, h: &UiHandles) {
    let p0 = page == Page::Optimize;
    let p1 = page == Page::Tools;
    let p2 = page == Page::Apps;
    // Page 0
    show_hwnd(h.btn_all, p0);
    show_hwnd(h.btn_none, p0);
    show_hwnd(h.btn_sys, p0);
    show_hwnd(h.nvidia_app, p0);
    for i in 0..STEP_COUNT {
        show_hwnd(h.checks[i], p0);
        show_hwnd(h.exec_btns[i], p0);
    }

    // Page 1
    for ctrl in [
        h.btn_bsod_scan,
        h.btn_bsod_open,
        h.edit_rec_target,
        h.btn_rec_browse,
        h.chk_rec_move,
        h.chk_rec_temp,
        h.btn_rec_apply,
        h.btn_rec_refresh,
        h.btn_npi_dl,
        h.btn_npi_open,
        h.edit_npi_exe,
        h.btn_npi_browse,
        h.btn_npi_scan,
        h.btn_npi_disable,
        h.btn_npi_whitelist,
        h.btn_npi_default,
        h.list_npi_rules,
    ] {
        show_hwnd(ctrl, p1);
    }

    // Page 2
    show_hwnd(h.btn_app_all, p2);
    show_hwnd(h.btn_app_none, p2);
    show_hwnd(h.chk_app_silent, p2);
    for i in 0..APP_COUNT {
        show_hwnd(h.app_checks[i], p2);
        show_hwnd(h.app_install_btns[i], p2);
        show_hwnd(h.app_site_btns[i], p2);
    }
}

unsafe fn apply_refresh_detached(s: &RefreshSnapshot) {
    let h = &s.handles;
    let busy = s.running;

    // Page 0
    for i in 0..STEP_COUNT {
        set_enabled_if_changed(h.checks[i], !busy);
        set_enabled_if_changed(h.exec_btns[i], !busy);
    }
    set_enabled_if_changed(h.nvidia_app, !busy && is_checked(h.checks[11]));
    set_enabled_if_changed(h.btn_all, !busy);
    set_enabled_if_changed(h.btn_none, !busy);
    set_enabled_if_changed(h.btn_sys, !busy);

    // Page 1
    set_enabled_if_changed(h.btn_bsod_scan, !busy);
    set_enabled_if_changed(h.btn_rec_apply, !busy);
    set_enabled_if_changed(h.btn_rec_browse, !busy);
    set_enabled_if_changed(h.btn_rec_refresh, !busy);
    set_enabled_if_changed(h.btn_npi_dl, !busy);
    set_enabled_if_changed(h.btn_npi_open, s.npi_ready);
    set_enabled_if_changed(h.btn_npi_browse, !busy);
    set_enabled_if_changed(h.btn_npi_scan, !busy);
    set_enabled_if_changed(h.btn_npi_disable, !busy);
    set_enabled_if_changed(h.btn_npi_whitelist, !busy);
    set_enabled_if_changed(h.btn_npi_default, !busy);

    // Page 2
    set_enabled_if_changed(h.btn_app_all, !busy);
    set_enabled_if_changed(h.btn_app_none, !busy);
    set_enabled_if_changed(h.chk_app_silent, !busy);
    for i in 0..APP_COUNT {
        set_enabled_if_changed(h.app_checks[i], !busy);
        set_enabled_if_changed(h.app_install_btns[i], !busy);
    }

    set_enabled_if_changed(h.btn_clear, !busy);

    // Right Action Card CTA changes per active page
    let (cta_label, cta_enabled) = if busy {
        (
            format!(
                "正在执行 ({}/{})...",
                (s.job_done + 1).min(s.job_total.max(1)),
                s.job_total.max(1)
            ),
            false,
        )
    } else {
        match s.page {
            Page::Optimize => {
                let c = (0..STEP_COUNT).filter(|&i| is_checked(h.checks[i])).count();
                if c == 0 {
                    ("请至少勾选 1 项优化".to_string(), false)
                } else {
                    (format!("一键优化（执行 {c} 项）"), true)
                }
            }
            Page::Tools => ("立即运行蓝屏分析".to_string(), true),
            Page::Apps => {
                let c = (0..APP_COUNT).filter(|&i| is_checked(h.app_checks[i])).count();
                if c == 0 {
                    ("请至少勾选 1 款软件".to_string(), false)
                } else {
                    (format!("一键下载安装（{c} 款）"), true)
                }
            }
        }
    };
    set_enabled_if_changed(h.btn_cta, cta_enabled);
    set_text_if_changed(h.btn_cta, &cta_label);
    let _ = InvalidateRect(h.btn_cta, None, false);
    let _ = InvalidateRect(h.hwnd, None, false);
}

unsafe fn apply_fonts_detached(fonts: Fonts, h: &UiHandles) {
    for b in h.nav_btns {
        set_font(b, fonts.body_bold);
    }
    for i in 0..STEP_COUNT {
        set_font(h.checks[i], fonts.body);
        set_font(h.exec_btns[i], fonts.small_bold);
    }
    set_font(h.nvidia_app, fonts.small);
    set_font(h.btn_all, fonts.small_bold);
    set_font(h.btn_none, fonts.small_bold);
    set_font(h.btn_sys, fonts.small_bold);

    set_font(h.btn_bsod_scan, fonts.small_bold);
    set_font(h.btn_bsod_open, fonts.small_bold);
    set_font(h.edit_rec_target, fonts.body);
    set_font(h.btn_rec_browse, fonts.small_bold);
    set_font(h.chk_rec_move, fonts.small);
    set_font(h.chk_rec_temp, fonts.small);
    set_font(h.btn_rec_apply, fonts.small_bold);
    set_font(h.btn_rec_refresh, fonts.small_bold);
    set_font(h.btn_npi_dl, fonts.small_bold);
    set_font(h.btn_npi_open, fonts.small_bold);
    set_font(h.edit_npi_exe, fonts.body);
    set_font(h.btn_npi_browse, fonts.small_bold);
    set_font(h.btn_npi_scan, fonts.small_bold);
    set_font(h.btn_npi_disable, fonts.small_bold);
    set_font(h.btn_npi_whitelist, fonts.small_bold);
    set_font(h.btn_npi_default, fonts.small_bold);
    set_font(h.list_npi_rules, fonts.small);

    set_font(h.btn_app_all, fonts.small_bold);
    set_font(h.btn_app_none, fonts.small_bold);
    set_font(h.chk_app_silent, fonts.small);
    for i in 0..APP_COUNT {
        set_font(h.app_checks[i], fonts.body);
        set_font(h.app_install_btns[i], fonts.small_bold);
        set_font(h.app_site_btns[i], fonts.small);
    }

    set_font(h.btn_cta, fonts.cta);
    set_font(h.btn_copy, fonts.small_bold);
    set_font(h.btn_export, fonts.small_bold);
    set_font(h.btn_log_dir, fonts.small_bold);
    set_font(h.btn_clear, fonts.small_bold);
    set_font(h.log, fonts.log);
}

unsafe fn apply_layout_moves(moves: &[(HWND, i32, i32, i32, i32)], log_hwnd: HWND, inner_rc: RECT) {
    for &(hwnd, x, y, w, h) in moves {
        let _ = MoveWindow(hwnd, x, y, w, h, true);
    }
    SendMessageW(log_hwnd, EM_SETRECT, WPARAM(0), LPARAM(&inner_rc as *const _ as isize));
}

impl AppState {
    fn handles(&self) -> UiHandles {
        UiHandles {
            hwnd: self.hwnd,
            nav_btns: self.nav_btns,
            checks: self.checks,
            exec_btns: self.exec_btns,
            nvidia_app: self.nvidia_app,
            btn_all: self.btn_all,
            btn_none: self.btn_none,
            btn_sys: self.btn_sys,
            btn_bsod_scan: self.btn_bsod_scan,
            btn_bsod_open: self.btn_bsod_open,
            edit_rec_target: self.edit_rec_target,
            btn_rec_browse: self.btn_rec_browse,
            chk_rec_move: self.chk_rec_move,
            chk_rec_temp: self.chk_rec_temp,
            btn_rec_apply: self.btn_rec_apply,
            btn_rec_refresh: self.btn_rec_refresh,
            btn_npi_dl: self.btn_npi_dl,
            btn_npi_open: self.btn_npi_open,
            edit_npi_exe: self.edit_npi_exe,
            btn_npi_browse: self.btn_npi_browse,
            btn_npi_scan: self.btn_npi_scan,
            btn_npi_disable: self.btn_npi_disable,
            btn_npi_whitelist: self.btn_npi_whitelist,
            btn_npi_default: self.btn_npi_default,
            list_npi_rules: self.list_npi_rules,
            app_checks: self.app_checks,
            app_install_btns: self.app_install_btns,
            app_site_btns: self.app_site_btns,
            btn_app_all: self.btn_app_all,
            btn_app_none: self.btn_app_none,
            chk_app_silent: self.chk_app_silent,
            btn_cta: self.btn_cta,
            btn_copy: self.btn_copy,
            btn_export: self.btn_export,
            btn_log_dir: self.btn_log_dir,
            btn_clear: self.btn_clear,
            log: self.log,
        }
    }

    fn log_target(&self) -> LogTarget {
        LogTarget {
            hwnd: self.hwnd,
            log: self.log,
            rich_edit: self.rich_edit,
            hdr_rc: RECT {
                left: self.layout.log_card.left,
                top: self.layout.log_card.top,
                right: self.layout.log_card.right,
                bottom: self.layout.log_card.top + self.layout.log_hdr_h,
            },
        }
    }

    fn refresh_snapshot(&self) -> RefreshSnapshot {
        RefreshSnapshot {
            handles: self.handles(),
            page: self.page,
            running: self.running,
            npi_ready: self.npi_ready,
            job_done: self.job_done,
            job_total: self.job_total,
        }
    }

    fn append_log(&mut self, line: &str) {
        unsafe {
            append_log_detached(self.log_target(), line);
        }
    }

    fn reload_npi_rules(&mut self) {
        self.npi_rules = tools::load_overlay_rules();
        unsafe {
            reload_npi_rules_detached(self.list_npi_rules, &self.npi_rules);
        }
    }

    fn selected_opt_count(&self) -> usize {
        unsafe { (0..STEP_COUNT).filter(|&i| is_checked(self.checks[i])).count() }
    }

    fn selected_app_count(&self) -> usize {
        unsafe {
            (0..APP_COUNT)
                .filter(|&i| is_checked(self.app_checks[i]))
                .count()
        }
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

    fn apply_page_visibility(&self) {
        unsafe {
            apply_page_visibility_detached(self.page, &self.handles());
        }
    }

    fn refresh_controls(&self) {
        unsafe {
            apply_refresh_detached(&self.refresh_snapshot());
        }
    }

    fn compute_layout(&self, client_w: i32, client_h: i32) -> (Layout, Vec<(HWND, i32, i32, i32, i32)>, RECT) {
        let d = self.dpi;
        let s = |v: i32| sc(v, d);
        let mut moves: Vec<(HWND, i32, i32, i32, i32)> = Vec::with_capacity(96);

        let sidebar_w = s(SIDEBAR_W);
        let header_h = s(HEADER_H);
        let pad_x = s(14);
        let gutter = s(12);
        let top_y = header_h + s(12);
        let bottom_pad = s(12);
        let toolbar_h = s(26);

        let content_x = sidebar_w + pad_x;
        let avail = client_w - content_x - pad_x - gutter;
        let content_w = s(586).min((avail - s(290)).max(s(500)));
        let right_x = content_x + content_w + gutter;
        let right_w = (client_w - right_x - pad_x).max(s(240));

        // Sidebar nav buttons
        let mut ny = s(70);
        for b in self.nav_btns {
            moves.push((b, s(10), ny, sidebar_w - s(20), s(38)));
            ny += s(44);
        }

        // -------- Page 0: Optimization --------
        let mut bx = content_x;
        moves.push((self.btn_all, bx, top_y, s(56), toolbar_h));
        bx += s(62);
        moves.push((self.btn_none, bx, top_y, s(64), toolbar_h));
        bx += s(70);
        moves.push((self.btn_sys, bx, top_y, s(82), toolbar_h));

        let counts: [usize; 4] = std::array::from_fn(|cat| {
            STEP_META.iter().filter(|m| m.category == cat).count()
        });
        let cards_top = top_y + toolbar_h + s(8);
        let card_gap = s(7);
        let card_hdr_h = s(23);
        let row_h = s(25);
        let sub_h = s(20);
        let inner_top = s(2);
        let inner_bot = s(3);
        let inner_x = s(12);

        let mut cy = cards_top;
        let mut cards = [RECT::default(); 4];
        let mut row_rects = [RECT::default(); STEP_COUNT];
        let mut sub_row_rect = RECT::default();
        let btn_w = s(50);
        let btn_h = s(19);
        let pill_w = s(52);
        let hint_w = s(106);

        for (cat, &cnt) in counts.iter().enumerate() {
            let extra_sub = if cat == 3 { sub_h } else { 0 };
            let ch = card_hdr_h + inner_top + cnt as i32 * row_h + extra_sub + inner_bot;
            let rc = RECT {
                left: content_x,
                top: cy,
                right: content_x + content_w,
                bottom: cy + ch,
            };
            cards[cat] = rc;
            let mut ry = cy + card_hdr_h + inner_top;
            for (i, _) in STEP_META.iter().enumerate().filter(|(_, m)| m.category == cat) {
                row_rects[i] = RECT {
                    left: rc.left + s(6),
                    top: ry,
                    right: rc.right - s(6),
                    bottom: ry + row_h,
                };
                let btn_x = rc.right - inner_x - btn_w;
                let pill_left = btn_x - s(8) - pill_w;
                let check_right = pill_left - s(8) - hint_w;
                let check_x = rc.left + inner_x;
                let check_w = (check_right - check_x).max(s(190));
                moves.push((self.checks[i], check_x, ry + (row_h - s(19)) / 2, check_w, s(19)));
                moves.push((self.exec_btns[i], btn_x, ry + (row_h - btn_h) / 2, btn_w, btn_h));
                ry += row_h;
                if i == 11 {
                    sub_row_rect = RECT {
                        left: rc.left + inner_x,
                        top: ry,
                        right: rc.right - inner_x,
                        bottom: ry + sub_h,
                    };
                    moves.push((
                        self.nvidia_app,
                        rc.left + inner_x + s(24),
                        ry + (sub_h - s(17)) / 2,
                        (content_w - inner_x * 2 - s(28)).max(s(200)),
                        s(17),
                    ));
                    ry += sub_h;
                }
            }
            cy += ch + card_gap;
        }

        // -------- Page 1: Tools --------
        let bsod_h = s(126);
        let tool_bsod_card = RECT {
            left: content_x,
            top: top_y,
            right: content_x + content_w,
            bottom: top_y + bsod_h,
        };
        let rec_top = tool_bsod_card.bottom + s(10);
        let rec_h = s(168);
        let tool_rec_card = RECT {
            left: content_x,
            top: rec_top,
            right: content_x + content_w,
            bottom: rec_top + rec_h,
        };
        let npi_top = tool_rec_card.bottom + s(10);
        let npi_bot = (client_h - bottom_pad).max(npi_top + s(264));
        let tool_npi_card = RECT {
            left: content_x,
            top: npi_top,
            right: content_x + content_w,
            bottom: npi_bot,
        };
        let cp = s(14);
        let by = tool_bsod_card.top + s(86);
        moves.push((self.btn_bsod_scan, tool_bsod_card.left + cp, by, s(112), s(28)));
        moves.push((self.btn_bsod_open, tool_bsod_card.left + cp + s(122), by, s(146), s(28)));

        let edit_y = tool_rec_card.top + s(66);
        let browse_w = s(86);
        let edit_w = (content_w - cp * 2 - browse_w - s(8)).max(s(160));
        moves.push((self.edit_rec_target, tool_rec_card.left + cp, edit_y, edit_w, s(25)));
        moves.push((self.btn_rec_browse, tool_rec_card.left + cp + edit_w + s(8), edit_y, browse_w, s(25)));
        let chk_y = edit_y + s(32);
        moves.push((self.chk_rec_move, tool_rec_card.left + cp, chk_y, s(230), s(20)));
        moves.push((self.chk_rec_temp, tool_rec_card.left + cp + s(240), chk_y, s(230), s(20)));
        let act_y = chk_y + s(28);
        moves.push((self.btn_rec_apply, tool_rec_card.left + cp, act_y, s(126), s(28)));
        moves.push((self.btn_rec_refresh, tool_rec_card.left + cp + s(136), act_y, s(96), s(28)));

        let nh_y = tool_npi_card.top + s(38);
        moves.push((self.btn_npi_open, tool_npi_card.right - cp - s(84), nh_y, s(84), s(24)));
        moves.push((self.btn_npi_dl, tool_npi_card.right - cp - s(176), nh_y, s(84), s(24)));

        let ne_y = tool_npi_card.top + s(70);
        let scan_w = s(92);
        let pick_w = s(84);
        let nedit_w = (content_w - cp * 2 - scan_w - pick_w - s(16)).max(s(120));
        moves.push((self.edit_npi_exe, tool_npi_card.left + cp, ne_y, nedit_w, s(25)));
        moves.push((self.btn_npi_browse, tool_npi_card.left + cp + nedit_w + s(8), ne_y, pick_w, s(25)));
        moves.push((self.btn_npi_scan, tool_npi_card.left + cp + nedit_w + pick_w + s(16), ne_y, scan_w, s(25)));

        let nb_y = ne_y + s(33);
        let bw = (content_w - cp * 2 - s(16)) / 3;
        moves.push((self.btn_npi_disable, tool_npi_card.left + cp, nb_y, bw, s(27)));
        moves.push((self.btn_npi_whitelist, tool_npi_card.left + cp + bw + s(8), nb_y, bw, s(27)));
        moves.push((self.btn_npi_default, tool_npi_card.left + cp + (bw + s(8)) * 2, nb_y, bw, s(27)));

        let nl_y = nb_y + s(54);
        let nl_h = (tool_npi_card.bottom - s(12) - nl_y).max(s(64));
        moves.push((self.list_npi_rules, tool_npi_card.left + cp, nl_y, content_w - cp * 2, nl_h));

        // -------- Page 2: Apps (2 cols x 7 rows) --------
        let mut ax = content_x;
        moves.push((self.btn_app_all, ax, top_y, s(56), toolbar_h));
        ax += s(62);
        moves.push((self.btn_app_none, ax, top_y, s(64), toolbar_h));
        ax += s(76);
        moves.push((self.chk_app_silent, ax, top_y + s(3), s(168), s(20)));

        let grid_top = top_y + toolbar_h + s(10);
        let col_gap = s(10);
        let app_row_gap = s(8);
        let app_card_w = (content_w - col_gap) / 2;
        let avail_grid_h = (client_h - bottom_pad - grid_top).max(s(440));
        let app_card_h = ((avail_grid_h - app_row_gap * 6) / 7).clamp(s(58), s(74));
        let mut app_cards = [RECT::default(); APP_COUNT];
        for i in 0..APP_COUNT {
            let col = (i % 2) as i32;
            let row = (i / 2) as i32;
            let x = content_x + col * (app_card_w + col_gap);
            let y = grid_top + row * (app_card_h + app_row_gap);
            let rc = RECT {
                left: x,
                top: y,
                right: x + app_card_w,
                bottom: y + app_card_h,
            };
            app_cards[i] = rc;
            moves.push((self.app_checks[i], rc.left + s(10), rc.top + (app_card_h - s(18)) / 2, s(18), s(18)));
            let site_w = s(40);
            let inst_w = s(44);
            let bh = s(22);
            let aby = rc.top + (app_card_h - bh) / 2;
            let site_x = rc.right - s(10) - site_w;
            let inst_x = site_x - s(5) - inst_w;
            moves.push((self.app_install_btns[i], inst_x, aby, inst_w, bh));
            moves.push((self.app_site_btns[i], site_x, aby, site_w, bh));
        }

        // -------- Right persistent column: Action Card + Dark Log Console --------
        let action_h = s(132);
        let action_card = RECT {
            left: right_x,
            top: top_y,
            right: right_x + right_w,
            bottom: top_y + action_h,
        };
        let ap = s(14);
        let progress_rect = RECT {
            left: action_card.left + ap,
            top: action_card.top + s(60),
            right: action_card.right - ap,
            bottom: action_card.top + s(68),
        };
        moves.push((self.btn_cta, action_card.left + ap, action_card.top + s(82), right_w - ap * 2, s(36)));

        let log_top = action_card.bottom + s(10);
        let log_bottom = (client_h - bottom_pad).max(cards[3].bottom);
        let log_card = RECT {
            left: right_x,
            top: log_top,
            right: right_x + right_w,
            bottom: log_bottom,
        };
        let log_hdr_h = s(34);
        let b_h = s(22);
        let b_y = log_card.top + (log_hdr_h - b_h) / 2;
        let lbw = s(40);
        let gap = s(4);
        let clear_x = log_card.right - s(10) - lbw;
        let dir_x = clear_x - gap - lbw;
        let exp_x = dir_x - gap - lbw;
        let copy_x = exp_x - gap - lbw;
        moves.push((self.btn_clear, clear_x, b_y, lbw, b_h));
        moves.push((self.btn_log_dir, dir_x, b_y, lbw, b_h));
        moves.push((self.btn_export, exp_x, b_y, lbw, b_h));
        moves.push((self.btn_copy, copy_x, b_y, lbw, b_h));

        let log_inset = s(1);
        let log_x = log_card.left + log_inset;
        let log_y = log_card.top + log_hdr_h;
        let log_w = (right_w - log_inset * 2).max(s(100));
        let log_h = (log_card.bottom - s(6) - log_y).max(s(80));
        moves.push((self.log, log_x, log_y, log_w, log_h));

        let inner_rc = RECT {
            left: s(10),
            top: s(8),
            right: (log_w - s(10)).max(s(40)),
            bottom: (log_h - s(8)).max(s(30)),
        };

        let layout = Layout {
            client_w,
            client_h,
            sidebar_w,
            header_h,
            content_x,
            content_w,
            toolbar_y: top_y,
            toolbar_h,
            cards,
            card_hdr_h,
            row_rects,
            sub_row_rect,
            tool_bsod_card,
            tool_rec_card,
            tool_npi_card,
            app_cards,
            action_card,
            progress_rect,
            log_card,
            log_hdr_h,
        };
        (layout, moves, inner_rc)
    }

    fn compute_and_apply_layout(&mut self, client_w: i32, client_h: i32) {
        let (layout, moves, inner_rc) = self.compute_layout(client_w, client_h);
        self.layout = layout;
        unsafe {
            apply_layout_moves(&moves, self.log, inner_rc);
        }
    }

    // ------------------------------------------------------------ custom painting

    unsafe fn paint(&self, hdc_screen: HDC) {
        let w = self.layout.client_w.max(1);
        let h = self.layout.client_h.max(1);
        let d = self.dpi;

        let mem_dc = CreateCompatibleDC(hdc_screen);
        let bmp = CreateCompatibleBitmap(hdc_screen, w, h);
        let old_bmp = SelectObject(mem_dc, bmp);

        FillRect(mem_dc, &RECT { left: 0, top: 0, right: w, bottom: h }, self.brushes.bg);

        self.paint_sidebar(mem_dc, h, d);
        self.paint_header(mem_dc, w, d);

        match self.page {
            Page::Optimize => {
                self.paint_opt_toolbar(mem_dc, d);
                self.paint_opt_cards(mem_dc, d);
            }
            Page::Tools => self.paint_tools_page(mem_dc, d),
            Page::Apps => {
                self.paint_apps_toolbar(mem_dc, d);
                self.paint_apps_grid(mem_dc, d);
            }
        }

        self.paint_action_card(mem_dc, d);
        self.paint_log_card(mem_dc, d);

        let _ = BitBlt(hdc_screen, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem_dc);
    }

    unsafe fn paint_sidebar(&self, hdc: HDC, h: i32, d: u32) {
        let s = |v: i32| sc(v, d);
        let sw = self.layout.sidebar_w;
        FillRect(hdc, &RECT { left: 0, top: 0, right: sw, bottom: h }, self.brushes.sidebar);

        // Crisp macOS hairline separator
        let div_br = CreateSolidBrush(COL_SIDEBAR_DIV);
        FillRect(hdc, &RECT { left: sw - 1, top: 0, right: sw, bottom: h }, div_br);
        let _ = DeleteObject(div_br);

        // App icon squircle with subtle top sheen
        let badge = RECT { left: s(12), top: s(12), right: s(42), bottom: s(42) };
        fill_round_rect(hdc, badge, s(15), COL_ACCENT, Some(COL_ACCENT_HOVER));
        let sheen = RECT {
            left: badge.left + s(3),
            top: badge.top + s(2),
            right: badge.right - s(3),
            bottom: badge.top + s(13),
        };
        fill_round_rect(hdc, sheen, s(9), COL_ACCENT_SHEEN, None);
        let bx = badge.left;
        let by = badge.top;
        let pts = [
            POINT { x: bx + s(18), y: by + s(5) },
            POINT { x: bx + s(9), y: by + s(17) },
            POINT { x: bx + s(15), y: by + s(17) },
            POINT { x: bx + s(12), y: by + s(25) },
            POINT { x: bx + s(21), y: by + s(13) },
            POINT { x: bx + s(15), y: by + s(13) },
        ];
        let wb = CreateSolidBrush(COL_SURFACE);
        let wp = CreatePen(PS_SOLID, 1, COL_SURFACE);
        let ob = SelectObject(hdc, wb);
        let op = SelectObject(hdc, wp);
        let _ = Polygon(hdc, &pts);
        SelectObject(hdc, op);
        SelectObject(hdc, ob);
        let _ = DeleteObject(wp);
        let _ = DeleteObject(wb);

        draw_rect_text(
            hdc,
            "一键优化",
            RECT { left: s(50), top: s(11), right: sw - s(6), bottom: s(29) },
            self.fonts.body_bold,
            COL_TEXT,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );
        draw_rect_text(
            hdc,
            &format!("v{APP_VERSION}"),
            RECT { left: s(50), top: s(28), right: sw - s(6), bottom: s(42) },
            self.fonts.small,
            COL_TEXT_MUTED,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );

        // macOS-style quiet sidebar section label
        draw_rect_text(
            hdc,
            "功能导航",
            RECT { left: s(16), top: s(50), right: sw - s(10), bottom: s(67) },
            self.fonts.small_bold,
            COL_TEXT_MUTED,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );

        // Bottom frosted admin status capsule
        let foot_rc = RECT {
            left: s(12),
            top: h - s(38),
            right: sw - s(12),
            bottom: h - s(14),
        };
        fill_round_rect(hdc, foot_rc, s(24), COL_SURFACE, Some(COL_SIDEBAR_DIV));
        fill_dot(hdc, foot_rc.left + s(14), (foot_rc.top + foot_rc.bottom) / 2, s(7), COL_DOT_GREEN);
        draw_rect_text(
            hdc,
            "管理员模式",
            RECT { left: foot_rc.left + s(24), top: foot_rc.top, right: foot_rc.right - s(8), bottom: foot_rc.bottom },
            self.fonts.small_bold,
            COL_TEXT_SUB,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );
    }

    unsafe fn paint_header(&self, hdc: HDC, w: i32, d: u32) {
        let s = |v: i32| sc(v, d);
        let sx = self.layout.sidebar_w;
        let hh = self.layout.header_h;
        // Unified macOS canvas header (seamless with page background)
        FillRect(hdc, &RECT { left: sx, top: 0, right: w, bottom: hh }, self.brushes.bg);

        let div_br = CreateSolidBrush(COL_BORDER);
        FillRect(hdc, &RECT { left: sx, top: hh - 1, right: w, bottom: hh }, div_br);
        let _ = DeleteObject(div_br);

        let (title, sub, pill, pbg, pfg, pbd) = match self.page {
            Page::Optimize => (
                "系统优化",
                "15 项 Windows 优化 · 内置离线运行库 · 官方驱动自动检测",
                "未真机测试 · 建议先备份",
                COL_WARN_BG,
                COL_WARN_FG,
                COL_WARN_BORDER,
            ),
            Page::Tools => (
                "实用工具",
                "蓝屏转储与日志分析 · NVIDIA App 录制路径迁移 · 覆盖层按程序开关",
                "NVIDIA / 系统诊断",
                COL_ACCENT_SOFT,
                COL_ACCENT,
                rgb(0xC5, 0xDE, 0xFF),
            ),
            Page::Apps => (
                "软件安装",
                "14 款常用装机软件直连官方源 / 商店源安装，含品牌图标",
                "官方直链 + winget",
                COL_OK_BG,
                COL_OK_FG,
                COL_OK_BORDER,
            ),
        };

        draw_rect_text(
            hdc,
            title,
            RECT { left: sx + s(18), top: s(7), right: w - s(200), bottom: s(32) },
            self.fonts.title,
            COL_TEXT,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );
        draw_rect_text(
            hdc,
            sub,
            RECT { left: sx + s(18), top: s(31), right: w - s(200), bottom: s(49) },
            self.fonts.small,
            COL_TEXT_SUB,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );

        let pw = measure_text_w(hdc, pill, self.fonts.small_bold) + s(20);
        let prc = RECT { left: w - s(16) - pw, top: s(17), right: w - s(16), bottom: s(39) };
        fill_round_rect(hdc, prc, s(22), pbg, Some(pbd));
        draw_rect_text(hdc, pill, prc, self.fonts.small_bold, pfg, (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0);
    }

    unsafe fn paint_opt_toolbar(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let sel = self.selected_opt_count();
        draw_rect_text(
            hdc,
            &format!("已选 {sel} / {STEP_COUNT} 项"),
            RECT {
                left: self.layout.content_x + s(230),
                top: self.layout.toolbar_y,
                right: self.layout.content_x + self.layout.content_w - s(4),
                bottom: self.layout.toolbar_y + self.layout.toolbar_h,
            },
            self.fonts.small_bold,
            if sel > 0 { COL_TEXT_SUB } else { COL_FAIL_FG },
            (DT_RIGHT | DT_VCENTER | DT_SINGLELINE).0,
        );
    }

    unsafe fn paint_opt_cards(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let counts: [usize; 4] = std::array::from_fn(|cat| {
            STEP_META.iter().filter(|m| m.category == cat).count()
        });
        let btn_w = s(50);
        let pill_w = s(52);
        let pill_h = s(17);
        let hint_w = s(106);
        let inner_x = s(12);
        let cat_dots = [COL_ACCENT, rgb(0x58, 0x56, 0xD6), rgb(0xFF, 0x95, 0x00), COL_DOT_GREEN];

        for (cat, &cnt) in counts.iter().enumerate() {
            let rc = self.layout.cards[cat];
            draw_card_frame(hdc, rc, s(18), self.layout.card_hdr_h, COL_SURFACE_HDR, COL_SURFACE, COL_DIVIDER, COL_BORDER);

            fill_dot(hdc, rc.left + s(15), rc.top + self.layout.card_hdr_h / 2, s(7), cat_dots[cat]);
            draw_rect_text(
                hdc,
                CATEGORY_TITLES[cat],
                RECT {
                    left: rc.left + s(25),
                    top: rc.top,
                    right: rc.right - s(60),
                    bottom: rc.top + self.layout.card_hdr_h,
                },
                self.fonts.small_bold,
                COL_TEXT_SUB,
                (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
            );
            let cat_sel = STEP_META
                .iter()
                .enumerate()
                .filter(|(i, m)| m.category == cat && is_checked(self.checks[*i]))
                .count();
            draw_rect_text(
                hdc,
                &format!("{cat_sel}/{cnt}"),
                RECT { left: rc.right - s(56), top: rc.top, right: rc.right - s(12), bottom: rc.top + self.layout.card_hdr_h },
                self.fonts.small,
                COL_TEXT_MUTED,
                (DT_RIGHT | DT_VCENTER | DT_SINGLELINE).0,
            );

            let items: Vec<usize> = STEP_META
                .iter()
                .enumerate()
                .filter(|(_, m)| m.category == cat)
                .map(|(i, _)| i)
                .collect();
            let row_div_br = CreateSolidBrush(COL_ROW_DIV);

            for (pos, &i) in items.iter().enumerate() {
                let row = self.layout.row_rects[i];
                if self.states[i] == StepState::Running {
                    fill_round_rect(hdc, row, s(10), COL_ACCENT_SOFT, None);
                } else if pos > 0 {
                    // Subtle iOS/macOS Inset Grouped row separator
                    FillRect(
                        hdc,
                        &RECT {
                            left: rc.left + s(14),
                            top: row.top,
                            right: rc.right - s(14),
                            bottom: row.top + 1,
                        },
                        row_div_br,
                    );
                }

                let btn_x = rc.right - inner_x - btn_w;
                let pill_left = btn_x - s(8) - pill_w;
                let hint_right = pill_left - s(8);
                let hint_left = hint_right - hint_w;
                draw_rect_text(
                    hdc,
                    STEP_META[i].hint,
                    RECT { left: hint_left, top: row.top, right: hint_right, bottom: row.bottom },
                    self.fonts.small,
                    COL_TEXT_MUTED,
                    (DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
                );
                let (label, bg, fg) = match self.states[i] {
                    StepState::Idle => ("待执行", COL_IDLE_BG, COL_IDLE_FG),
                    StepState::Queued => ("排队中", COL_QUEUE_BG, COL_QUEUE_FG),
                    StepState::Running => ("执行中", COL_RUN_BG, COL_RUN_FG),
                    StepState::Done(StepOutcome::Success) => ("已完成", COL_OK_BG, COL_OK_FG),
                    StepState::Done(StepOutcome::Skipped) => ("已跳过", COL_WARN_BG, COL_WARN_FG),
                    StepState::Done(StepOutcome::Warning) => ("有提示", COL_WARN_BG, COL_WARN_FG),
                    StepState::Done(StepOutcome::Failed) => ("失败", COL_FAIL_BG, COL_FAIL_FG),
                };
                let pill_y = row.top + ((row.bottom - row.top) - pill_h) / 2;
                let pill_rc = RECT { left: pill_left, top: pill_y, right: pill_left + pill_w, bottom: pill_y + pill_h };
                fill_round_rect(hdc, pill_rc, pill_h, bg, None);
                draw_rect_text(hdc, label, pill_rc, self.fonts.small_bold, fg, (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0);

                if i == 11 {
                    let sub = self.layout.sub_row_rect;
                    let pen = CreatePen(PS_SOLID, 1, COL_GUIDE);
                    let op = SelectObject(hdc, pen);
                    let gx = rc.left + inner_x + s(7);
                    let gy_mid = sub.top + (sub.bottom - sub.top) / 2;
                    let _ = MoveToEx(hdc, gx, row.bottom - s(3), None);
                    let _ = LineTo(hdc, gx, gy_mid);
                    let _ = LineTo(hdc, gx + s(11), gy_mid);
                    SelectObject(hdc, op);
                    let _ = DeleteObject(pen);
                }
            }
            let _ = DeleteObject(row_div_br);
        }
    }

    unsafe fn paint_tools_page(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let cp = s(14);
        let hdr_h = s(28);

        // Card 1: BSOD Analyzer
        let c1 = self.layout.tool_bsod_card;
        draw_card_frame(hdc, c1, s(18), hdr_h, COL_SURFACE_HDR, COL_SURFACE, COL_DIVIDER, COL_BORDER);
        fill_dot(hdc, c1.left + cp + s(4), c1.top + hdr_h / 2, s(8), COL_TRAFFIC_RED);
        draw_rect_text(hdc, "蓝屏分析（Minidump / 事件日志）", RECT { left: c1.left + cp + s(14), top: c1.top, right: c1.right - cp, bottom: c1.top + hdr_h }, self.fonts.body_bold, COL_TEXT, (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0);
        draw_rect_text(
            hdc,
            "扫描 %SystemRoot%\\Minidump、MEMORY.DMP 与 BugCheck 1001 事件，匹配常见停止代码排查建议。",
            RECT { left: c1.left + cp, top: c1.top + s(36), right: c1.right - cp, bottom: c1.top + s(56) },
            self.fonts.small,
            COL_TEXT_SUB,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );
        draw_rect_text(
            hdc,
            &self.bsod_status,
            RECT { left: c1.left + cp, top: c1.top + s(58), right: c1.right - cp, bottom: c1.top + s(78) },
            self.fonts.small_bold,
            COL_ACCENT,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );

        // Card 2: NVIDIA App Video Recording Path Migration
        let c2 = self.layout.tool_rec_card;
        draw_card_frame(hdc, c2, s(18), hdr_h, COL_SURFACE_HDR, COL_SURFACE, COL_DIVIDER, COL_BORDER);
        fill_dot(hdc, c2.left + cp + s(4), c2.top + hdr_h / 2, s(8), COL_NVIDIA_GREEN);
        draw_rect_text(hdc, "NVIDIA App 视频录制路径迁移", RECT { left: c2.left + cp + s(14), top: c2.top, right: c2.right - cp, bottom: c2.top + hdr_h }, self.fonts.body_bold, COL_TEXT, (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0);
        draw_rect_text(
            hdc,
            &format!("当前路径：{}", self.rec_current_path),
            RECT { left: c2.left + cp, top: c2.top + s(36), right: c2.right - cp, bottom: c2.top + s(58) },
            self.fonts.small,
            COL_TEXT_SUB,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );

        // Card 3: NVIDIA Overlay per-app toggle (nvidiaProfileInspector)
        let c3 = self.layout.tool_npi_card;
        draw_card_frame(hdc, c3, s(18), hdr_h, COL_SURFACE_HDR, COL_SURFACE, COL_DIVIDER, COL_BORDER);
        fill_dot(hdc, c3.left + cp + s(4), c3.top + hdr_h / 2, s(8), COL_NVIDIA_GREEN);
        draw_rect_text(hdc, "NVIDIA 覆盖层按程序开关（nvidiaProfileInspector）", RECT { left: c3.left + cp + s(14), top: c3.top, right: c3.right - cp, bottom: c3.top + hdr_h }, self.fonts.body_bold, COL_TEXT, (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0);

        let (npi_txt, npi_col) = if self.npi_ready {
            ("NPI 状态：已内置就绪（离线可用 · v3.0.2.1 · 合并写入 0x809D5F60）", COL_OK_FG)
        } else {
            ("NPI 状态：未找到（点击右侧按钮自动获取）", COL_WARN_FG)
        };
        draw_rect_text(
            hdc,
            npi_txt,
            RECT { left: c3.left + cp, top: c3.top + s(38), right: c3.right - cp - s(184), bottom: c3.top + s(62) },
            self.fonts.small_bold,
            npi_col,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );
        draw_rect_text(
            hdc,
            "已配置程序规则（点击列表项可快速回填到上方输入框）：",
            RECT { left: c3.left + cp, top: c3.top + s(136), right: c3.right - cp, bottom: c3.top + s(154) },
            self.fonts.small,
            COL_TEXT_MUTED,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );
    }

    unsafe fn paint_apps_toolbar(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let sel = self.selected_app_count();
        draw_rect_text(
            hdc,
            &format!("已选 {sel} / {APP_COUNT} 款"),
            RECT {
                left: self.layout.content_x + s(300),
                top: self.layout.toolbar_y,
                right: self.layout.content_x + self.layout.content_w - s(4),
                bottom: self.layout.toolbar_y + self.layout.toolbar_h,
            },
            self.fonts.small_bold,
            if sel > 0 { COL_TEXT_SUB } else { COL_FAIL_FG },
            (DT_RIGHT | DT_VCENTER | DT_SINGLELINE).0,
        );
    }

    unsafe fn paint_apps_grid(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let icon_sz = s(38);
        for i in 0..APP_COUNT {
            let rc = self.layout.app_cards[i];
            let app = &APPS[i];
            let checked = is_checked(self.app_checks[i]);
            fill_round_rect(
                hdc,
                rc,
                s(18),
                COL_SURFACE,
                Some(if checked { COL_ACCENT } else { COL_BORDER }),
            );

            let ix = rc.left + s(32);
            let iy = rc.top + ((rc.bottom - rc.top) - icon_sz) / 2;
            draw_icon(hdc, self.app_icons[i], ix, iy, icon_sz);

            let tx = ix + icon_sz + s(9);
            let tr = rc.right - s(106);
            draw_rect_text(
                hdc,
                app.name,
                RECT { left: tx, top: rc.top + s(11), right: tr, bottom: rc.top + s(30) },
                self.fonts.body_bold,
                COL_TEXT,
                (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
            );
            if self.app_installed[i] {
                let prc = RECT {
                    left: tx,
                    top: rc.top + s(32),
                    right: (tx + s(46)).min(tr),
                    bottom: rc.top + s(48),
                };
                fill_round_rect(hdc, prc, s(16), COL_OK_BG, None);
                draw_rect_text(
                    hdc,
                    "已安装",
                    prc,
                    self.fonts.small_bold,
                    COL_OK_FG,
                    (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
                );
            } else {
                draw_rect_text(
                    hdc,
                    app.tag,
                    RECT { left: tx, top: rc.top + s(30), right: tr, bottom: rc.top + s(48) },
                    self.fonts.small,
                    COL_TEXT_MUTED,
                    (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
                );
            }
        }
    }

    unsafe fn paint_action_card(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let rc = self.layout.action_card;
        fill_round_rect(hdc, rc, s(18), COL_SURFACE, Some(COL_BORDER));
        let pad = s(14);

        let (ok, skip, issue) = self.summary_counts();
        let (headline, headline_color, pct) = if self.running {
            let p = if self.job_total > 0 {
                (self.job_done * 100 / self.job_total).min(99)
            } else {
                0
            };
            let title = if !self.job_label.is_empty() {
                self.job_label.clone()
            } else if let Some(idx) = self.current_step {
                format!("正在执行 · 第 {} 项", idx + 1)
            } else {
                "正在执行...".to_string()
            };
            (title, COL_ACCENT, p)
        } else if self.page == Page::Optimize && self.job_total > 0 && self.job_done == self.job_total {
            if issue > 0 {
                (format!("执行结束（{issue} 项需注意）"), COL_WARN_FG, 100)
            } else {
                ("全部执行完成".to_string(), COL_OK_FG, 100)
            }
        } else {
            match self.page {
                Page::Optimize => ("系统优化 · 就绪".to_string(), COL_TEXT, 0),
                Page::Tools => ("实用工具 · 就绪".to_string(), COL_TEXT, 0),
                Page::Apps => ("软件安装 · 就绪".to_string(), COL_TEXT, 0),
            }
        };

        draw_rect_text(
            hdc,
            &headline,
            RECT { left: rc.left + pad, top: rc.top + s(13), right: rc.right - s(64), bottom: rc.top + s(35) },
            self.fonts.section,
            headline_color,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );
        draw_rect_text(
            hdc,
            &format!("{pct}%"),
            RECT { left: rc.right - s(64), top: rc.top + s(13), right: rc.right - pad, bottom: rc.top + s(35) },
            self.fonts.section,
            if pct == 100 && issue == 0 {
                COL_OK_FG
            } else if self.running {
                COL_ACCENT
            } else {
                COL_TEXT_MUTED
            },
            (DT_RIGHT | DT_VCENTER | DT_SINGLELINE).0,
        );

        let stats = match self.page {
            Page::Optimize => format!("已选 {} · 完成 {ok} · 跳过 {skip} · 提示 {issue}", self.selected_opt_count()),
            Page::Tools => if self.npi_ready {
                "NPI 已就绪 · 日志输出在下方".to_string()
            } else {
                "点击左侧工具开始 · 输出见下方日志".to_string()
            },
            Page::Apps => format!(
                "已选 {} / {APP_COUNT} · 本地已装 {} 款",
                self.selected_app_count(),
                self.app_installed.iter().filter(|&&v| v).count()
            ),
        };
        draw_rect_text(
            hdc,
            &stats,
            RECT { left: rc.left + pad, top: rc.top + s(35), right: rc.right - pad, bottom: rc.top + s(53) },
            self.fonts.small,
            COL_TEXT_SUB,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );

        let tr = self.layout.progress_rect;
        let cap = (tr.bottom - tr.top).max(s(8));
        fill_round_rect(hdc, tr, cap, COL_TRACK, None);
        let tw = tr.right - tr.left;
        let bar_color = if issue > 0 && !self.running && self.job_total > 0 && self.job_done == self.job_total {
            COL_WARN_FG
        } else if !self.running && self.job_total > 0 && self.job_done == self.job_total {
            COL_DOT_GREEN
        } else {
            COL_ACCENT
        };
        if self.running {
            let base = if self.job_total > 0 { self.job_done as f32 / self.job_total as f32 } else { 0.0 };
            let fw = (tw as f32 * (base + 0.08 / self.job_total.max(1) as f32)).round() as i32;
            let fw = fw.clamp(s(14), tw);
            fill_round_rect(hdc, RECT { left: tr.left, top: tr.top, right: tr.left + fw, bottom: tr.bottom }, cap, bar_color, None);
            let band = s(48).min(tw / 3);
            let span = (tw + band).max(1);
            let off = (self.anim_tick * s(6)) % span;
            let sl = (tr.left + off - band).max(tr.left);
            let sr = (tr.left + off).min(tr.right);
            if sr > sl + s(4) {
                fill_round_rect(hdc, RECT { left: sl, top: tr.top, right: sr, bottom: tr.bottom }, cap, COL_ACCENT_SHIMMER, None);
            }
        } else if self.job_total > 0 && self.job_done > 0 {
            let fw = ((tw * self.job_done as i32) / self.job_total as i32).clamp(s(8), tw);
            fill_round_rect(hdc, RECT { left: tr.left, top: tr.top, right: tr.left + fw, bottom: tr.bottom }, cap, bar_color, None);
        }
    }

    unsafe fn paint_log_card(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let rc = self.layout.log_card;
        // Authentic macOS dark Terminal / Xcode console chrome
        draw_card_frame(
            hdc,
            rc,
            s(18),
            self.layout.log_hdr_h,
            COL_LOG_HDR,
            COL_LOG_BG,
            COL_LOG_BORDER,
            COL_LOG_BORDER,
        );

        let cy = rc.top + self.layout.log_hdr_h / 2;
        let dot_d = s(9);
        fill_dot(hdc, rc.left + s(16), cy, dot_d, COL_TRAFFIC_RED);
        fill_dot(hdc, rc.left + s(30), cy, dot_d, COL_TRAFFIC_YELLOW);
        fill_dot(hdc, rc.left + s(44), cy, dot_d, if self.running { COL_ACCENT_SHIMMER } else { COL_TRAFFIC_GREEN });

        let (lines, warns, errs) = logger::stats();
        let meta = if errs > 0 {
            format!("日志 · {lines}行 / {errs}错")
        } else if warns > 0 {
            format!("日志 · {lines}行 / {warns}警")
        } else {
            format!("日志 · {lines}行")
        };
        let meta_col = if errs > 0 {
            COL_LOG_RED
        } else if warns > 0 {
            COL_LOG_AMBER
        } else {
            COL_LOG_TEXT
        };
        draw_rect_text(
            hdc,
            &meta,
            RECT { left: rc.left + s(58), top: rc.top, right: rc.right - s(190), bottom: rc.top + self.layout.log_hdr_h },
            self.fonts.small_bold,
            meta_col,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );
    }

    unsafe fn draw_owner_button(&self, dis: &DRAWITEMSTRUCT) {
        let id = dis.CtlID as i32;
        let rc = dis.rcItem;
        let disabled = (dis.itemState.0 & ODS_DISABLED.0) != 0;
        let pressed = (dis.itemState.0 & ODS_SELECTED.0) != 0;
        let hovered = !disabled && is_btn_hovered(dis.hwndItem);
        let d = self.dpi;
        let s = |v: i32| sc(v, d);

        // macOS System Settings sidebar navigation pill (solid Apple Blue active state)
        if (ID_NAV_OPT..=ID_NAV_APPS).contains(&id) {
            let active = (id == ID_NAV_OPT && self.page == Page::Optimize)
                || (id == ID_NAV_TOOLS && self.page == Page::Tools)
                || (id == ID_NAV_APPS && self.page == Page::Apps);
            FillRect(dis.hDC, &rc, self.brushes.sidebar);
            if active {
                fill_round_rect(dis.hDC, rc, s(14), COL_ACCENT, None);
            } else if pressed {
                fill_round_rect(dis.hDC, rc, s(14), COL_BTN_PRESS, None);
            } else if hovered {
                fill_round_rect(dis.hDC, rc, s(14), COL_SIDEBAR_HOVER, None);
            }
            let fg = if active { COL_SURFACE } else { COL_TEXT };
            let gx = rc.left + s(13);
            let glyph = match id {
                ID_NAV_OPT => "⚡",
                ID_NAV_TOOLS => "🛠",
                _ => "⬇",
            };
            draw_rect_text(
                dis.hDC,
                glyph,
                RECT { left: gx - s(2), top: rc.top, right: gx + s(18), bottom: rc.bottom },
                self.fonts.body,
                fg,
                (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
            );
            let label = get_text(dis.hwndItem);
            draw_rect_text(
                dis.hDC,
                &label,
                RECT { left: rc.left + s(35), top: rc.top, right: rc.right - s(8), bottom: rc.bottom },
                if active { self.fonts.body_bold } else { self.fonts.body },
                fg,
                (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
            );
            return;
        }

        let is_log_btn = id == ID_LOG_COPY || id == ID_LOG_EXPORT || id == ID_LOG_DIR || id == ID_LOG_CLEAR;
        let is_primary = id == ID_ONE_CLICK || id == ID_BSOD_SCAN || id == ID_REC_APPLY;
        let is_danger = id == ID_NPI_DISABLE;
        let is_on_bg = id == ID_SELECT_ALL || id == ID_SELECT_NONE || id == ID_SELECT_SYSTEM || id == ID_APP_ALL || id == ID_APP_NONE;
        let bg_brush = if is_log_btn {
            self.brushes.log_hdr
        } else if is_on_bg {
            self.brushes.bg
        } else {
            self.brushes.surface
        };
        FillRect(dis.hDC, &rc, bg_brush);

        let (bg, border, fg, font, radius) = if is_log_btn {
            if disabled {
                (COL_LOG_HDR, Some(COL_LOG_BORDER), COL_LOG_TIME, self.fonts.small_bold, s(10))
            } else if pressed {
                (COL_LOG_BTN_PRESS, Some(COL_LOG_BTN_BORDER), COL_SURFACE, self.fonts.small_bold, s(10))
            } else if hovered {
                (COL_LOG_BTN_HOVER, Some(COL_LOG_BTN_BORDER), COL_SURFACE, self.fonts.small_bold, s(10))
            } else {
                (COL_LOG_BTN_BG, Some(COL_LOG_BTN_BORDER), COL_LOG_TEXT, self.fonts.small_bold, s(10))
            }
        } else if is_primary {
            let f = if id == ID_ONE_CLICK { self.fonts.cta } else { self.fonts.small_bold };
            let r = if id == ID_ONE_CLICK { s(16) } else { s(12) };
            if disabled {
                (COL_ACCENT_DISABLED, None, COL_SURFACE, f, r)
            } else if pressed {
                (COL_ACCENT_PRESS, None, COL_SURFACE, f, r)
            } else if hovered {
                (COL_ACCENT_HOVER, None, COL_SURFACE, f, r)
            } else {
                (COL_ACCENT, None, COL_SURFACE, f, r)
            }
        } else if is_danger && !disabled {
            let b = if pressed || hovered { COL_DANGER_HOVER } else { COL_DANGER_BG };
            (b, Some(COL_DANGER_BORDER), COL_DANGER_FG, self.fonts.small_bold, s(12))
        } else if disabled {
            (COL_IDLE_BG, Some(COL_DIVIDER), COL_BTN_DISABLED_TEXT, self.fonts.small_bold, s(11))
        } else if pressed {
            (COL_BTN_PRESS, Some(COL_BTN_BORDER_HOVER), COL_TEXT, self.fonts.small_bold, s(11))
        } else if hovered {
            (COL_BTN_HOVER, Some(COL_BTN_BORDER_HOVER), COL_TEXT, self.fonts.small_bold, s(11))
        } else {
            (COL_BTN_BG, Some(COL_BTN_BORDER), COL_TEXT, self.fonts.small_bold, s(11))
        };

        fill_round_rect(dis.hDC, rc, radius, bg, border);
        let label = get_text(dis.hwndItem);
        draw_rect_text(dis.hDC, &label, rc, font, fg, (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0);
    }
}

// ---------------------------------------------------------------- background workers

fn post_event(hwnd: HWND, ev: UiEvent) {
    if let Some(tx) = EVENT_TX.get() {
        let _ = tx.send(ev);
    }
    unsafe {
        let _ = PostMessageW(hwnd, WM_APP_UPDATE, WPARAM(0), LPARAM(0));
    }
}

fn begin_busy(label: &str, total: usize) -> Option<usize> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        let log_t = APP.with(|cell| cell.try_borrow().ok().and_then(|g| g.as_ref().map(|a| a.log_target())));
        if let Some(t) = log_t {
            unsafe { append_log_detached(t, "已有任务正在运行，请等待完成后再操作。"); }
        }
        return None;
    }
    let snap = APP.with(|cell| {
        if let Ok(mut g) = cell.try_borrow_mut() {
            if let Some(app) = g.as_mut() {
                app.running = true;
                app.job_total = total;
                app.job_done = 0;
                app.job_label = label.to_string();
                app.anim_tick = 0;
                return Some(app.refresh_snapshot());
            }
        }
        None
    });
    match snap {
        Some(s) => {
            unsafe {
                apply_refresh_detached(&s);
                SetTimer(s.handles.hwnd, TIMER_ANIM_ID, 40, None);
            }
            Some(s.handles.hwnd.0 as usize)
        }
        None => {
            RUNNING.store(false, Ordering::SeqCst);
            None
        }
    }
}

fn start_opt_job(steps: Vec<usize>, nvidia_app: bool) {
    let Some(hwnd_val) = begin_busy("正在执行优化...", steps.len()) else {
        return;
    };
    let snap = APP.with(|cell| {
        if let Ok(mut g) = cell.try_borrow_mut() {
            if let Some(app) = g.as_mut() {
                for &idx in &steps {
                    app.states[idx] = StepState::Queued;
                }
                return Some(app.refresh_snapshot());
            }
        }
        None
    });
    if let Some(s) = snap {
        unsafe { apply_refresh_detached(&s); }
    }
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
    let Some(hwnd_val) = begin_busy(label, 1) else {
        return;
    };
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
    let Some(hwnd_val) = begin_busy(&format!("正在下载安装 ({total} 款)..."), total) else {
        return;
    };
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

// ---------------------------------------------------------------- window procedure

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
                let cap_col = COL_BG;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_CAPTION_COLOR,
                    &cap_col as *const _ as *const _,
                    std::mem::size_of_val(&cap_col) as u32,
                );
                let cap_txt = COL_TEXT;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_TEXT_COLOR,
                    &cap_txt as *const _ as *const _,
                    std::mem::size_of_val(&cap_txt) as u32,
                );
                let dpi = {
                    let d = GetDpiForWindow(hwnd);
                    if d == 0 { 96 } else { d }
                };
                let fonts = Fonts::create(dpi);
                let brushes = Brushes::create();
                let app_icons = create_app_icon_bitmaps();
                let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
                let rich_ok = LoadLibraryW(w!("Msftedit.dll")).is_ok();
                let z = WINDOW_EX_STYLE(0);
                let edit_ex = WS_EX_CLIENTEDGE;

                let btn = |txt, id, font| {
                    create_control(w!("BUTTON"), txt, WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP, z, hwnd, id, instance, font, true)
                };
                let chk = |txt, id, font| {
                    create_control(w!("BUTTON"), txt, WINDOW_STYLE(BS_AUTOCHECKBOX as u32) | WS_TABSTOP, z, hwnd, id, instance, font, false)
                };

                let nav_btns = [
                    btn("系统优化", ID_NAV_OPT, fonts.body_bold),
                    btn("实用工具", ID_NAV_TOOLS, fonts.body_bold),
                    btn("软件安装", ID_NAV_APPS, fonts.body_bold),
                ];

                // Page 0
                let btn_all = btn("全选", ID_SELECT_ALL, fonts.small_bold);
                let btn_none = btn("全不选", ID_SELECT_NONE, fonts.small_bold);
                let btn_sys = btn("仅系统项", ID_SELECT_SYSTEM, fonts.small_bold);
                let mut checks = [HWND::default(); STEP_COUNT];
                let mut exec_btns = [HWND::default(); STEP_COUNT];
                for i in 0..STEP_COUNT {
                    checks[i] = chk(STEP_META[i].label, ID_CHECK_BASE + i as i32, fonts.body);
                    // All optimization items (1-15) checked by default
                    set_checked(checks[i], true);
                    exec_btns[i] = btn("执行", ID_EXEC_BASE + i as i32, fonts.small_bold);
                }
                let nvidia_app = chk("包含 NVIDIA App（取消勾选则尝试卸载驱动包带入版本）", ID_NVIDIA_APP, fonts.small);
                set_checked(nvidia_app, true);

                // Page 1
                let btn_bsod_scan = btn("开始蓝屏分析", ID_BSOD_SCAN, fonts.small_bold);
                let btn_bsod_open = btn("打开 Minidump 目录", ID_BSOD_OPEN, fonts.small_bold);

                let edit_rec_target = create_control(
                    w!("EDIT"),
                    "",
                    WINDOW_STYLE(ES_AUTOHSCROLL as u32) | WS_TABSTOP,
                    edit_ex,
                    hwnd,
                    ID_REC_EDIT,
                    instance,
                    fonts.body,
                    false,
                );
                let btn_rec_browse = btn("浏览目录", ID_REC_BROWSE, fonts.small_bold);
                let chk_rec_move = chk("同时迁移已有录制文件 (MOV)", ID_REC_MOVE, fonts.small);
                set_checked(chk_rec_move, true);
                let chk_rec_temp = chk("同步修改 Temp 缓存目录", ID_REC_TEMP, fonts.small);
                set_checked(chk_rec_temp, true);
                let btn_rec_apply = btn("开始迁移路径", ID_REC_APPLY, fonts.small_bold);
                let btn_rec_refresh = btn("刷新路径", ID_REC_REFRESH, fonts.small_bold);

                let btn_npi_dl = btn(if tools::has_embedded_npi() { "释放 NPI" } else { "下载 NPI" }, ID_NPI_DOWNLOAD, fonts.small_bold);
                let btn_npi_open = btn("打开 NPI", ID_NPI_OPEN, fonts.small_bold);
                let edit_npi_exe = create_control(
                    w!("EDIT"),
                    "",
                    WINDOW_STYLE(ES_AUTOHSCROLL as u32) | WS_TABSTOP,
                    edit_ex,
                    hwnd,
                    ID_NPI_EXE_EDIT,
                    instance,
                    fonts.body,
                    false,
                );
                let btn_npi_browse = btn("选择 EXE", ID_NPI_BROWSE, fonts.small_bold);
                let btn_npi_scan = btn("扫描运行程序", ID_NPI_SCAN, fonts.small_bold);
                let btn_npi_disable = btn("关闭覆盖层", ID_NPI_DISABLE, fonts.small_bold);
                let btn_npi_whitelist = btn("开启白名单", ID_NPI_WHITELIST, fonts.small_bold);
                let btn_npi_default = btn("恢复默认", ID_NPI_DEFAULT, fonts.small_bold);
                let list_npi_rules = create_control(
                    w!("LISTBOX"),
                    "",
                    WINDOW_STYLE(LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32) | WS_VSCROLL | WS_BORDER | WS_TABSTOP,
                    z,
                    hwnd,
                    ID_NPI_LIST,
                    instance,
                    fonts.small,
                    false,
                );

                // Page 2
                let btn_app_all = btn("全选", ID_APP_ALL, fonts.small_bold);
                let btn_app_none = btn("全不选", ID_APP_NONE, fonts.small_bold);
                let chk_app_silent = chk("支持时静默安装", ID_APP_SILENT, fonts.small);
                let mut app_checks = [HWND::default(); APP_COUNT];
                let mut app_install_btns = [HWND::default(); APP_COUNT];
                let mut app_site_btns = [HWND::default(); APP_COUNT];
                for i in 0..APP_COUNT {
                    app_checks[i] = chk("", ID_APP_CHECK_BASE + i as i32, fonts.body);
                    app_install_btns[i] = btn("安装", ID_APP_INSTALL_BASE + i as i32, fonts.small_bold);
                    app_site_btns[i] = btn("官网", ID_APP_SITE_BASE + i as i32, fonts.small);
                }

                // Right persistent column
                let btn_cta = btn("一键优化（执行 15 项）", ID_ONE_CLICK, fonts.cta);
                let btn_copy = btn("复制", ID_LOG_COPY, fonts.small_bold);
                let btn_export = btn("导出", ID_LOG_EXPORT, fonts.small_bold);
                let btn_log_dir = btn("目录", ID_LOG_DIR, fonts.small_bold);
                let btn_clear = btn("清空", ID_LOG_CLEAR, fonts.small_bold);
                let log_class = if rich_ok { w!("RICHEDIT50W") } else { w!("EDIT") };
                let log = create_control(
                    log_class,
                    "",
                    WINDOW_STYLE(ES_MULTILINE as u32 | ES_READONLY as u32 | ES_AUTOVSCROLL as u32) | WS_VSCROLL,
                    z,
                    hwnd,
                    ID_LOG,
                    instance,
                    fonts.log,
                    false,
                );
                if rich_ok {
                    SendMessageW(log, EM_SETBKGNDCOLOR, WPARAM(0), LPARAM(COL_LOG_BG.0 as isize));
                    SendMessageW(log, EM_EXLIMITTEXT, WPARAM(0), LPARAM(0));
                } else {
                    SendMessageW(log, EM_SETLIMITTEXT, WPARAM(0), LPARAM(0));
                }

                let mut state = AppState {
                    hwnd,
                    dpi,
                    rich_edit: rich_ok,
                    page: Page::Optimize,
                    fonts,
                    brushes,
                    layout: Layout::default(),
                    app_icons,
                    nav_btns,
                    checks,
                    exec_btns,
                    nvidia_app,
                    btn_all,
                    btn_none,
                    btn_sys,
                    states: [StepState::Idle; STEP_COUNT],
                    bsod_status: tools::bsod_quick_status(),
                    btn_bsod_scan,
                    btn_bsod_open,
                    rec_current_path: "正在读取...".to_string(),
                    edit_rec_target,
                    btn_rec_browse,
                    chk_rec_move,
                    chk_rec_temp,
                    btn_rec_apply,
                    btn_rec_refresh,
                    npi_ready: tools::find_npi_exe().is_some() || tools::has_embedded_npi(),
                    btn_npi_dl,
                    btn_npi_open,
                    edit_npi_exe,
                    btn_npi_browse,
                    btn_npi_scan,
                    btn_npi_disable,
                    btn_npi_whitelist,
                    btn_npi_default,
                    list_npi_rules,
                    npi_rules: Vec::new(),
                    app_checks,
                    app_install_btns,
                    app_site_btns,
                    app_installed: [false; APP_COUNT],
                    btn_app_all,
                    btn_app_none,
                    chk_app_silent,
                    btn_cta,
                    btn_copy,
                    btn_export,
                    btn_log_dir,
                    btn_clear,
                    log,
                    running: false,
                    job_total: 0,
                    job_done: 0,
                    job_label: String::new(),
                    current_step: None,
                    anim_tick: 0,
                };

                state.reload_npi_rules();
                let mut cr = RECT::default();
                let _ = GetClientRect(hwnd, &mut cr);
                state.compute_and_apply_layout(cr.right - cr.left, cr.bottom - cr.top);
                state.apply_page_visibility();
                state.append_log("就绪。左侧可切换「系统优化」「实用工具」「软件安装」三个功能页。");
                state.append_log(&format!("诊断日志自动保存至: {}", logger::current_log_path().display()));
                state.append_log("提示：本工具以管理员权限运行；未真机测试，重要数据请先备份。");
                state.refresh_controls();

                APP.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        *g = Some(state);
                    }
                });
                logger::write_trace(Level::Info, "UI WM_CREATE 完成，启动后台环境探测线程");

                // Background non-blocking initial probes (system snapshot + recording path + installed apps)
                let hwnd_val = hwnd.0 as usize;
                std::thread::spawn(move || {
                    let h = HWND(hwnd_val as *mut _);
                    let snap = logger::collect_system_snapshot(tasks::ps);
                    for line in snap {
                        logger::write_trace(Level::Info, &line);
                    }
                    let rec = tools::get_nvidia_recording_path();
                    logger::write_trace(Level::Info, &format!("NVIDIA 录制路径: {rec}"));
                    post_event(h, UiEvent::RecPath(rec));
                    let mut installed = [false; APP_COUNT];
                    for i in 0..APP_COUNT {
                        installed[i] = apps::is_app_installed(i);
                    }
                    logger::write_trace(Level::Info, "后台已安装软件探测完成");
                    post_event(h, UiEvent::AppsInstalled(installed));
                });

                LRESULT(0)
            }
            WM_SIZE => {
                let cw = (lparam.0 & 0xffff) as i16 as i32;
                let ch = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                if cw > 0 && ch > 0 {
                    let plan = APP.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| {
                            g.as_ref().map(|app| {
                                let (layout, moves, inner_rc) = app.compute_layout(cw, ch);
                                (layout, moves, inner_rc, app.log)
                            })
                        })
                    });
                    if let Some((layout, moves, inner_rc, log_hwnd)) = plan {
                        APP.with(|cell| {
                            if let Ok(mut g) = cell.try_borrow_mut() {
                                if let Some(app) = g.as_mut() {
                                    app.layout = layout;
                                }
                            }
                        });
                        apply_layout_moves(&moves, log_hwnd, inner_rc);
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
                LRESULT(0)
            }
            WM_GETMINMAXINFO => {
                let mmi = lparam.0 as *mut MINMAXINFO;
                if !mmi.is_null() {
                    let dpi = {
                        let d = GetDpiForWindow(hwnd);
                        if d == 0 { 96 } else { d }
                    };
                    let mut rc = RECT { left: 0, top: 0, right: sc(MIN_CLIENT_W, dpi), bottom: sc(MIN_CLIENT_H, dpi) };
                    let _ = AdjustWindowRectExForDpi(&mut rc, WS_OVERLAPPEDWINDOW, false, WINDOW_EX_STYLE(0), dpi);
                    (*mmi).ptMinTrackSize = POINT { x: rc.right - rc.left, y: rc.bottom - rc.top };
                }
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let new_dpi = (wparam.0 & 0xffff) as u32;
                let suggested = lparam.0 as *const RECT;
                let new_fonts = Fonts::create(new_dpi);
                let swap = APP.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(app) = g.as_mut() {
                            app.dpi = new_dpi;
                            let old_fonts = app.fonts;
                            app.fonts = new_fonts;
                            return Some((old_fonts, app.handles()));
                        }
                    }
                    None
                });
                if let Some((mut old_fonts, handles)) = swap {
                    apply_fonts_detached(new_fonts, &handles);
                    old_fonts.destroy();
                    if !suggested.is_null() {
                        let r = *suggested;
                        let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                    let mut cr = RECT::default();
                    let _ = GetClientRect(hwnd, &mut cr);
                    let plan = APP.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| {
                            g.as_ref().map(|app| {
                                let (layout, moves, inner_rc) = app.compute_layout(cr.right - cr.left, cr.bottom - cr.top);
                                (layout, moves, inner_rc, app.log)
                            })
                        })
                    });
                    if let Some((layout, moves, inner_rc, log_hwnd)) = plan {
                        APP.with(|cell| {
                            if let Ok(mut g) = cell.try_borrow_mut() {
                                if let Some(app) = g.as_mut() {
                                    app.layout = layout;
                                }
                            }
                        });
                        apply_layout_moves(&moves, log_hwnd, inner_rc);
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                } else {
                    let mut f = new_fonts;
                    f.destroy();
                }
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                APP.with(|cell| {
                    if let Ok(g) = cell.try_borrow() {
                        if let Some(app) = g.as_ref() {
                            app.paint(hdc);
                        }
                    }
                });
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_CTLCOLORSTATIC => {
                let hdc = HDC(wparam.0 as *mut _);
                let ctrl = HWND(lparam.0 as *mut _);
                let ret = APP.with(|cell| {
                    let g = cell.try_borrow().ok()?;
                    let app = g.as_ref()?;
                    if ctrl == app.log && !app.rich_edit {
                        SetTextColor(hdc, COL_LOG_TEXT);
                        SetBkColor(hdc, COL_LOG_BG);
                        return Some(LRESULT(app.brushes.log_bg.0 as isize));
                    }
                    if ctrl == app.chk_app_silent {
                        SetTextColor(hdc, COL_TEXT_SUB);
                        SetBkColor(hdc, COL_BG);
                        SetBkMode(hdc, OPAQUE);
                        return Some(LRESULT(app.brushes.bg.0 as isize));
                    }
                    if let Some(idx) = (0..STEP_COUNT).find(|&i| app.checks[i] == ctrl) {
                        if app.states[idx] == StepState::Running {
                            SetTextColor(hdc, COL_RUN_FG);
                            SetBkColor(hdc, COL_ACCENT_SOFT);
                            SetBkMode(hdc, OPAQUE);
                            return Some(LRESULT(app.brushes.accent_soft.0 as isize));
                        }
                    }
                    SetTextColor(hdc, if ctrl == app.nvidia_app || ctrl == app.chk_rec_move || ctrl == app.chk_rec_temp { COL_TEXT_SUB } else { COL_TEXT });
                    SetBkColor(hdc, COL_SURFACE);
                    SetBkMode(hdc, OPAQUE);
                    Some(LRESULT(app.brushes.surface.0 as isize))
                });
                ret.unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
            }
            WM_CTLCOLORBTN => {
                let ret = APP.with(|cell| {
                    cell.try_borrow()
                        .ok()
                        .and_then(|g| g.as_ref().map(|app| LRESULT(app.brushes.surface.0 as isize)))
                });
                ret.unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
            }
            WM_DRAWITEM => {
                let dis = lparam.0 as *const DRAWITEMSTRUCT;
                if !dis.is_null() {
                    APP.with(|cell| {
                        if let Ok(g) = cell.try_borrow() {
                            if let Some(app) = g.as_ref() {
                                app.draw_owner_button(&*dis);
                            }
                        }
                    });
                    return LRESULT(1);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_TIMER => {
                if wparam.0 == TIMER_ANIM_ID {
                    let rect = APP.with(|cell| {
                        if let Ok(mut g) = cell.try_borrow_mut() {
                            if let Some(app) = g.as_mut() {
                                if app.running {
                                    app.anim_tick = app.anim_tick.wrapping_add(1);
                                    return Some(app.layout.progress_rect);
                                }
                            }
                        }
                        None
                    });
                    if let Some(rc) = rect {
                        let _ = InvalidateRect(hwnd, Some(&rc), false);
                    }
                }
                LRESULT(0)
            }
            WM_APP_UPDATE => {
                // Step 1: Drain queued worker events with no APP borrow held.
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

                // Step 2: Apply pure state mutations only, collect deferred Win32 actions.
                let mut pending_logs: Vec<String> = Vec::new();
                let mut kill_timer = false;
                let mut reload_npi = false;
                let mut changed = false;
                let (log_target, refresh_snap, npi_list_and_rules) = APP.with(|cell| {
                    let mut lt = None;
                    let mut rs = None;
                    let mut nr = None;
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(app) = g.as_mut() {
                            for ev in events {
                                match ev {
                                    UiEvent::Log(line) => pending_logs.push(line),
                                    UiEvent::StepStart(idx) => {
                                        app.current_step = Some(idx);
                                        app.states[idx] = StepState::Running;
                                        app.job_label = format!("正在执行 · 第 {} 项", idx + 1);
                                        changed = true;
                                    }
                                    UiEvent::StepDone { step_idx, outcome } => {
                                        app.states[step_idx] = StepState::Done(outcome);
                                        app.job_done += 1;
                                        changed = true;
                                    }
                                    UiEvent::JobDone => {
                                        app.running = false;
                                        app.current_step = None;
                                        app.job_label.clear();
                                        kill_timer = true;
                                        let (ok, skip, issue) = app.summary_counts();
                                        pending_logs.push(format!("全部完成：成功 {ok}，跳过 {skip}，异常/提示 {issue}。"));
                                        changed = true;
                                    }
                                    UiEvent::BsodStatus(s) => {
                                        app.bsod_status = s;
                                        changed = true;
                                    }
                                    UiEvent::RecPath(p) => {
                                        app.rec_current_path = p;
                                        changed = true;
                                    }
                                    UiEvent::NpiChanged => {
                                        app.npi_ready = tools::find_npi_exe().is_some() || tools::has_embedded_npi();
                                        reload_npi = true;
                                        changed = true;
                                    }
                                    UiEvent::AppsInstalled(arr) => {
                                        app.app_installed = arr;
                                        changed = true;
                                    }
                                    UiEvent::AppProgress { done, total } => {
                                        app.job_done = done;
                                        app.job_total = total;
                                        app.job_label = format!("正在安装 ({}/{total})", (done + 1).min(total));
                                        changed = true;
                                    }
                                    UiEvent::ToolDone(msg) => {
                                        app.running = false;
                                        app.job_done = app.job_total;
                                        app.job_label.clear();
                                        kill_timer = true;
                                        if !msg.is_empty() {
                                            pending_logs.push(msg);
                                        }
                                        changed = true;
                                    }
                                }
                            }
                            if reload_npi {
                                app.npi_rules = tools::load_overlay_rules();
                                nr = Some((app.list_npi_rules, app.npi_rules.clone()));
                            }
                            if !pending_logs.is_empty() {
                                lt = Some(app.log_target());
                            }
                            if changed {
                                rs = Some(app.refresh_snapshot());
                            }
                        }
                    } else {
                        logger::write_trace(Level::Warn, "WM_APP_UPDATE: APP 暂时不可借用，已跳过本次 UI 刷新");
                    }
                    (lt, rs, nr)
                });

                // Step 3: Run all Win32 message-dispatching calls with ZERO RefCell borrow held!
                if kill_timer {
                    let _ = KillTimer(hwnd, TIMER_ANIM_ID);
                }
                if let Some((list_hwnd, rules)) = npi_list_and_rules {
                    reload_npi_rules_detached(list_hwnd, &rules);
                }
                if let Some(t) = log_target {
                    for line in pending_logs {
                        append_log_detached(t, &line);
                    }
                }
                if let Some(s) = refresh_snap {
                    apply_refresh_detached(&s);
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xffff) as i32;
                let code = ((wparam.0 >> 16) & 0xffff) as u32;

                if id == ID_NPI_LIST && code == LBN_SELCHANGE {
                    let info = APP.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| {
                            g.as_ref().map(|app| (app.list_npi_rules, app.edit_npi_exe, app.npi_rules.clone()))
                        })
                    });
                    if let Some((list_hwnd, edit_hwnd, rules)) = info {
                        let idx = SendMessageW(list_hwnd, LB_GETCURSEL, WPARAM(0), LPARAM(0)).0;
                        if idx >= 0 {
                            if let Some((exe, _)) = rules.get(idx as usize) {
                                set_text(edit_hwnd, exe);
                            }
                        }
                    }
                    return LRESULT(0);
                }

                if code == BN_CLICKED {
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

                    // Snapshot immutable handles & current page with zero Win32 calls inside borrow.
                    let ctx = APP.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| {
                            g.as_ref().map(|app| (app.handles(), app.log_target(), app.page))
                        })
                    });
                    let Some((handles, log_t, cur_page)) = ctx else {
                        return LRESULT(0);
                    };

                    let switch_to = |new_page: Page| {
                        let snap = APP.with(|cell| {
                            if let Ok(mut g) = cell.try_borrow_mut() {
                                if let Some(app) = g.as_mut() {
                                    if app.page != new_page {
                                        app.page = new_page;
                                        return Some(app.refresh_snapshot());
                                    }
                                }
                            }
                            None
                        });
                        if let Some(s) = snap {
                            apply_page_visibility_detached(new_page, &s.handles);
                            apply_refresh_detached(&s);
                            for b in s.handles.nav_btns {
                                let _ = InvalidateRect(b, None, false);
                            }
                        }
                    };

                    let refresh_now = || {
                        let snap = APP.with(|cell| {
                            cell.try_borrow().ok().and_then(|g| g.as_ref().map(|a| a.refresh_snapshot()))
                        });
                        if let Some(s) = snap {
                            apply_refresh_detached(&s);
                        }
                    };

                    let mut act = Action::None;
                    match id {
                        ID_NAV_OPT => switch_to(Page::Optimize),
                        ID_NAV_TOOLS => switch_to(Page::Tools),
                        ID_NAV_APPS => switch_to(Page::Apps),

                        ID_ONE_CLICK => match cur_page {
                            Page::Optimize => {
                                let steps: Vec<usize> = (0..STEP_COUNT).filter(|&i| is_checked(handles.checks[i])).collect();
                                if steps.is_empty() {
                                    append_log_detached(log_t, "请至少勾选一项后再点击「一键优化」。");
                                } else {
                                    act = Action::Opt(steps, is_checked(handles.nvidia_app));
                                }
                            }
                            Page::Tools => act = Action::BsodScan,
                            Page::Apps => {
                                let idxs: Vec<usize> = (0..APP_COUNT).filter(|&i| is_checked(handles.app_checks[i])).collect();
                                if idxs.is_empty() {
                                    append_log_detached(log_t, "请至少勾选一款软件后再点击批量安装。");
                                } else {
                                    act = Action::AppsBatch(idxs, is_checked(handles.chk_app_silent));
                                }
                            }
                        },
                        ID_SELECT_ALL => {
                            for i in 0..STEP_COUNT { set_checked(handles.checks[i], true); }
                            refresh_now();
                        }
                        ID_SELECT_NONE => {
                            for i in 0..STEP_COUNT { set_checked(handles.checks[i], false); }
                            refresh_now();
                        }
                        ID_SELECT_SYSTEM => {
                            for i in 0..STEP_COUNT { set_checked(handles.checks[i], i < 8); }
                            refresh_now();
                        }
                        ID_LOG_COPY => act = Action::CopyLog,
                        ID_LOG_EXPORT => act = Action::ExportLog,
                        ID_LOG_DIR => act = Action::OpenLogDir,
                        ID_LOG_CLEAR => act = Action::ClearLog,

                        // Page 1
                        ID_BSOD_SCAN => act = Action::BsodScan,
                        ID_BSOD_OPEN => act = Action::OpenMinidump,
                        ID_REC_BROWSE => act = Action::BrowseRec,
                        ID_REC_REFRESH => act = Action::RecRefresh,
                        ID_REC_APPLY => {
                            act = Action::RecMigrate(
                                get_text(handles.edit_rec_target),
                                is_checked(handles.chk_rec_move),
                                is_checked(handles.chk_rec_temp),
                            );
                        }
                        ID_NPI_DOWNLOAD => act = Action::NpiDownload,
                        ID_NPI_OPEN => act = Action::OpenNpiGui,
                        ID_NPI_BROWSE => act = Action::BrowseExe,
                        ID_NPI_SCAN => act = Action::NpiScan,
                        ID_NPI_DISABLE => act = Action::NpiApply(get_text(handles.edit_npi_exe), OverlayMode::Disable),
                        ID_NPI_WHITELIST => act = Action::NpiApply(get_text(handles.edit_npi_exe), OverlayMode::Whitelist),
                        ID_NPI_DEFAULT => act = Action::NpiApply(get_text(handles.edit_npi_exe), OverlayMode::Default),

                        // Page 2
                        ID_APP_ALL => {
                            for i in 0..APP_COUNT { set_checked(handles.app_checks[i], true); }
                            refresh_now();
                        }
                        ID_APP_NONE => {
                            for i in 0..APP_COUNT { set_checked(handles.app_checks[i], false); }
                            refresh_now();
                        }
                        x if (ID_APP_CHECK_BASE..ID_APP_CHECK_BASE + APP_COUNT as i32).contains(&x) => {
                            refresh_now();
                        }
                        x if (ID_APP_INSTALL_BASE..ID_APP_INSTALL_BASE + APP_COUNT as i32).contains(&x) => {
                            let idx = (x - ID_APP_INSTALL_BASE) as usize;
                            act = Action::AppsBatch(vec![idx], is_checked(handles.chk_app_silent));
                        }
                        x if (ID_APP_SITE_BASE..ID_APP_SITE_BASE + APP_COUNT as i32).contains(&x) => {
                            let idx = (x - ID_APP_SITE_BASE) as usize;
                            act = Action::OpenAppSite(idx);
                        }

                        x if (ID_CHECK_BASE..ID_CHECK_BASE + STEP_COUNT as i32).contains(&x) => refresh_now(),
                        x if (ID_EXEC_BASE..ID_EXEC_BASE + STEP_COUNT as i32).contains(&x) => {
                            act = Action::Opt(vec![(x - ID_EXEC_BASE) as usize], is_checked(handles.nvidia_app));
                        }
                        _ => {}
                    }

                    match act {
                        Action::None => {}
                        Action::CopyLog => {
                            let t = logger::full_export_text();
                            if copy_to_clipboard(hwnd, &t) {
                                append_log_detached(
                                    log_t,
                                    &format!("✔ 已复制完整诊断日志到剪贴板（{} 字节，含系统信息与命令追踪）。", t.len()),
                                );
                            } else {
                                append_log_detached(log_t, "✘ 复制日志失败：无法打开剪贴板。");
                            }
                        }
                        Action::ExportLog => {
                            let default_name = logger::default_export_filename();
                            if let Some(dest) = pick_save_log_file(hwnd, &default_name) {
                                match logger::export_to_file(std::path::Path::new(&dest)) {
                                    Ok(bytes) => append_log_detached(
                                        log_t,
                                        &format!("✔ 完整诊断日志已导出: {dest} ({bytes} 字节)"),
                                    ),
                                    Err(e) => append_log_detached(log_t, &format!("✘ 导出日志失败: {e}")),
                                }
                            }
                        }
                        Action::OpenLogDir => {
                            let dir = logger::current_logs_dir();
                            let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
                            append_log_detached(log_t, &format!("已打开日志目录: {}", dir.display()));
                        }
                        Action::ClearLog => clear_log_detached(log_t),
                        Action::OpenMinidump => {
                            let msgs = RefCell::new(Vec::new());
                            tools::open_minidump_folder(&|m| msgs.borrow_mut().push(m));
                            for m in msgs.into_inner() { append_log_detached(log_t, &m); }
                        }
                        Action::OpenNpiGui => {
                            let msgs = RefCell::new(Vec::new());
                            tools::launch_npi_gui(&|m| msgs.borrow_mut().push(m));
                            for m in msgs.into_inner() { append_log_detached(log_t, &m); }
                        }
                        Action::OpenAppSite(idx) => {
                            let msgs = RefCell::new(Vec::new());
                            apps::open_official_page(idx, &|m| msgs.borrow_mut().push(m));
                            for m in msgs.into_inner() { append_log_detached(log_t, &m); }
                        }
                        Action::Opt(steps, nv) => start_opt_job(steps, nv),
                        Action::BsodScan => start_tool_job("正在分析蓝屏日志...", |log, h| {
                            let summary = tools::run_bsod_analysis(log);
                            post_event(h, UiEvent::BsodStatus(summary));
                        }),
                        Action::RecRefresh => start_tool_job("正在刷新录制路径...", |log, h| {
                            let p = tools::get_nvidia_recording_path();
                            log(format!("当前 NVIDIA App 录制路径: {p}"));
                            post_event(h, UiEvent::RecPath(p));
                        }),
                        Action::RecMigrate(target, mv, tmp) => start_tool_job("正在迁移录制路径...", move |log, h| {
                            tools::migrate_nvidia_recording_path(&target, mv, tmp, log);
                            let p = tools::get_nvidia_recording_path();
                            post_event(h, UiEvent::RecPath(p));
                        }),
                        Action::NpiDownload => start_tool_job("正在下载 NPI...", |log, h| {
                            let _ = tools::ensure_npi_downloaded(log);
                            post_event(h, UiEvent::NpiChanged);
                        }),
                        Action::NpiApply(exe, mode) => start_tool_job("正在写入 NVIDIA 配置...", move |log, h| {
                            tools::apply_overlay_rule(&exe, mode, log);
                            post_event(h, UiEvent::NpiChanged);
                        }),
                        Action::NpiScan => start_tool_job("正在扫描运行中的程序...", |log, _| {
                            let list = tools::scan_running_apps();
                            if list.is_empty() {
                                log("未扫描到带窗口的第三方程序。".into());
                            } else {
                                log(format!("发现 {} 个运行中的程序（可复制 exe 名粘贴到输入框）:", list.len()));
                                log(format!("  {}", list.join("、")));
                            }
                        }),
                        Action::AppsBatch(idxs, silent) => start_apps_job(idxs, silent),
                        Action::BrowseRec => {
                            if let Some(dir) = pick_folder(hwnd, "选择 NVIDIA App 视频录制目标文件夹") {
                                set_text(handles.edit_rec_target, &dir);
                            }
                        }
                        Action::BrowseExe => {
                            if let Some(exe) = pick_exe_file(hwnd, "选择要开关 NVIDIA 覆盖层的程序 (.exe)") {
                                set_text(handles.edit_npi_exe, &exe);
                            }
                        }
                    }
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                logger::write_trace(Level::Info, "UI 收到 WM_DESTROY，正常退出");
                let _ = KillTimer(hwnd, TIMER_ANIM_ID);
                APP.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        if let Some(mut app) = g.take() {
                            app.fonts.destroy();
                            app.brushes.destroy();
                            for hbmp in &mut app.app_icons {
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
        let class_name = w!("RustOptimizerWnd");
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
        let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
        let mut wr = RECT { left: 0, top: 0, right: sc(BASE_CLIENT_W, sys_dpi), bottom: sc(BASE_CLIENT_H, sys_dpi) };
        let _ = AdjustWindowRectExForDpi(&mut wr, style, false, WINDOW_EX_STYLE(0), sys_dpi);
        let win_w = wr.right - wr.left;
        let win_h = wr.bottom - wr.top;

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
        logger::write_trace(Level::Info, "主窗口已显示，进入消息循环");
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        logger::write_trace(Level::Info, "消息循环已结束");
    }
}
