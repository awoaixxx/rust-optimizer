//! Minimalist 4-page native Win32 UI for rust-optimizer.
//!
//! Design language: clean alabaster canvas, pure white hairline-bordered grouped
//! surfaces, calm graphite ink accent, generous whitespace and row rhythm, and
//! zero decorative clutter (no rainbow dots, heavy button bevels, or fake chrome).
//!
//! Pages:
//!   0. 系统优化 — Balanced 2-column grouped lists with quiet pill toggles (15 steps)
//!   1. 实用工具 — Clean 2-col top cards + full-width NPI overlay manager
//!   2. 软件安装 — Serene 2-column grouped app list (14 apps, crisp icons & spacing)
//!   3. 诊断日志 — Unified light minimalist monospace console card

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
    AlphaBlend, BeginPaint, BitBlt, CreateBitmap, CreateCompatibleBitmap, CreateCompatibleDC,
    CreateDIBSection, CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, FillRect, GetMonitorInfoW, GetStockObject, InvalidateRect,
    LineTo, MonitorFromPoint, MoveToEx, Polygon, Polyline, RoundRect, SelectClipRgn, SelectObject,
    SetBkColor, SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, BACKGROUND_MODE, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DT_CALCRECT, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, FF_DONTCARE,
    FW_NORMAL, FW_SEMIBOLD, HBITMAP, HBRUSH, HDC, HFONT, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    NULL_BRUSH, OPAQUE, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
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
const ID_NAV_LOGS: i32 = 53;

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
const ID_OPEN_LOGS: i32 = 310;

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

// Logical baseline (at 96 DPI) — balanced at both 1024x768 and 1366x768+
const BASE_CLIENT_W: i32 = 1180;
const BASE_CLIENT_H: i32 = 700;
const MIN_CLIENT_W: i32 = 980;
const MIN_CLIENT_H: i32 = 640;
const SIDEBAR_W: i32 = 176;
const HEADER_H: i32 = 64;
const ACTIVITY_H: i32 = 34;

// ---------------------------------------------------------------- palette (Nordic Cobalt Minimal)

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

// Surfaces & hairlines
const COL_BG: COLORREF = rgb(0xF4, 0xF6, 0xFA);           // Cool airy ice-mist canvas
const COL_SIDEBAR: COLORREF = rgb(0xFF, 0xFF, 0xFF);      // Pure white sidebar
const COL_SIDEBAR_DIV: COLORREF = rgb(0xE3, 0xE8, 0xF0);  // Crisp cool seam
const COL_SIDEBAR_HOVER: COLORREF = rgb(0xF2, 0xF6, 0xFC);
const COL_SIDEBAR_ACTIVE: COLORREF = rgb(0xEB, 0xF2, 0xFF); // Soft sky-blue active nav
const COL_SURFACE: COLORREF = rgb(0xFF, 0xFF, 0xFF);      // Pure white card surface
const COL_ROW_SELECTED: COLORREF = rgb(0xF3, 0xF7, 0xFF); // Whisper ice-blue checked row
const COL_BORDER: COLORREF = rgb(0xE1, 0xE7, 0xF0);       // Cool 1px card hairline
const COL_DIVIDER: COLORREF = rgb(0xE8, 0xED, 0xF5);      // Section / footer hairline
const COL_ROW_DIV: COLORREF = rgb(0xEF, 0xF2, 0xF7);      // Inset row divider

// Typography ink (cool Slate scale)
const COL_TEXT: COLORREF = rgb(0x0F, 0x17, 0x2A);         // Slate 900
const COL_TEXT_SUB: COLORREF = rgb(0x47, 0x55, 0x69);     // Slate 600
const COL_TEXT_MUTED: COLORREF = rgb(0x82, 0x90, 0xA5);   // Crisp cool muted slate

// Primary brand accent — Refined Royal Cobalt
const COL_INK: COLORREF = rgb(0x25, 0x63, 0xEB);          // Cobalt 600
const COL_INK_HOVER: COLORREF = rgb(0x1D, 0x4E, 0xD8);    // Cobalt 700
const COL_INK_PRESS: COLORREF = rgb(0x1E, 0x40, 0xAF);    // Cobalt 800
const COL_INK_SHIMMER: COLORREF = rgb(0x60, 0xA5, 0xFA);  // Sky shimmer

// Cohesive cool-spectrum section accents
const COL_CAT_INDIGO: COLORREF = rgb(0x4F, 0x46, 0xE5);   // Indigo 600
const COL_CAT_TEAL: COLORREF = rgb(0x0D, 0x94, 0x88);     // Teal 600
const COL_CAT_SKY: COLORREF = rgb(0x02, 0x84, 0xC7);      // Sky 600

// Soft accent tints
const COL_ACCENT: COLORREF = rgb(0x25, 0x63, 0xEB);
const COL_ACCENT_SOFT: COLORREF = rgb(0xEC, 0xF3, 0xFF);
const COL_ACCENT_SOFT_HOVER: COLORREF = rgb(0xDB, 0xEA, 0xFE);

// Crisp semantic accents
const COL_GREEN: COLORREF = rgb(0x10, 0xB9, 0x81);        // Emerald 500
const COL_ORANGE: COLORREF = rgb(0xF5, 0x9E, 0x0B);       // Amber 500

// Toggle switches (vibrant Cobalt ON, crisp cool OFF)
const COL_TOGGLE_OFF: COLORREF = rgb(0xD6, 0xDF, 0xEB);
const COL_TOGGLE_OFF_HOVER: COLORREF = rgb(0xC2, 0xCF, 0xE0);

// Flat borderless cool-tinted buttons
const COL_BTN_SOFT: COLORREF = rgb(0xF1, 0xF5, 0xFB);
const COL_BTN_SOFT_HOVER: COLORREF = rgb(0xE4, 0xEC, 0xFA);
const COL_BTN_SOFT_PRESS: COLORREF = rgb(0xD3, 0xE0, 0xF5);
const COL_BTN_DISABLED_BG: COLORREF = rgb(0xE6, 0xEC, 0xF5);
const COL_BTN_DISABLED_TEXT: COLORREF = rgb(0x7C, 0x8C, 0xA4);
const COL_INPUT_BORDER: COLORREF = rgb(0xD2, 0xDB, 0xE8);
const COL_SEG_TRACK: COLORREF = rgb(0xEA, 0xEF, 0xF6);

// Destructive (soft coral-rose, borderless)
const COL_DANGER_BG: COLORREF = rgb(0xFE, 0xF2, 0xF2);
const COL_DANGER_HOVER: COLORREF = rgb(0xFE, 0xE2, 0xE2);
const COL_DANGER_FG: COLORREF = rgb(0xDC, 0x26, 0x26);

const COL_TRACK: COLORREF = rgb(0xE3, 0xE9, 0xF2);

// Semantic pills (fresh pastel, no harsh borders)
const COL_QUEUE_BG: COLORREF = rgb(0xF1, 0xF5, 0xFB);
const COL_QUEUE_FG: COLORREF = rgb(0x47, 0x55, 0x69);
const COL_RUN_BG: COLORREF = rgb(0xEF, 0xF5, 0xFF);
const COL_RUN_FG: COLORREF = rgb(0x1D, 0x4E, 0xD8);
const COL_OK_BG: COLORREF = rgb(0xEC, 0xFD, 0xF5);
const COL_OK_FG: COLORREF = rgb(0x04, 0x78, 0x57);
const COL_WARN_BG: COLORREF = rgb(0xFF, 0xFB, 0xEB);
const COL_WARN_FG: COLORREF = rgb(0xB4, 0x53, 0x09);
const COL_FAIL_BG: COLORREF = rgb(0xFE, 0xF2, 0xF2);
const COL_FAIL_FG: COLORREF = rgb(0xDC, 0x26, 0x26);

// Clean cool-white console surface
const COL_LOG_BG: COLORREF = rgb(0xF8, 0xFA, 0xFD);
const COL_LOG_HDR: COLORREF = rgb(0xFF, 0xFF, 0xFF);
const COL_LOG_TEXT: COLORREF = rgb(0x33, 0x41, 0x55);
const COL_LOG_TIME: COLORREF = rgb(0x94, 0xA3, 0xB8);
const COL_LOG_BLUE: COLORREF = rgb(0x25, 0x63, 0xEB);
const COL_LOG_GREEN: COLORREF = rgb(0x05, 0x96, 0x69);
const COL_LOG_AMBER: COLORREF = rgb(0xD9, 0x77, 0x06);
const COL_LOG_RED: COLORREF = rgb(0xDC, 0x26, 0x26);

// ---------------------------------------------------------------- events & state

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Optimize,
    Tools,
    Apps,
    Logs,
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
    metric: HFONT,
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
            title: mk(15.0, FW_SEMIBOLD.0 as i32, ui),
            section: mk(9.5, FW_SEMIBOLD.0 as i32, ui),
            body: mk(9.0, FW_NORMAL.0 as i32, ui),
            body_bold: mk(9.0, FW_SEMIBOLD.0 as i32, ui),
            small: mk(8.0, FW_NORMAL.0 as i32, ui),
            small_bold: mk(8.0, FW_SEMIBOLD.0 as i32, ui),
            metric: mk(18.0, FW_SEMIBOLD.0 as i32, ui),
            cta: mk(9.0, FW_SEMIBOLD.0 as i32, ui),
            log: mk(9.0, FW_NORMAL.0 as i32, mono),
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
            &mut self.metric,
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
    log_bg: HBRUSH,
    log_hdr: HBRUSH,
}

impl Brushes {
    unsafe fn create() -> Self {
        Self {
            bg: CreateSolidBrush(COL_BG),
            sidebar: CreateSolidBrush(COL_SIDEBAR),
            surface: CreateSolidBrush(COL_SURFACE),
            log_bg: CreateSolidBrush(COL_LOG_BG),
            log_hdr: CreateSolidBrush(COL_LOG_HDR),
        }
    }
    unsafe fn destroy(&mut self) {
        for b in [
            &mut self.bg,
            &mut self.sidebar,
            &mut self.surface,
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

#[derive(Clone, Copy)]
struct Layout {
    client_w: i32,
    client_h: i32,
    sidebar_w: i32,
    header_h: i32,
    main_x: i32,
    main_w: i32,
    toolbar_y: i32,
    toolbar_h: i32,
    // Sidebar bottom status strip
    sb_status_card: RECT,
    sb_progress: RECT,
    // Bottom minimal activity line (pages 0, 1, 2)
    activity_bar: RECT,
    // Page 0: 2-column grid (left: cards 0, 2, 3; right: card 1 + summary bar)
    cards: [RECT; 4],
    card_hdr_h: i32,
    row_rects: [RECT; STEP_COUNT],
    sub_row_rect: RECT,
    summary_card: RECT,
    // Page 1: top 2 cards + bottom full-width NPI card
    tool_bsod_card: RECT,
    tool_rec_card: RECT,
    tool_npi_card: RECT,
    // Page 2: 2 grouped list cards (7 apps each)
    app_cols: [RECT; 2],
    app_rows: [RECT; APP_COUNT],
    // Page 3: full-size light minimalist log card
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
            main_x: SIDEBAR_W + 28,
            main_w: BASE_CLIENT_W - SIDEBAR_W - 56,
            toolbar_y: HEADER_H + 12,
            toolbar_h: 30,
            sb_status_card: z,
            sb_progress: z,
            activity_bar: z,
            cards: [z; 4],
            card_hdr_h: 22,
            row_rects: [z; STEP_COUNT],
            sub_row_rect: z,
            summary_card: z,
            tool_bsod_card: z,
            tool_rec_card: z,
            tool_npi_card: z,
            app_cols: [z; 2],
            app_rows: [z; APP_COUNT],
            log_card: z,
            log_hdr_h: 46,
        }
    }
}

struct AppState {
    hwnd: HWND,
    app_icon: HICON,
    dpi: u32,
    rich_edit: bool,
    page: Page,
    fonts: Fonts,
    brushes: Brushes,
    layout: Layout,
    app_icons: [HBITMAP; APP_COUNT],

    // Latest log line shown in bottom activity strip
    last_log_ts: String,
    last_log_text: String,
    last_log_level: Level,

    // Navigation
    nav_btns: [HWND; 4],

    // Hero header primary action & bottom activity shortcut
    btn_cta: HWND,
    btn_open_logs: HWND,

    // Page 0: Optimization (owner-drawn pill toggles)
    checks: [HWND; STEP_COUNT],
    step_checked: [bool; STEP_COUNT],
    exec_btns: [HWND; STEP_COUNT],
    nvidia_app: HWND,
    nvidia_checked: bool,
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
    rec_move_checked: bool,
    chk_rec_temp: HWND,
    rec_temp_checked: bool,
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

    // Page 2: Apps (owner-drawn circle checks + silent toggle)
    app_checks: [HWND; APP_COUNT],
    app_checked: [bool; APP_COUNT],
    app_install_btns: [HWND; APP_COUNT],
    app_site_btns: [HWND; APP_COUNT],
    app_installed: [bool; APP_COUNT],
    btn_app_all: HWND,
    btn_app_none: HWND,
    chk_app_silent: HWND,
    app_silent_checked: bool,

    // Page 3: Logs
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

// ---------------------------------------------------------------- low-level helpers

fn sc(val: i32, dpi: u32) -> i32 {
    ((val as f32 * dpi as f32) / 96.0).round() as i32
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn set_font(hwnd: HWND, font: HFONT) {
    SendMessageW(hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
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

/// Generate a crisp 32x32 Apple Blue rounded-squircle lightning-bolt HICON for the title bar & taskbar.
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

    // Draw rounded squircle + white lightning bolt with 2x supersampling-like analytic AA
    let px = std::slice::from_raw_parts_mut(bits as *mut u32, (sz * sz) as usize);
    let radius = 7.5f32;
    let half = sz as f32 * 0.5;

    // Simple point-in-polygon for lightning bolt in 32x32 space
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
            let intersect = ((yi > y) != (yj > y))
                && (x < (xj - xi) * (y - yi) / ((yj - yi) + 1e-6) + xi);
            if intersect {
                inside = !inside;
            }
            j = i;
        }
        inside
    };

    for y in 0..sz {
        for x in 0..sz {
            let mut r_acc = 0.0f32;
            let mut g_acc = 0.0f32;
            let mut b_acc = 0.0f32;
            let mut a_acc = 0.0f32;
            for sy in 0..2 {
                for sx in 0..2 {
                    let fx = x as f32 + (sx as f32 + 0.5) * 0.5;
                    let fy = y as f32 + (sy as f32 + 0.5) * 0.5;
                    // Signed distance to rounded box (1px margin)
                    let qx = (fx - half).abs() - (half - 1.0 - radius);
                    let qy = (fy - half).abs() - (half - 1.0 - radius);
                    let dist = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt()
                        + qx.max(qy).min(0.0)
                        - radius;
                    if dist <= 0.0 {
                        a_acc += 1.0;
                        if in_bolt(fx, fy) {
                            r_acc += 255.0;
                            g_acc += 255.0;
                            b_acc += 255.0;
                        } else {
                            // Clean vertical Royal Cobalt gradient (#3B82F6 -> #1D4ED8)
                            let t = (fy / sz as f32).clamp(0.0, 1.0);
                            r_acc += 59.0 * (1.0 - t) + 29.0 * t;
                            g_acc += 130.0 * (1.0 - t) + 78.0 * t;
                            b_acc += 246.0 * (1.0 - t) + 216.0 * t;
                        }
                    }
                }
            }
            let a = (a_acc * 0.25 * 255.0).round() as u32;
            let (r, g, b) = if a_acc > 0.0 {
                (
                    (r_acc / a_acc).round() as u32,
                    (g_acc / a_acc).round() as u32,
                    (b_acc / a_acc).round() as u32,
                )
            } else {
                (0, 0, 0)
            };
            // BGRA little-endian packed u32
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

// ---------------------------------------------------------------- GDI drawing primitives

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
        let nb = SelectObject(hdc, GetStockObject(NULL_BRUSH));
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

/// Draw crisp SF-Symbol-inspired vector icons inside the sidebar nav pills.
unsafe fn draw_nav_vector_icon(hdc: HDC, id: i32, cx: i32, cy: i32, d: u32, color: COLORREF) {
    let s = |v: i32| sc(v, d);
    let pen_w = s(2).max(1);
    match id {
        ID_NAV_OPT => {
            // Sharp filled lightning bolt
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
        ID_NAV_TOOLS => {
            // Minimalist sliders icon (Apple System Settings style)
            let pn = CreatePen(PS_SOLID, pen_w.min(2), color);
            let op = SelectObject(hdc, pn);
            let _ = MoveToEx(hdc, cx - s(6), cy - s(4), None);
            let _ = LineTo(hdc, cx + s(6), cy - s(4));
            let _ = MoveToEx(hdc, cx - s(6), cy, None);
            let _ = LineTo(hdc, cx + s(6), cy);
            let _ = MoveToEx(hdc, cx - s(6), cy + s(4), None);
            let _ = LineTo(hdc, cx + s(6), cy + s(4));
            SelectObject(hdc, op);
            let _ = DeleteObject(pn);
            fill_dot(hdc, cx - s(2), cy - s(4), s(4).max(4), color);
            fill_dot(hdc, cx + s(3), cy, s(4).max(4), color);
            fill_dot(hdc, cx - s(1), cy + s(4), s(4).max(4), color);
        }
        ID_NAV_APPS => {
            // Clean download arrow into tray
            let pn = CreatePen(PS_SOLID, pen_w.min(2), color);
            let op = SelectObject(hdc, pn);
            let _ = MoveToEx(hdc, cx, cy - s(6), None);
            let _ = LineTo(hdc, cx, cy + s(2));
            let chevron = [
                POINT { x: cx - s(4), y: cy - s(1) },
                POINT { x: cx, y: cy + s(3) },
                POINT { x: cx + s(4), y: cy - s(1) },
            ];
            let _ = Polyline(hdc, &chevron);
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
        _ => {
            // Terminal prompt icon `>_`
            let pn = CreatePen(PS_SOLID, pen_w.min(2), color);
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

/// Draw a clean minimalist pill toggle switch (`30x17` baseline).
unsafe fn draw_toggle_switch(
    hdc: HDC,
    rc: RECT,
    on: bool,
    disabled: bool,
    hovered: bool,
    d: u32,
) {
    let s = |v: i32| sc(v, d);
    let tw = s(30);
    let th = s(17);
    let ty = rc.top + ((rc.bottom - rc.top) - th) / 2;
    let tx = rc.left;
    let tr = RECT { left: tx, top: ty, right: tx + tw, bottom: ty + th };

    let track_col = if disabled {
        if on { COL_INPUT_BORDER } else { COL_TRACK }
    } else if on {
        if hovered { COL_INK_HOVER } else { COL_INK }
    } else if hovered {
        COL_TOGGLE_OFF_HOVER
    } else {
        COL_TOGGLE_OFF
    };
    fill_round_rect(hdc, tr, th, track_col, None);

    let knob = th - s(4);
    let ky = ty + s(2);
    let kx = if on { tx + tw - knob - s(2) } else { tx + s(2) };
    fill_round_rect(
        hdc,
        RECT { left: kx, top: ky, right: kx + knob, bottom: ky + knob },
        knob,
        COL_SURFACE,
        None,
    );
}

/// Draw a clean minimalist circular checkmark badge.
unsafe fn draw_circle_check(
    hdc: HDC,
    rc: RECT,
    checked: bool,
    disabled: bool,
    hovered: bool,
    d: u32,
) {
    let s = |v: i32| sc(v, d);
    let diam = s(18);
    let x = rc.left + ((rc.right - rc.left) - diam) / 2;
    let y = rc.top + ((rc.bottom - rc.top) - diam) / 2;
    let cr = RECT { left: x, top: y, right: x + diam, bottom: y + diam };

    if checked {
        let fill = if disabled {
            COL_INPUT_BORDER
        } else if hovered {
            COL_INK_HOVER
        } else {
            COL_INK
        };
        fill_round_rect(hdc, cr, diam, fill, None);
        let pn = CreatePen(PS_SOLID, s(2).max(1), COL_SURFACE);
        let op = SelectObject(hdc, pn);
        let cx = x + diam / 2;
        let cy = y + diam / 2;
        let pts = [
            POINT { x: cx - s(4), y: cy },
            POINT { x: cx - s(1), y: cy + s(3) },
            POINT { x: cx + s(4), y: cy - s(3) },
        ];
        let _ = Polyline(hdc, &pts);
        SelectObject(hdc, op);
        let _ = DeleteObject(pn);
    } else {
        let border = if hovered && !disabled { COL_INK } else { COL_INPUT_BORDER };
        fill_round_rect(hdc, cr, diam, COL_SURFACE, Some(border));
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

// ---------------------------------------------------------------- detached UI snapshots (zero RefCell re-entrancy)

#[derive(Clone, Copy)]
struct LogTarget {
    hwnd: HWND,
    log: HWND,
    rich_edit: bool,
    page: Page,
    log_hdr_rc: RECT,
    activity_bar: RECT,
    nav_logs_btn: HWND,
}

#[derive(Clone, Copy)]
struct UiHandles {
    hwnd: HWND,
    nav_btns: [HWND; 4],
    btn_cta: HWND,
    btn_open_logs: HWND,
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
    nvidia_parent_on: bool,
    selected_opt: usize,
    selected_apps: usize,
    job_done: usize,
    job_total: usize,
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
    if t.page == Page::Logs {
        let _ = InvalidateRect(t.hwnd, Some(&t.log_hdr_rc), false);
    } else {
        let _ = InvalidateRect(t.hwnd, Some(&t.activity_bar), false);
    }
    let _ = InvalidateRect(t.nav_logs_btn, None, false);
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

unsafe fn apply_page_visibility_detached(page: Page, h: &UiHandles) {
    let p0 = page == Page::Optimize;
    let p1 = page == Page::Tools;
    let p2 = page == Page::Apps;
    let p3 = page == Page::Logs;

    // Bottom activity bar shortcut only on pages 0/1/2
    show_hwnd(h.btn_open_logs, !p3);

    // Hero primary CTA on pages 0/1/2; Logs page uses the terminal toolbar instead (or export CTA)
    show_hwnd(h.btn_cta, true);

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

    // Page 3: Logs
    show_hwnd(h.btn_copy, p3);
    show_hwnd(h.btn_export, p3);
    show_hwnd(h.btn_log_dir, p3);
    show_hwnd(h.btn_clear, p3);
    show_hwnd(h.log, p3);
}

unsafe fn apply_refresh_detached(s: &RefreshSnapshot) {
    let h = &s.handles;
    let busy = s.running;

    // Page 0
    for i in 0..STEP_COUNT {
        set_enabled_if_changed(h.checks[i], !busy);
        set_enabled_if_changed(h.exec_btns[i], !busy);
        let _ = InvalidateRect(h.checks[i], None, false);
    }
    set_enabled_if_changed(h.nvidia_app, !busy && s.nvidia_parent_on);
    let _ = InvalidateRect(h.nvidia_app, None, false);
    set_enabled_if_changed(h.btn_all, !busy);
    set_enabled_if_changed(h.btn_none, !busy);
    set_enabled_if_changed(h.btn_sys, !busy);

    // Page 1
    set_enabled_if_changed(h.btn_bsod_scan, !busy);
    set_enabled_if_changed(h.btn_rec_apply, !busy);
    set_enabled_if_changed(h.btn_rec_browse, !busy);
    set_enabled_if_changed(h.btn_rec_refresh, !busy);
    set_enabled_if_changed(h.chk_rec_move, !busy);
    set_enabled_if_changed(h.chk_rec_temp, !busy);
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
    let _ = InvalidateRect(h.chk_app_silent, None, false);
    for i in 0..APP_COUNT {
        set_enabled_if_changed(h.app_checks[i], !busy);
        set_enabled_if_changed(h.app_install_btns[i], !busy);
        let _ = InvalidateRect(h.app_checks[i], None, false);
    }

    // Page 3
    set_enabled_if_changed(h.btn_clear, !busy);

    // Contextual Hero CTA button
    let (cta_label, cta_enabled) = if busy && s.page != Page::Logs {
        (
            format!(
                "正在执行 ({}/{})…",
                (s.job_done + 1).min(s.job_total.max(1)),
                s.job_total.max(1)
            ),
            false,
        )
    } else {
        match s.page {
            Page::Optimize => {
                if s.selected_opt == 0 {
                    ("请至少选择 1 项".to_string(), false)
                } else {
                    (format!("一键优化 ({} 项)", s.selected_opt), true)
                }
            }
            Page::Tools => ("立即运行蓝屏分析".to_string(), true),
            Page::Apps => {
                if s.selected_apps == 0 {
                    ("请先勾选软件".to_string(), false)
                } else {
                    (format!("批量安装 ({} 款)", s.selected_apps), true)
                }
            }
            Page::Logs => ("导出完整日志".to_string(), true),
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
    set_font(h.btn_cta, fonts.cta);
    set_font(h.btn_open_logs, fonts.small_bold);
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
        set_font(h.app_site_btns[i], fonts.small_bold);
    }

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

// ---------------------------------------------------------------- AppState methods

impl AppState {
    fn handles(&self) -> UiHandles {
        UiHandles {
            hwnd: self.hwnd,
            nav_btns: self.nav_btns,
            btn_cta: self.btn_cta,
            btn_open_logs: self.btn_open_logs,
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
            page: self.page,
            log_hdr_rc: RECT {
                left: self.layout.log_card.left,
                top: self.layout.log_card.top,
                right: self.layout.log_card.right,
                bottom: self.layout.log_card.top + self.layout.log_hdr_h,
            },
            activity_bar: self.layout.activity_bar,
            nav_logs_btn: self.nav_btns[3],
        }
    }

    fn selected_opt_count(&self) -> usize {
        self.step_checked.iter().filter(|&&v| v).count()
    }

    fn selected_app_count(&self) -> usize {
        self.app_checked.iter().filter(|&&v| v).count()
    }

    fn refresh_snapshot(&self) -> RefreshSnapshot {
        RefreshSnapshot {
            handles: self.handles(),
            page: self.page,
            running: self.running,
            npi_ready: self.npi_ready,
            nvidia_parent_on: self.step_checked[11],
            selected_opt: self.selected_opt_count(),
            selected_apps: self.selected_app_count(),
            job_done: self.job_done,
            job_total: self.job_total,
        }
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
        unsafe { apply_page_visibility_detached(self.page, &self.handles()); }
    }

    fn refresh_controls(&self) {
        unsafe { apply_refresh_detached(&self.refresh_snapshot()); }
    }

    fn compute_layout(&self, client_w: i32, client_h: i32) -> (Layout, Vec<(HWND, i32, i32, i32, i32)>, RECT) {
        let d = self.dpi;
        let s = |v: i32| sc(v, d);
        let mut moves: Vec<(HWND, i32, i32, i32, i32)> = Vec::with_capacity(96);

        let sidebar_w = s(SIDEBAR_W);
        let header_h = s(HEADER_H);
        let pad_x = s(28);
        let main_x = sidebar_w + pad_x;
        let main_w = (client_w - main_x - pad_x).max(s(700));
        let toolbar_y = header_h + s(12);
        let toolbar_h = s(30);
        let activity_h = s(ACTIVITY_H);
        let activity_bar = RECT {
            left: sidebar_w,
            top: client_h - activity_h,
            right: client_w,
            bottom: client_h,
        };
        let body_bottom = activity_bar.top - s(12);

        // Sidebar navigation items (generous 6px gap)
        let mut ny = s(84);
        for b in self.nav_btns {
            moves.push((b, s(12), ny, sidebar_w - s(24), s(36)));
            ny += s(42);
        }

        // Sidebar bottom quiet status strip (borderless, hairline separated)
        let sb_status_card = RECT {
            left: s(14),
            top: client_h - s(76),
            right: sidebar_w - s(14),
            bottom: client_h - s(12),
        };
        let sb_progress = RECT {
            left: sb_status_card.left + s(4),
            top: sb_status_card.top + s(32),
            right: sb_status_card.right - s(4),
            bottom: sb_status_card.top + s(36),
        };

        // Hero header primary action button
        let cta_w = s(144);
        let cta_h = s(34);
        moves.push((self.btn_cta, main_x + main_w - cta_w, (header_h - cta_h) / 2, cta_w, cta_h));

        // Subtle footer text-link button ("查看日志 ›")
        let ol_w = s(72);
        let ol_h = s(22);
        moves.push((
            self.btn_open_logs,
            client_w - pad_x - ol_w,
            activity_bar.top + (activity_h - ol_h) / 2,
            ol_w,
            ol_h,
        ));

        let col_gap = s(20);
        let col_w = (main_w - col_gap) / 2;
        let left_x = main_x;
        let right_x = main_x + col_w + col_gap;

        // ---------------- Page 0: Optimization (Minimalist 2-Column Grouped Lists) ----------------
        let seg_pad = s(3);
        let mut bx = main_x + seg_pad;
        moves.push((self.btn_all, bx, toolbar_y + seg_pad, s(56), toolbar_h - seg_pad * 2));
        bx += s(58);
        moves.push((self.btn_none, bx, toolbar_y + seg_pad, s(62), toolbar_h - seg_pad * 2));
        bx += s(64);
        moves.push((self.btn_sys, bx, toolbar_y + seg_pad, s(76), toolbar_h - seg_pad * 2));

        let grid_y = toolbar_y + toolbar_h + s(16);
        let card_hdr_h = s(22);
        let card_gap = s(14);
        let mut row_rects = [RECT::default(); STEP_COUNT];
        let mut cards = [RECT::default(); 4];
        let mut sub_row_rect = RECT::default();

        let toggle_w = s(30);
        let toggle_h = s(22);
        let exec_w = s(42);
        let exec_h = s(22);

        let place_card_rows = |cat: usize, x: i32, y: i32, w: i32, row_h: i32, has_sub: bool,
                               cards: &mut [RECT; 4], row_rects: &mut [RECT; STEP_COUNT],
                               sub_row_rect: &mut RECT, moves: &mut Vec<(HWND, i32, i32, i32, i32)>| -> i32 {
            let indices: Vec<usize> = STEP_META
                .iter()
                .enumerate()
                .filter(|(_, m)| m.category == cat)
                .map(|(i, _)| i)
                .collect();
            let sub_h = if has_sub { s(32) } else { 0 };
            let body_h = indices.len() as i32 * row_h + sub_h;
            let body_top = y + card_hdr_h;
            cards[cat] = RECT { left: x, top: body_top, right: x + w, bottom: body_top + body_h };
            let mut ry = body_top;
            for idx in indices {
                row_rects[idx] = RECT { left: x + s(1), top: ry, right: x + w - s(1), bottom: ry + row_h };
                let tgl_x = x + w - s(14) - toggle_w;
                let ex_x = tgl_x - s(10) - exec_w;
                moves.push((self.checks[idx], tgl_x, ry + (row_h - toggle_h) / 2, toggle_w, toggle_h));
                moves.push((self.exec_btns[idx], ex_x, ry + (row_h - exec_h) / 2, exec_w, exec_h));
                ry += row_h;
                if idx == 11 {
                    *sub_row_rect = RECT { left: x + s(24), top: ry, right: x + w - s(14), bottom: ry + sub_h };
                    moves.push((self.nvidia_app, tgl_x, ry + (sub_h - toggle_h) / 2, toggle_w, toggle_h));
                    ry += sub_h;
                }
            }
            body_top + body_h
        };

        // Left column: cat 0 (3), cat 2 (3), cat 3 (2 + sub)
        let row_h_left = ((body_bottom - grid_y - card_gap * 2 - card_hdr_h * 3 - s(32)) / 8).clamp(s(44), s(54));
        let y0_end = place_card_rows(0, left_x, grid_y, col_w, row_h_left, false, &mut cards, &mut row_rects, &mut sub_row_rect, &mut moves);
        let y2_end = place_card_rows(2, left_x, y0_end + card_gap, col_w, row_h_left, false, &mut cards, &mut row_rects, &mut sub_row_rect, &mut moves);
        let left_bottom = place_card_rows(3, left_x, y2_end + card_gap, col_w, row_h_left, true, &mut cards, &mut row_rects, &mut sub_row_rect, &mut moves);

        // Right column: cat 1 (7 items) + calm horizontal summary bar aligned to left_bottom
        let row_h_right = ((left_bottom - grid_y - card_hdr_h - card_gap - s(96)) / 7).clamp(s(44), s(52));
        let y1_end = place_card_rows(1, right_x, grid_y, col_w, row_h_right, false, &mut cards, &mut row_rects, &mut sub_row_rect, &mut moves);
        let summary_card = RECT {
            left: right_x,
            top: y1_end + card_gap,
            right: right_x + col_w,
            bottom: left_bottom.max(y1_end + card_gap + s(90)),
        };

        // ---------------- Page 1: Tools (Airy 2-col top + full-width NPI) ----------------
        let tool_top = header_h + s(14);
        let top_card_h = s(212);
        let tool_bsod_card = RECT { left: left_x, top: tool_top, right: left_x + col_w, bottom: tool_top + top_card_h };
        let tool_rec_card = RECT { left: right_x, top: tool_top, right: right_x + col_w, bottom: tool_top + top_card_h };
        let npi_top = tool_top + top_card_h + s(18);
        let tool_npi_card = RECT { left: main_x, top: npi_top, right: main_x + main_w, bottom: body_bottom.max(npi_top + s(290)) };
        let cp = s(22);

        // BSOD card
        let b_y = tool_bsod_card.bottom - s(50);
        moves.push((self.btn_bsod_scan, tool_bsod_card.left + cp, b_y, s(116), s(30)));
        moves.push((self.btn_bsod_open, tool_bsod_card.left + cp + s(126), b_y, s(148), s(30)));

        // NVIDIA Recording Path card
        let rec_edit_y = tool_rec_card.top + s(74);
        let browse_w = s(82);
        let rec_edit_w = (col_w - cp * 2 - browse_w - s(8)).max(s(140));
        moves.push((self.edit_rec_target, tool_rec_card.left + cp + s(10), rec_edit_y + s(7), (rec_edit_w - s(20)).max(s(80)), s(18)));
        moves.push((self.btn_rec_browse, tool_rec_card.left + cp + rec_edit_w + s(8), rec_edit_y, browse_w, s(30)));
        let rec_chk_y = rec_edit_y + s(40);
        let rec_ck_w = ((col_w - cp * 2 - s(8)) / 2).max(s(130));
        moves.push((self.chk_rec_move, tool_rec_card.left + cp, rec_chk_y, rec_ck_w, s(22)));
        moves.push((self.chk_rec_temp, tool_rec_card.left + cp + rec_ck_w + s(8), rec_chk_y, rec_ck_w, s(22)));
        let rec_act_y = tool_rec_card.bottom - s(50);
        moves.push((self.btn_rec_apply, tool_rec_card.left + cp, rec_act_y, s(118), s(30)));
        moves.push((self.btn_rec_refresh, tool_rec_card.left + cp + s(128), rec_act_y, s(88), s(30)));

        // NPI card (full width)
        let nh_y = tool_npi_card.top + s(48);
        moves.push((self.btn_npi_open, tool_npi_card.right - cp - s(84), nh_y, s(84), s(28)));
        moves.push((self.btn_npi_dl, tool_npi_card.right - cp - s(176), nh_y, s(84), s(28)));

        let ne_y = tool_npi_card.top + s(90);
        let scan_w = s(104);
        let pick_w = s(86);
        let nedit_w = (main_w - cp * 2 - scan_w - pick_w - s(16)).max(s(200));
        moves.push((self.edit_npi_exe, tool_npi_card.left + cp + s(10), ne_y + s(7), (nedit_w - s(20)).max(s(120)), s(18)));
        moves.push((self.btn_npi_browse, tool_npi_card.left + cp + nedit_w + s(8), ne_y, pick_w, s(30)));
        moves.push((self.btn_npi_scan, tool_npi_card.left + cp + nedit_w + pick_w + s(16), ne_y, scan_w, s(30)));

        let nb_y = ne_y + s(42);
        let nb_w = s(128);
        moves.push((self.btn_npi_disable, tool_npi_card.left + cp, nb_y, nb_w, s(30)));
        moves.push((self.btn_npi_whitelist, tool_npi_card.left + cp + nb_w + s(10), nb_y, nb_w, s(30)));
        moves.push((self.btn_npi_default, tool_npi_card.left + cp + (nb_w + s(10)) * 2, nb_y, nb_w, s(30)));

        let nl_y = nb_y + s(64);
        let nl_h = (tool_npi_card.bottom - s(18) - nl_y).max(s(80));
        moves.push((self.list_npi_rules, tool_npi_card.left + cp + s(10), nl_y + s(6), (main_w - cp * 2 - s(20)).max(s(120)), (nl_h - s(12)).max(s(50))));

        // ---------------- Page 2: Apps (2 serene grouped list cards, 7 rows each) ----------------
        let mut ax = main_x + seg_pad;
        moves.push((self.btn_app_all, ax, toolbar_y + seg_pad, s(56), toolbar_h - seg_pad * 2));
        ax += s(58);
        moves.push((self.btn_app_none, ax, toolbar_y + seg_pad, s(62), toolbar_h - seg_pad * 2));
        moves.push((self.chk_app_silent, main_x + s(242), toolbar_y + (toolbar_h - toggle_h) / 2, toggle_w, toggle_h));

        let app_grid_y = toolbar_y + toolbar_h + s(16);
        let app_col_h = (body_bottom - app_grid_y).max(s(420));
        let app_cols = [
            RECT { left: left_x, top: app_grid_y, right: left_x + col_w, bottom: app_grid_y + app_col_h },
            RECT { left: right_x, top: app_grid_y, right: right_x + col_w, bottom: app_grid_y + app_col_h },
        ];
        let per_col = (APP_COUNT + 1) / 2;
        let app_row_h = app_col_h / per_col as i32;
        let mut app_rows = [RECT::default(); APP_COUNT];
        for i in 0..APP_COUNT {
            let col = i / per_col;
            let row = i % per_col;
            let crc = app_cols[col];
            let ry = crc.top + row as i32 * app_row_h;
            let rb = if row == per_col - 1 { crc.bottom } else { ry + app_row_h };
            let rc = RECT { left: crc.left + s(1), top: ry, right: crc.right - s(1), bottom: rb };
            app_rows[i] = rc;

            let ck_sz = s(22);
            moves.push((self.app_checks[i], rc.left + s(14), rc.top + ((rb - ry) - ck_sz) / 2, ck_sz, ck_sz));

            let site_w = s(46);
            let inst_w = s(52);
            let bh = s(26);
            let aby = rc.top + ((rb - ry) - bh) / 2;
            let site_x = rc.right - s(14) - site_w;
            let inst_x = site_x - s(8) - inst_w;
            moves.push((self.app_install_btns[i], inst_x, aby, inst_w, bh));
            moves.push((self.app_site_btns[i], site_x, aby, site_w, bh));
        }

        // ---------------- Page 3: Unified Light Minimalist Logs Card ----------------
        let log_top = header_h + s(14);
        let log_bottom = client_h - s(36);
        let log_card = RECT {
            left: main_x,
            top: log_top,
            right: main_x + main_w,
            bottom: log_bottom.max(log_top + s(260)),
        };
        let log_hdr_h = s(46);
        let lb_h = s(26);
        let lb_y = log_card.top + (log_hdr_h - lb_h) / 2;
        let lb_w = s(68);
        let lb_gap = s(8);
        let clear_x = log_card.right - s(16) - lb_w;
        let dir_x = clear_x - lb_gap - lb_w;
        let exp_x = dir_x - lb_gap - lb_w;
        let copy_x = exp_x - lb_gap - lb_w;
        moves.push((self.btn_clear, clear_x, lb_y, lb_w, lb_h));
        moves.push((self.btn_log_dir, dir_x, lb_y, lb_w, lb_h));
        moves.push((self.btn_export, exp_x, lb_y, lb_w, lb_h));
        moves.push((self.btn_copy, copy_x, lb_y, lb_w, lb_h));

        let log_x = log_card.left + s(1);
        let log_y = log_card.top + log_hdr_h;
        let log_w = (log_card.right - log_card.left - s(2)).max(s(200));
        let log_h = (log_card.bottom - s(10) - log_y).max(s(160));
        moves.push((self.log, log_x, log_y, log_w, log_h));

        let inner_rc = RECT {
            left: s(20),
            top: s(16),
            right: (log_w - s(20)).max(s(80)),
            bottom: (log_h - s(14)).max(s(60)),
        };

        let layout = Layout {
            client_w,
            client_h,
            sidebar_w,
            header_h,
            main_x,
            main_w,
            toolbar_y,
            toolbar_h,
            sb_status_card,
            sb_progress,
            activity_bar,
            cards,
            card_hdr_h,
            row_rects,
            sub_row_rect,
            summary_card,
            tool_bsod_card,
            tool_rec_card,
            tool_npi_card,
            app_cols,
            app_rows,
            log_card,
            log_hdr_h,
        };
        (layout, moves, inner_rc)
    }

    fn compute_and_apply_layout(&mut self, client_w: i32, client_h: i32) {
        let (layout, moves, inner_rc) = self.compute_layout(client_w, client_h);
        self.layout = layout;
        unsafe { apply_layout_moves(&moves, self.log, inner_rc); }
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
                self.paint_opt_summary(mem_dc, d);
            }
            Page::Tools => self.paint_tools_page(mem_dc, d),
            Page::Apps => {
                self.paint_apps_toolbar(mem_dc, d);
                self.paint_apps_grid(mem_dc, d);
            }
            Page::Logs => self.paint_logs_page(mem_dc, d),
        }

        if self.page != Page::Logs {
            self.paint_activity_bar(mem_dc, d);
        }

        let _ = BitBlt(hdc_screen, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem_dc);
    }

    unsafe fn paint_sidebar(&self, hdc: HDC, h: i32, d: u32) {
        let s = |v: i32| sc(v, d);
        let sw = self.layout.sidebar_w;
        FillRect(hdc, &RECT { left: 0, top: 0, right: sw, bottom: h }, self.brushes.sidebar);

        let div_br = CreateSolidBrush(COL_SIDEBAR_DIV);
        FillRect(hdc, &RECT { left: sw - 1, top: 0, right: sw, bottom: h }, div_br);
        let _ = DeleteObject(div_br);

        // Crisp Royal Cobalt brand mark with subtle smooth vertical gradient
        let badge = RECT { left: s(16), top: s(16), right: s(46), bottom: s(46) };
        let clip = CreateRoundRectRgn(badge.left, badge.top, badge.right + 1, badge.bottom + 1, s(14), s(14));
        SelectClipRgn(hdc, clip);
        let bh = (badge.bottom - badge.top).max(1);
        for row in 0..bh {
            let t = row as f32 / (bh - 1).max(1) as f32;
            let r = (0x3B as f32 * (1.0 - t) + 0x1D as f32 * t).round() as u8;
            let g = (0x82 as f32 * (1.0 - t) + 0x4E as f32 * t).round() as u8;
            let b = (0xF6 as f32 * (1.0 - t) + 0xD8 as f32 * t).round() as u8;
            let br = CreateSolidBrush(rgb(r, g, b));
            FillRect(
                hdc,
                &RECT { left: badge.left, top: badge.top + row, right: badge.right, bottom: badge.top + row + 1 },
                br,
            );
            let _ = DeleteObject(br);
        }
        SelectClipRgn(hdc, None);
        let _ = DeleteObject(clip);
        let bx = badge.left;
        let by = badge.top;
        let pts = [
            POINT { x: bx + s(18), y: by + s(5) },
            POINT { x: bx + s(9), y: by + s(17) },
            POINT { x: bx + s(14), y: by + s(17) },
            POINT { x: bx + s(12), y: by + s(25) },
            POINT { x: bx + s(21), y: by + s(13) },
            POINT { x: bx + s(16), y: by + s(13) },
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
            RECT { left: s(56), top: s(15), right: sw - s(10), bottom: s(32) },
            self.fonts.section,
            COL_TEXT,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );
        draw_rect_text(
            hdc,
            &format!("v{APP_VERSION}"),
            RECT { left: s(56), top: s(31), right: sw - s(10), bottom: s(47) },
            self.fonts.small,
            COL_TEXT_MUTED,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );

        draw_rect_text(
            hdc,
            "工作区",
            RECT { left: s(20), top: s(62), right: sw - s(10), bottom: s(78) },
            self.fonts.small,
            COL_TEXT_MUTED,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );

        // Minimal borderless bottom status strip separated by a single hairline
        let sc_rc = self.layout.sb_status_card;
        let line_br = CreateSolidBrush(COL_DIVIDER);
        FillRect(
            hdc,
            &RECT { left: sc_rc.left, top: sc_rc.top, right: sc_rc.right, bottom: sc_rc.top + 1 },
            line_br,
        );
        let _ = DeleteObject(line_br);

        let (ok, skip, issue) = self.summary_counts();
        let (status_title, pct, dot_col) = if self.running {
            let p = if self.job_total > 0 { (self.job_done * 100 / self.job_total).min(99) } else { 0 };
            ("执行中", p, COL_ACCENT)
        } else if self.page == Page::Optimize && self.job_total > 0 && self.job_done == self.job_total {
            if issue > 0 { ("部分需注意", 100, COL_ORANGE) } else { ("已完成", 100, COL_GREEN) }
        } else {
            ("就绪", 0, COL_GREEN)
        };
        fill_dot(hdc, sc_rc.left + s(6), sc_rc.top + s(20), s(6), dot_col);
        draw_rect_text(
            hdc,
            status_title,
            RECT { left: sc_rc.left + s(16), top: sc_rc.top + s(10), right: sc_rc.right - s(38), bottom: sc_rc.top + s(29) },
            self.fonts.small_bold,
            COL_TEXT,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );
        if self.running || pct > 0 {
            draw_rect_text(
                hdc,
                &format!("{pct}%"),
                RECT { left: sc_rc.right - s(42), top: sc_rc.top + s(10), right: sc_rc.right - s(4), bottom: sc_rc.top + s(29) },
                self.fonts.small,
                if self.running { COL_ACCENT } else { COL_TEXT_MUTED },
                (DT_RIGHT | DT_VCENTER | DT_SINGLELINE).0,
            );

            let tr = self.layout.sb_progress;
            let cap = (tr.bottom - tr.top).max(s(4));
            fill_round_rect(hdc, tr, cap, COL_TRACK, None);
            let tw = tr.right - tr.left;
            if self.running {
                let base = if self.job_total > 0 { self.job_done as f32 / self.job_total as f32 } else { 0.0 };
                let fw = ((tw as f32) * (base + 0.12 / self.job_total.max(1) as f32)).round() as i32;
                let fw = fw.clamp(s(10), tw);
                fill_round_rect(hdc, RECT { left: tr.left, top: tr.top, right: tr.left + fw, bottom: tr.bottom }, cap, COL_INK, None);
                let band = s(30).min(tw / 3);
                let span = (tw + band).max(1);
                let off = (self.anim_tick * s(5)) % span;
                let sl = (tr.left + off - band).max(tr.left);
                let sr = (tr.left + off).min(tr.right);
                if sr > sl + s(3) {
                    fill_round_rect(hdc, RECT { left: sl, top: tr.top, right: sr, bottom: tr.bottom }, cap, COL_INK_SHIMMER, None);
                }
            } else {
                let fw = (tw * pct as i32 / 100).clamp(s(8), tw);
                fill_round_rect(hdc, RECT { left: tr.left, top: tr.top, right: tr.left + fw, bottom: tr.bottom }, cap, dot_col, None);
            }
        } else if ok + skip + issue > 0 {
            draw_rect_text(
                hdc,
                &format!("完成 {ok} · 跳过 {skip}"),
                RECT { left: sc_rc.left + s(4), top: sc_rc.top + s(27), right: sc_rc.right, bottom: sc_rc.top + s(42) },
                self.fonts.small,
                COL_TEXT_MUTED,
                (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
            );
        }

        draw_rect_text(
            hdc,
            "管理员权限运行",
            RECT { left: sc_rc.left + s(4), top: sc_rc.bottom - s(24), right: sc_rc.right, bottom: sc_rc.bottom - s(6) },
            self.fonts.small,
            COL_TEXT_MUTED,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );
    }

    unsafe fn paint_header(&self, hdc: HDC, w: i32, d: u32) {
        let s = |v: i32| sc(v, d);
        let sx = self.layout.sidebar_w;
        let hh = self.layout.header_h;
        FillRect(hdc, &RECT { left: sx, top: 0, right: w, bottom: hh }, self.brushes.bg);

        // Whisper-light inset divider inside the content margin
        let div_br = CreateSolidBrush(COL_DIVIDER);
        FillRect(
            hdc,
            &RECT {
                left: self.layout.main_x,
                top: hh - 1,
                right: self.layout.main_x + self.layout.main_w,
                bottom: hh,
            },
            div_br,
        );
        let _ = DeleteObject(div_br);

        let (title, sub) = match self.page {
            Page::Optimize => ("系统优化", "15 项调优与离线运行库 · 官方驱动检测"),
            Page::Tools => ("实用工具", "蓝屏分析 · 录制路径迁移 · 覆盖层规则"),
            Page::Apps => ("软件安装", "14 款常用装机软件官方直连安装"),
            Page::Logs => ("诊断日志", "全程持久化 UTF-8 运行追踪记录"),
        };

        let right_lim = self.layout.main_x + self.layout.main_w - s(160);
        draw_rect_text(
            hdc,
            title,
            RECT { left: self.layout.main_x, top: s(12), right: right_lim, bottom: s(37) },
            self.fonts.title,
            COL_TEXT,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );
        draw_rect_text(
            hdc,
            sub,
            RECT { left: self.layout.main_x, top: s(36), right: right_lim, bottom: s(54) },
            self.fonts.small,
            COL_TEXT_MUTED,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );
    }

    unsafe fn paint_opt_toolbar(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let track = RECT {
            left: self.layout.main_x,
            top: self.layout.toolbar_y,
            right: self.layout.main_x + s(202),
            bottom: self.layout.toolbar_y + self.layout.toolbar_h,
        };
        fill_round_rect(hdc, track, s(14), COL_SEG_TRACK, None);

        // Crisp soft-cobalt counter pill (neutral when 0, alert when invalid)
        let sel = self.selected_opt_count();
        let cnt_txt = format!("已选 {sel} / {STEP_COUNT} 项");
        let pw = measure_text_w(hdc, &cnt_txt, self.fonts.small_bold) + s(20);
        let prc = RECT {
            left: self.layout.main_x + self.layout.main_w - pw,
            top: self.layout.toolbar_y + s(3),
            right: self.layout.main_x + self.layout.main_w,
            bottom: self.layout.toolbar_y + self.layout.toolbar_h - s(3),
        };
        let (pbg, pfg) = if sel > 0 { (COL_ACCENT_SOFT, COL_INK_HOVER) } else { (COL_FAIL_BG, COL_FAIL_FG) };
        fill_round_rect(hdc, prc, s(22), pbg, None);
        draw_rect_text(
            hdc,
            &cnt_txt,
            prc,
            self.fonts.small_bold,
            pfg,
            (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
        );
    }

    unsafe fn paint_opt_cards(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let cat_accents = [COL_INK, COL_CAT_INDIGO, COL_CAT_TEAL, COL_CAT_SKY];
        let toggle_w = s(30);
        let exec_w = s(42);
        let pill_w = s(44);
        let pill_h = s(18);
        let row_div_br = CreateSolidBrush(COL_ROW_DIV);

        for cat in 0..4 {
            let rc = self.layout.cards[cat];
            // Clean floating section title with delicate cool-spectrum accent bar
            let hdr_top = rc.top - self.layout.card_hdr_h;
            let bar_h = s(11);
            let bar_y = hdr_top + ((rc.top - s(4) - hdr_top) - bar_h) / 2;
            fill_round_rect(
                hdc,
                RECT { left: rc.left + s(4), top: bar_y, right: rc.left + s(7), bottom: bar_y + bar_h },
                s(4),
                cat_accents[cat],
                None,
            );
            draw_rect_text(
                hdc,
                CATEGORY_TITLES[cat],
                RECT { left: rc.left + s(13), top: hdr_top, right: rc.right - s(56), bottom: rc.top - s(4) },
                self.fonts.small_bold,
                COL_TEXT_SUB,
                (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
            );

            let indices: Vec<usize> = STEP_META.iter().enumerate().filter(|(_, m)| m.category == cat).map(|(i, _)| i).collect();
            let cat_sel = indices.iter().filter(|&&i| self.step_checked[i]).count();
            draw_rect_text(
                hdc,
                &format!("{cat_sel} / {}", indices.len()),
                RECT { left: rc.right - s(52), top: hdr_top, right: rc.right - s(4), bottom: rc.top - s(4) },
                self.fonts.small,
                COL_TEXT_MUTED,
                (DT_RIGHT | DT_VCENTER | DT_SINGLELINE).0,
            );

            // Pure white hairline-bordered grouped card
            fill_round_rect(hdc, rc, s(20), COL_SURFACE, Some(COL_BORDER));

            for (pos, &i) in indices.iter().enumerate() {
                let row = self.layout.row_rects[i];
                if self.states[i] == StepState::Running {
                    fill_round_rect(
                        hdc,
                        RECT { left: row.left + s(3), top: row.top + s(2), right: row.right - s(3), bottom: row.bottom - s(2) },
                        s(12),
                        COL_RUN_BG,
                        None,
                    );
                } else if pos > 0 {
                    FillRect(
                        hdc,
                        &RECT { left: rc.left + s(16), top: row.top, right: rc.right - s(16), bottom: row.top + 1 },
                        row_div_br,
                    );
                }

                let tgl_x = rc.right - s(14) - toggle_w;
                let exec_x = tgl_x - s(10) - exec_w;
                let has_pill = !matches!(self.states[i], StepState::Idle);
                let pill_left = exec_x - s(8) - pill_w;
                let text_l = rc.left + s(16);
                let text_r = if has_pill { pill_left - s(8) } else { exec_x - s(10) };
                let mid_y = row.top + (row.bottom - row.top) / 2;

                // Clean two-line row label + quiet caption with clear vertical separation
                draw_rect_text(
                    hdc,
                    STEP_META[i].label,
                    RECT { left: text_l, top: row.top + s(6), right: text_r, bottom: mid_y + s(1) },
                    self.fonts.body_bold,
                    if self.step_checked[i] { COL_TEXT } else { COL_TEXT_SUB },
                    (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
                );
                draw_rect_text(
                    hdc,
                    STEP_META[i].hint,
                    RECT { left: text_l, top: mid_y + s(1), right: text_r, bottom: row.bottom - s(5) },
                    self.fonts.small,
                    COL_TEXT_MUTED,
                    (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
                );

                // Only render status pill when queued/running/finished (zero Idle noise)
                let pill_info = match self.states[i] {
                    StepState::Idle => None,
                    StepState::Queued => Some(("排队中", COL_QUEUE_BG, COL_QUEUE_FG)),
                    StepState::Running => Some(("执行中", COL_RUN_BG, COL_RUN_FG)),
                    StepState::Done(StepOutcome::Success) => Some(("已完成", COL_OK_BG, COL_OK_FG)),
                    StepState::Done(StepOutcome::Skipped) => Some(("已跳过", COL_WARN_BG, COL_WARN_FG)),
                    StepState::Done(StepOutcome::Warning) => Some(("有提示", COL_WARN_BG, COL_WARN_FG)),
                    StepState::Done(StepOutcome::Failed) => Some(("失败", COL_FAIL_BG, COL_FAIL_FG)),
                };
                if let Some((label, bg, fg)) = pill_info {
                    let pill_y = row.top + ((row.bottom - row.top) - pill_h) / 2;
                    let pill_rc = RECT { left: pill_left, top: pill_y, right: pill_left + pill_w, bottom: pill_y + pill_h };
                    fill_round_rect(hdc, pill_rc, pill_h, bg, None);
                    draw_rect_text(hdc, label, pill_rc, self.fonts.small_bold, fg, (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0);
                }

                if i == 11 {
                    let sub = self.layout.sub_row_rect;
                    FillRect(
                        hdc,
                        &RECT { left: rc.left + s(24), top: sub.top, right: rc.right - s(16), bottom: sub.top + 1 },
                        row_div_br,
                    );
                    draw_rect_text(
                        hdc,
                        "包含 NVIDIA App（关闭则卸载自带版本）",
                        RECT { left: rc.left + s(24), top: sub.top, right: tgl_x - s(10), bottom: sub.bottom },
                        self.fonts.small,
                        if self.step_checked[11] { COL_TEXT_SUB } else { COL_TEXT_MUTED },
                        (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
                    );
                }
            }
        }
        let _ = DeleteObject(row_div_br);
    }

    unsafe fn paint_opt_summary(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let rc = self.layout.summary_card;
        fill_round_rect(hdc, rc, s(20), COL_SURFACE, Some(COL_BORDER));
        let (ok, skip, issue) = self.summary_counts();
        let pending = STEP_COUNT.saturating_sub(ok + skip + issue);

        let cw = (rc.right - rc.left) / 4;
        let div_br = CreateSolidBrush(COL_ROW_DIV);
        let items = [
            ("待执行", pending, if pending > 0 { COL_INK } else { COL_TEXT_MUTED }),
            ("已完成", ok, if ok > 0 { COL_OK_FG } else { COL_TEXT_MUTED }),
            ("已跳过", skip, if skip > 0 { COL_WARN_FG } else { COL_TEXT_MUTED }),
            ("需注意", issue, if issue > 0 { COL_FAIL_FG } else { COL_TEXT_MUTED }),
        ];
        let h = rc.bottom - rc.top;
        let mid_y = rc.top + h * 46 / 100;
        for (idx, (lbl, val, fg)) in items.iter().enumerate() {
            let x0 = rc.left + idx as i32 * cw;
            let x1 = if idx == 3 { rc.right } else { x0 + cw };
            if idx > 0 {
                FillRect(
                    hdc,
                    &RECT { left: x0, top: rc.top + s(22), right: x0 + 1, bottom: rc.bottom - s(22) },
                    div_br,
                );
            }
            draw_rect_text(
                hdc,
                &val.to_string(),
                RECT { left: x0, top: rc.top + s(14), right: x1, bottom: mid_y + s(12) },
                self.fonts.metric,
                *fg,
                (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
            );
            draw_rect_text(
                hdc,
                lbl,
                RECT { left: x0, top: mid_y + s(10), right: x1, bottom: rc.bottom - s(14) },
                self.fonts.small,
                COL_TEXT_MUTED,
                (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
            );
        }
        let _ = DeleteObject(div_br);
    }

    unsafe fn paint_tools_page(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let cp = s(22);

        // Top-left: BSOD Analyzer (flat hairline card)
        let c1 = self.layout.tool_bsod_card;
        fill_round_rect(hdc, c1, s(20), COL_SURFACE, Some(COL_BORDER));
        draw_rect_text(
            hdc,
            "蓝屏分析",
            RECT { left: c1.left + cp, top: c1.top + s(18), right: c1.right - cp, bottom: c1.top + s(40) },
            self.fonts.section,
            COL_TEXT,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );
        draw_rect_text(
            hdc,
            "扫描 Minidump、MEMORY.DMP 与 BugCheck 1001 事件，输出常见停止代码排查建议。",
            RECT { left: c1.left + cp, top: c1.top + s(48), right: c1.right - cp, bottom: c1.top + s(92) },
            self.fonts.body,
            COL_TEXT_SUB,
            (DT_LEFT | DT_WORDBREAK).0,
        );
        let bs_rc = RECT { left: c1.left + cp, top: c1.top + s(102), right: c1.right - cp, bottom: c1.top + s(136) };
        fill_round_rect(hdc, bs_rc, s(14), COL_RUN_BG, None);
        draw_rect_text(
            hdc,
            &self.bsod_status,
            RECT { left: bs_rc.left + s(14), top: bs_rc.top, right: bs_rc.right - s(14), bottom: bs_rc.bottom },
            self.fonts.small_bold,
            COL_RUN_FG,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );

        // Top-right: NVIDIA Recording Path Migration
        let c2 = self.layout.tool_rec_card;
        fill_round_rect(hdc, c2, s(20), COL_SURFACE, Some(COL_BORDER));
        draw_rect_text(
            hdc,
            "NVIDIA 录制路径迁移",
            RECT { left: c2.left + cp, top: c2.top + s(18), right: c2.right - cp, bottom: c2.top + s(40) },
            self.fonts.section,
            COL_TEXT,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );
        draw_rect_text(
            hdc,
            &format!("当前：{}", self.rec_current_path),
            RECT { left: c2.left + cp, top: c2.top + s(46), right: c2.right - cp, bottom: c2.top + s(66) },
            self.fonts.small,
            COL_TEXT_MUTED,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );
        let rec_col_w = c2.right - c2.left;
        let rec_edit_w = (rec_col_w - cp * 2 - s(82) - s(8)).max(s(140));
        fill_round_rect(
            hdc,
            RECT { left: c2.left + cp, top: c2.top + s(74), right: c2.left + cp + rec_edit_w, bottom: c2.top + s(104) },
            s(14),
            COL_SURFACE,
            Some(COL_INPUT_BORDER),
        );

        // Bottom full-width: NPI Overlay toggle
        let c3 = self.layout.tool_npi_card;
        fill_round_rect(hdc, c3, s(20), COL_SURFACE, Some(COL_BORDER));
        draw_rect_text(
            hdc,
            "NVIDIA 覆盖层按程序开关",
            RECT { left: c3.left + cp, top: c3.top + s(18), right: c3.right - cp, bottom: c3.top + s(40) },
            self.fonts.section,
            COL_TEXT,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );

        let (npi_txt, npi_bg, npi_fg) = if self.npi_ready {
            ("已内置就绪 · 离线可用 · v3.0.2.1", COL_OK_BG, COL_OK_FG)
        } else {
            ("未找到 NPI · 点击右侧按钮获取", COL_WARN_BG, COL_WARN_FG)
        };
        let np_w = measure_text_w(hdc, npi_txt, self.fonts.small_bold) + s(24);
        let np_rc = RECT {
            left: c3.left + cp,
            top: c3.top + s(48),
            right: (c3.left + cp + np_w).min(c3.right - cp - s(190)),
            bottom: c3.top + s(76),
        };
        fill_round_rect(hdc, np_rc, s(24), npi_bg, None);
        draw_rect_text(
            hdc,
            npi_txt,
            np_rc,
            self.fonts.small_bold,
            npi_fg,
            (DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );

        let npi_w = c3.right - c3.left;
        let nedit_w = (npi_w - cp * 2 - s(104) - s(86) - s(16)).max(s(200));
        fill_round_rect(
            hdc,
            RECT { left: c3.left + cp, top: c3.top + s(90), right: c3.left + cp + nedit_w, bottom: c3.top + s(120) },
            s(14),
            COL_SURFACE,
            Some(COL_INPUT_BORDER),
        );

        draw_rect_text(
            hdc,
            "已配置程序规则（点击列表项回填到输入框）",
            RECT { left: c3.left + cp, top: c3.top + s(172), right: c3.right - cp, bottom: c3.top + s(190) },
            self.fonts.small,
            COL_TEXT_MUTED,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );
        let nl_y = c3.top + s(196);
        let nl_h = (c3.bottom - s(18) - nl_y).max(s(80));
        fill_round_rect(
            hdc,
            RECT { left: c3.left + cp, top: nl_y, right: c3.right - cp, bottom: nl_y + nl_h },
            s(14),
            COL_SURFACE,
            Some(COL_BORDER),
        );
    }

    unsafe fn paint_apps_toolbar(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let track = RECT {
            left: self.layout.main_x,
            top: self.layout.toolbar_y,
            right: self.layout.main_x + s(126),
            bottom: self.layout.toolbar_y + self.layout.toolbar_h,
        };
        fill_round_rect(hdc, track, s(14), COL_SEG_TRACK, None);

        draw_rect_text(
            hdc,
            "支持时静默安装",
            RECT {
                left: self.layout.main_x + s(134),
                top: self.layout.toolbar_y,
                right: self.layout.main_x + s(234),
                bottom: self.layout.toolbar_y + self.layout.toolbar_h,
            },
            self.fonts.small,
            COL_TEXT_SUB,
            (DT_RIGHT | DT_VCENTER | DT_SINGLELINE).0,
        );

        let sel = self.selected_app_count();
        let inst = self.app_installed.iter().filter(|&&v| v).count();
        let cnt_txt = format!("已选 {sel} / {APP_COUNT} · 已装 {inst} 款");
        let pw = measure_text_w(hdc, &cnt_txt, self.fonts.small_bold) + s(20);
        let prc = RECT {
            left: self.layout.main_x + self.layout.main_w - pw,
            top: self.layout.toolbar_y + s(3),
            right: self.layout.main_x + self.layout.main_w,
            bottom: self.layout.toolbar_y + self.layout.toolbar_h - s(3),
        };
        let (pbg, pfg) = if sel > 0 { (COL_ACCENT_SOFT, COL_INK_HOVER) } else { (COL_BTN_SOFT, COL_TEXT_SUB) };
        fill_round_rect(hdc, prc, s(22), pbg, None);
        draw_rect_text(
            hdc,
            &cnt_txt,
            prc,
            self.fonts.small_bold,
            pfg,
            (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
        );
    }

    unsafe fn paint_apps_grid(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let icon_sz = s(38);
        let per_col = (APP_COUNT + 1) / 2;
        let div_br = CreateSolidBrush(COL_ROW_DIV);

        // Two calm pure-white grouped cards
        for col in 0..2 {
            fill_round_rect(hdc, self.layout.app_cols[col], s(20), COL_SURFACE, Some(COL_BORDER));
        }

        for i in 0..APP_COUNT {
            let rc = self.layout.app_rows[i];
            let row = i % per_col;
            let app = &APPS[i];
            let checked = self.app_checked[i];
            let rh = rc.bottom - rc.top;

            if checked {
                let pad_top = if row == 0 { s(2) } else { s(1) };
                let pad_bot = if row == per_col - 1 { s(2) } else { s(1) };
                fill_round_rect(
                    hdc,
                    RECT { left: rc.left + s(3), top: rc.top + pad_top, right: rc.right - s(3), bottom: rc.bottom - pad_bot },
                    s(12),
                    COL_ROW_SELECTED,
                    None,
                );
            }
            if row > 0 {
                FillRect(
                    hdc,
                    &RECT { left: rc.left + s(16), top: rc.top, right: rc.right - s(16), bottom: rc.top + 1 },
                    div_br,
                );
            }

            let ix = rc.left + s(46);
            let iy = rc.top + (rh - icon_sz) / 2;
            draw_icon(hdc, self.app_icons[i], ix, iy, icon_sz);

            let tx = ix + icon_sz + s(14);
            let tr = rc.right - s(128);
            let mid_y = rc.top + rh / 2;
            draw_rect_text(
                hdc,
                app.name,
                RECT { left: tx, top: rc.top + s(12), right: tr, bottom: mid_y + s(2) },
                self.fonts.body_bold,
                COL_TEXT,
                (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
            );
            if self.app_installed[i] {
                let prc = RECT { left: tx, top: mid_y + s(3), right: (tx + s(46)).min(tr), bottom: mid_y + s(20) };
                fill_round_rect(hdc, prc, s(16), COL_OK_BG, None);
                draw_rect_text(hdc, "已安装", prc, self.fonts.small_bold, COL_OK_FG, (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0);
            } else {
                draw_rect_text(
                    hdc,
                    app.tag,
                    RECT { left: tx, top: mid_y + s(2), right: tr, bottom: rc.bottom - s(10) },
                    self.fonts.small,
                    COL_TEXT_MUTED,
                    (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
                );
            }
        }
        let _ = DeleteObject(div_br);
    }

    unsafe fn paint_logs_page(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let rc = self.layout.log_card;
        draw_card_frame(hdc, rc, s(20), self.layout.log_hdr_h, COL_LOG_HDR, COL_LOG_BG, COL_DIVIDER, COL_BORDER);

        let cy = rc.top + self.layout.log_hdr_h / 2;
        let (lines, warns, errs) = logger::stats();
        let dot_col = if self.running {
            COL_ACCENT
        } else if errs > 0 {
            COL_FAIL_FG
        } else if warns > 0 {
            COL_ORANGE
        } else {
            COL_GREEN
        };
        fill_dot(hdc, rc.left + s(20), cy, s(6), dot_col);

        let meta = format!("运行日志  ·  {lines} 行  /  {warns} 警告  /  {errs} 错误");
        let meta_col = if errs > 0 { COL_FAIL_FG } else if warns > 0 { COL_WARN_FG } else { COL_TEXT_SUB };
        draw_rect_text(
            hdc,
            &meta,
            RECT { left: rc.left + s(34), top: rc.top, right: rc.right - s(320), bottom: rc.top + self.layout.log_hdr_h },
            self.fonts.small_bold,
            meta_col,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );

        let log_path = format!("日志自动保存至：{}", logger::current_log_path().display());
        draw_rect_text(
            hdc,
            &log_path,
            RECT { left: rc.left + s(4), top: rc.bottom + s(8), right: rc.right, bottom: rc.bottom + s(28) },
            self.fonts.small,
            COL_TEXT_MUTED,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );
    }

    unsafe fn paint_activity_bar(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let rc = self.layout.activity_bar;
        FillRect(hdc, &rc, self.brushes.bg);

        let div_br = CreateSolidBrush(COL_DIVIDER);
        FillRect(
            hdc,
            &RECT {
                left: self.layout.main_x,
                top: rc.top,
                right: self.layout.main_x + self.layout.main_w,
                bottom: rc.top + 1,
            },
            div_br,
        );
        let _ = DeleteObject(div_br);

        let dot_col = if self.running {
            COL_ACCENT
        } else {
            match self.last_log_level {
                Level::Err => COL_FAIL_FG,
                Level::Warn => COL_ORANGE,
                Level::Ok => COL_GREEN,
                _ => COL_TEXT_MUTED,
            }
        };
        let cy = (rc.top + rc.bottom) / 2;
        fill_dot(hdc, self.layout.main_x + s(4), cy, s(6), dot_col);

        let text = if self.last_log_ts.is_empty() {
            self.last_log_text.clone()
        } else {
            format!("[{}]  {}", self.last_log_ts, self.last_log_text)
        };
        draw_rect_text(
            hdc,
            &text,
            RECT {
                left: self.layout.main_x + s(16),
                top: rc.top,
                right: self.layout.main_x + self.layout.main_w - s(84),
                bottom: rc.bottom,
            },
            self.fonts.small,
            COL_TEXT_MUTED,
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

        // Sidebar navigation items — soft sky-blue active pill with crisp left accent bar
        if (ID_NAV_OPT..=ID_NAV_LOGS).contains(&id) {
            let active = (id == ID_NAV_OPT && self.page == Page::Optimize)
                || (id == ID_NAV_TOOLS && self.page == Page::Tools)
                || (id == ID_NAV_APPS && self.page == Page::Apps)
                || (id == ID_NAV_LOGS && self.page == Page::Logs);
            FillRect(dis.hDC, &rc, self.brushes.sidebar);
            if active {
                fill_round_rect(dis.hDC, rc, s(14), COL_SIDEBAR_ACTIVE, None);
                let bar_h = s(18);
                let bar_y = rc.top + ((rc.bottom - rc.top) - bar_h) / 2;
                fill_round_rect(
                    dis.hDC,
                    RECT { left: rc.left, top: bar_y, right: rc.left + s(3), bottom: bar_y + bar_h },
                    s(4),
                    COL_INK,
                    None,
                );
            } else if pressed {
                fill_round_rect(dis.hDC, rc, s(14), COL_BTN_SOFT_HOVER, None);
            } else if hovered {
                fill_round_rect(dis.hDC, rc, s(14), COL_SIDEBAR_HOVER, None);
            }
            let fg = if active { COL_INK_HOVER } else { COL_TEXT_SUB };
            let icon_fg = if active { COL_INK } else { COL_TEXT_MUTED };
            draw_nav_vector_icon(dis.hDC, id, rc.left + s(19), (rc.top + rc.bottom) / 2, d, icon_fg);

            let label = get_text(dis.hwndItem);
            draw_rect_text(
                dis.hDC,
                &label,
                RECT { left: rc.left + s(37), top: rc.top, right: rc.right - s(24), bottom: rc.bottom },
                if active { self.fonts.body_bold } else { self.fonts.body },
                fg,
                (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
            );

            // Quiet status dot on Logs nav ONLY when warnings or errors exist
            if id == ID_NAV_LOGS {
                let (_lines, warns, errs) = logger::stats();
                if errs > 0 || warns > 0 {
                    fill_dot(
                        dis.hDC,
                        rc.right - s(14),
                        (rc.top + rc.bottom) / 2,
                        s(6),
                        if errs > 0 { COL_FAIL_FG } else { COL_ORANGE },
                    );
                }
            }
            return;
        }

        // Minimalist pill toggle switches
        if (ID_CHECK_BASE..ID_CHECK_BASE + STEP_COUNT as i32).contains(&id) {
            let idx = (id - ID_CHECK_BASE) as usize;
            let row_bg = if self.states[idx] == StepState::Running { COL_RUN_BG } else { COL_SURFACE };
            let br = CreateSolidBrush(row_bg);
            FillRect(dis.hDC, &rc, br);
            let _ = DeleteObject(br);
            draw_toggle_switch(dis.hDC, rc, self.step_checked[idx], disabled, hovered, d);
            return;
        }
        if id == ID_NVIDIA_APP {
            FillRect(dis.hDC, &rc, self.brushes.surface);
            draw_toggle_switch(dis.hDC, rc, self.nvidia_checked, disabled, hovered, d);
            return;
        }
        if id == ID_APP_SILENT {
            FillRect(dis.hDC, &rc, self.brushes.bg);
            draw_toggle_switch(dis.hDC, rc, self.app_silent_checked, disabled, hovered, d);
            return;
        }

        // Labeled toggle switches inside Page 1 Recording Migration card
        if id == ID_REC_MOVE || id == ID_REC_TEMP {
            let on = if id == ID_REC_MOVE { self.rec_move_checked } else { self.rec_temp_checked };
            FillRect(dis.hDC, &rc, self.brushes.surface);
            draw_toggle_switch(dis.hDC, rc, on, disabled, hovered, d);
            let label = get_text(dis.hwndItem);
            draw_rect_text(
                dis.hDC,
                &label,
                RECT { left: rc.left + s(38), top: rc.top, right: rc.right, bottom: rc.bottom },
                self.fonts.small,
                if disabled { COL_TEXT_MUTED } else { COL_TEXT_SUB },
                (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
            );
            return;
        }

        // Circular checkmarks inside Page 2 grouped App list rows
        if (ID_APP_CHECK_BASE..ID_APP_CHECK_BASE + APP_COUNT as i32).contains(&id) {
            let idx = (id - ID_APP_CHECK_BASE) as usize;
            let row_bg = if self.app_checked[idx] { COL_ROW_SELECTED } else { COL_SURFACE };
            let br = CreateSolidBrush(row_bg);
            FillRect(dis.hDC, &rc, br);
            let _ = DeleteObject(br);
            draw_circle_check(dis.hDC, rc, self.app_checked[idx], disabled, hovered, d);
            return;
        }

        // Segmented control items
        let is_seg = id == ID_SELECT_ALL
            || id == ID_SELECT_NONE
            || id == ID_SELECT_SYSTEM
            || id == ID_APP_ALL
            || id == ID_APP_NONE;
        if is_seg {
            let seg_br = CreateSolidBrush(COL_SEG_TRACK);
            FillRect(dis.hDC, &rc, seg_br);
            let _ = DeleteObject(seg_br);
            let (bg, fg) = if disabled {
                (COL_SEG_TRACK, COL_BTN_DISABLED_TEXT)
            } else if pressed {
                (COL_BTN_SOFT_HOVER, COL_TEXT)
            } else if hovered {
                (COL_SURFACE, COL_TEXT)
            } else {
                (COL_SEG_TRACK, COL_TEXT_SUB)
            };
            if hovered || pressed {
                fill_round_rect(dis.hDC, rc, s(10), bg, None);
            }
            let label = get_text(dis.hwndItem);
            draw_rect_text(dis.hDC, &label, rc, self.fonts.small_bold, fg, (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0);
            return;
        }

        let is_log_btn = id == ID_LOG_COPY || id == ID_LOG_EXPORT || id == ID_LOG_DIR || id == ID_LOG_CLEAR;
        let is_primary = id == ID_ONE_CLICK || id == ID_BSOD_SCAN || id == ID_REC_APPLY;
        let is_exec = (ID_EXEC_BASE..ID_EXEC_BASE + STEP_COUNT as i32).contains(&id);
        let is_app_install = (ID_APP_INSTALL_BASE..ID_APP_INSTALL_BASE + APP_COUNT as i32).contains(&id);
        let is_app_site = (ID_APP_SITE_BASE..ID_APP_SITE_BASE + APP_COUNT as i32).contains(&id);
        let is_soft_blue = id == ID_NPI_WHITELIST;
        let is_danger = id == ID_NPI_DISABLE;
        let is_ghost = is_app_site || id == ID_OPEN_LOGS;

        // Paint exact parent background behind button so rounded corners have zero seam
        let bg_col = if is_log_btn {
            COL_LOG_HDR
        } else if id == ID_ONE_CLICK || id == ID_OPEN_LOGS {
            COL_BG
        } else if is_exec {
            let idx = (id - ID_EXEC_BASE) as usize;
            if self.states[idx] == StepState::Running { COL_RUN_BG } else { COL_SURFACE }
        } else if is_app_install {
            let idx = (id - ID_APP_INSTALL_BASE) as usize;
            if self.app_checked[idx] { COL_ROW_SELECTED } else { COL_SURFACE }
        } else if is_app_site {
            let idx = (id - ID_APP_SITE_BASE) as usize;
            if self.app_checked[idx] { COL_ROW_SELECTED } else { COL_SURFACE }
        } else {
            COL_SURFACE
        };
        let bg_br = CreateSolidBrush(bg_col);
        FillRect(dis.hDC, &rc, bg_br);
        let _ = DeleteObject(bg_br);

        let h = rc.bottom - rc.top;
        let (bg, fg, font, radius) = if is_primary {
            let f = if id == ID_ONE_CLICK { self.fonts.cta } else { self.fonts.small_bold };
            let r = if id == ID_ONE_CLICK { s(16) } else { s(14) };
            if disabled {
                (COL_BTN_DISABLED_BG, COL_BTN_DISABLED_TEXT, f, r)
            } else if pressed {
                (COL_INK_PRESS, COL_SURFACE, f, r)
            } else if hovered {
                (COL_INK_HOVER, COL_SURFACE, f, r)
            } else {
                (COL_INK, COL_SURFACE, f, r)
            }
        } else if is_danger && !disabled {
            let b = if pressed || hovered { COL_DANGER_HOVER } else { COL_DANGER_BG };
            (b, COL_DANGER_FG, self.fonts.small_bold, s(14))
        } else if is_soft_blue && !disabled {
            let b = if pressed || hovered { COL_ACCENT_SOFT_HOVER } else { COL_ACCENT_SOFT };
            (b, COL_RUN_FG, self.fonts.small_bold, s(14))
        } else if is_ghost {
            let r = s(12);
            if disabled {
                (bg_col, COL_BTN_DISABLED_TEXT, self.fonts.small, r)
            } else if pressed {
                (COL_BTN_SOFT_PRESS, COL_INK_HOVER, self.fonts.small, r)
            } else if hovered {
                (COL_ACCENT_SOFT, COL_INK_HOVER, self.fonts.small, r)
            } else {
                (bg_col, COL_TEXT_MUTED, self.fonts.small, r)
            }
        } else if is_exec || is_app_install {
            let r = h.max(s(14));
            if disabled {
                (COL_BTN_SOFT, COL_BTN_DISABLED_TEXT, self.fonts.small_bold, r)
            } else if pressed {
                (COL_INK_PRESS, COL_SURFACE, self.fonts.small_bold, r)
            } else if hovered {
                (COL_INK, COL_SURFACE, self.fonts.small_bold, r)
            } else {
                (COL_ACCENT_SOFT, COL_INK_HOVER, self.fonts.small_bold, r)
            }
        } else {
            // Flat borderless cool-tinted secondary button
            let r = s(14);
            if disabled {
                (COL_BTN_SOFT, COL_BTN_DISABLED_TEXT, self.fonts.small_bold, r)
            } else if pressed {
                (COL_BTN_SOFT_PRESS, COL_INK_HOVER, self.fonts.small_bold, r)
            } else if hovered {
                (COL_BTN_SOFT_HOVER, COL_INK_HOVER, self.fonts.small_bold, r)
            } else {
                (COL_BTN_SOFT, COL_TEXT_SUB, self.fonts.small_bold, r)
            }
        };

        if bg != bg_col {
            fill_round_rect(dis.hDC, rc, radius, bg, None);
        }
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
    let Some(hwnd_val) = begin_busy("正在执行优化…", steps.len()) else {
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
    let Some(hwnd_val) = begin_busy(&format!("正在下载安装 ({total} 款)…"), total) else {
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
                let z = WINDOW_EX_STYLE(0);

                let btn = |txt, id, font| {
                    create_control(w!("BUTTON"), txt, WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP, z, hwnd, id, instance, font, true)
                };

                let nav_btns = [
                    btn("系统优化", ID_NAV_OPT, fonts.body_bold),
                    btn("实用工具", ID_NAV_TOOLS, fonts.body_bold),
                    btn("软件安装", ID_NAV_APPS, fonts.body_bold),
                    btn("诊断日志", ID_NAV_LOGS, fonts.body_bold),
                ];

                let btn_cta = btn("一键优化 (15 项)", ID_ONE_CLICK, fonts.cta);
                let btn_open_logs = btn("查看日志 ›", ID_OPEN_LOGS, fonts.small_bold);

                // Page 0: Optimization (all 15 items default checked, Apple toggle switches)
                let btn_all = btn("全选", ID_SELECT_ALL, fonts.small_bold);
                let btn_none = btn("全不选", ID_SELECT_NONE, fonts.small_bold);
                let btn_sys = btn("仅系统项", ID_SELECT_SYSTEM, fonts.small_bold);
                let mut checks = [HWND::default(); STEP_COUNT];
                let mut exec_btns = [HWND::default(); STEP_COUNT];
                for i in 0..STEP_COUNT {
                    checks[i] = btn("", ID_CHECK_BASE + i as i32, fonts.body);
                    exec_btns[i] = btn("执行", ID_EXEC_BASE + i as i32, fonts.small_bold);
                }
                let nvidia_app = btn("", ID_NVIDIA_APP, fonts.small);

                // Page 1: Tools
                let btn_bsod_scan = btn("开始蓝屏分析", ID_BSOD_SCAN, fonts.small_bold);
                let btn_bsod_open = btn("打开 Minidump 目录", ID_BSOD_OPEN, fonts.small_bold);

                let edit_rec_target = create_control(
                    w!("EDIT"),
                    "",
                    WINDOW_STYLE(ES_AUTOHSCROLL as u32) | WS_TABSTOP,
                    z,
                    hwnd,
                    ID_REC_EDIT,
                    instance,
                    fonts.body,
                    false,
                );
                let rec_ph = wide("新路径，例如 D:\\Videos\\NVIDIA");
                SendMessageW(edit_rec_target, 0x1501, WPARAM(1), LPARAM(rec_ph.as_ptr() as isize));
                let btn_rec_browse = btn("浏览目录", ID_REC_BROWSE, fonts.small_bold);
                let chk_rec_move = btn("同时迁移已有录制文件", ID_REC_MOVE, fonts.small);
                let chk_rec_temp = btn("同步修改 Temp 缓存目录", ID_REC_TEMP, fonts.small);
                let btn_rec_apply = btn("开始迁移路径", ID_REC_APPLY, fonts.small_bold);
                let btn_rec_refresh = btn("刷新路径", ID_REC_REFRESH, fonts.small_bold);

                let btn_npi_dl = btn(if tools::has_embedded_npi() { "释放 NPI" } else { "下载 NPI" }, ID_NPI_DOWNLOAD, fonts.small_bold);
                let btn_npi_open = btn("打开 NPI", ID_NPI_OPEN, fonts.small_bold);
                let edit_npi_exe = create_control(
                    w!("EDIT"),
                    "",
                    WINDOW_STYLE(ES_AUTOHSCROLL as u32) | WS_TABSTOP,
                    z,
                    hwnd,
                    ID_NPI_EXE_EDIT,
                    instance,
                    fonts.body,
                    false,
                );
                let npi_ph = wide("输入程序名（如 cs2.exe）或点击右侧选择");
                SendMessageW(edit_npi_exe, 0x1501, WPARAM(1), LPARAM(npi_ph.as_ptr() as isize));
                let btn_npi_browse = btn("选择 EXE", ID_NPI_BROWSE, fonts.small_bold);
                let btn_npi_scan = btn("扫描运行程序", ID_NPI_SCAN, fonts.small_bold);
                let btn_npi_disable = btn("关闭覆盖层", ID_NPI_DISABLE, fonts.small_bold);
                let btn_npi_whitelist = btn("开启白名单", ID_NPI_WHITELIST, fonts.small_bold);
                let btn_npi_default = btn("恢复默认", ID_NPI_DEFAULT, fonts.small_bold);
                let list_npi_rules = create_control(
                    w!("LISTBOX"),
                    "",
                    WINDOW_STYLE(LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32) | WS_VSCROLL | WS_TABSTOP,
                    z,
                    hwnd,
                    ID_NPI_LIST,
                    instance,
                    fonts.small,
                    false,
                );

                // Page 2: Apps
                let btn_app_all = btn("全选", ID_APP_ALL, fonts.small_bold);
                let btn_app_none = btn("全不选", ID_APP_NONE, fonts.small_bold);
                let chk_app_silent = btn("", ID_APP_SILENT, fonts.small);
                let mut app_checks = [HWND::default(); APP_COUNT];
                let mut app_install_btns = [HWND::default(); APP_COUNT];
                let mut app_site_btns = [HWND::default(); APP_COUNT];
                for i in 0..APP_COUNT {
                    app_checks[i] = btn("", ID_APP_CHECK_BASE + i as i32, fonts.body);
                    app_install_btns[i] = btn("安装", ID_APP_INSTALL_BASE + i as i32, fonts.small_bold);
                    app_site_btns[i] = btn("官网", ID_APP_SITE_BASE + i as i32, fonts.small);
                }

                // Page 3: Logs
                let btn_copy = btn("复制", ID_LOG_COPY, fonts.small_bold);
                let btn_export = btn("导出", ID_LOG_EXPORT, fonts.small_bold);
                let btn_log_dir = btn("打开目录", ID_LOG_DIR, fonts.small_bold);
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
                    app_icon,
                    dpi,
                    rich_edit: rich_ok,
                    page: Page::Optimize,
                    fonts,
                    brushes,
                    layout: Layout::default(),
                    app_icons,
                    last_log_ts: String::new(),
                    last_log_text: "就绪。".to_string(),
                    last_log_level: Level::Info,
                    nav_btns,
                    btn_cta,
                    btn_open_logs,
                    checks,
                    step_checked: [true; STEP_COUNT],
                    exec_btns,
                    nvidia_app,
                    nvidia_checked: true,
                    btn_all,
                    btn_none,
                    btn_sys,
                    states: [StepState::Idle; STEP_COUNT],
                    bsod_status: tools::bsod_quick_status(),
                    btn_bsod_scan,
                    btn_bsod_open,
                    rec_current_path: "正在读取…".to_string(),
                    edit_rec_target,
                    btn_rec_browse,
                    chk_rec_move,
                    rec_move_checked: true,
                    chk_rec_temp,
                    rec_temp_checked: true,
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
                    app_checked: [false; APP_COUNT],
                    app_install_btns,
                    app_site_btns,
                    app_installed: [false; APP_COUNT],
                    btn_app_all,
                    btn_app_none,
                    chk_app_silent,
                    app_silent_checked: false,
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
                state.append_log("就绪。点击左侧导航切换「系统优化 / 实用工具 / 软件安装 / 诊断日志」。");
                state.append_log(&format!("诊断日志自动保存至: {}", logger::current_log_path().display()));
                state.append_log("提示：本工具以管理员权限运行；重要数据请先备份。");
                state.refresh_controls();

                APP.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut() {
                        *g = Some(state);
                    }
                });
                logger::write_trace(Level::Info, "UI WM_CREATE 完成，启动后台环境探测线程");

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
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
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
                    SetTextColor(hdc, COL_TEXT);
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
                                    return Some(app.layout.sb_progress);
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

                if kill_timer {
                    let _ = KillTimer(hwnd, TIMER_ANIM_ID);
                }
                if let Some((list_hwnd, rules)) = npi_list_and_rules {
                    reload_npi_rules_detached(list_hwnd, &rules);
                }
                if let Some(t) = log_target {
                    let mut last_meta = None;
                    for line in pending_logs {
                        let (ts, lvl) = append_log_detached(t, &line);
                        last_meta = Some((ts, line, lvl));
                    }
                    if let Some((ts, text, lvl)) = last_meta {
                        APP.with(|cell| {
                            if let Ok(mut g) = cell.try_borrow_mut() {
                                if let Some(a) = g.as_mut() {
                                    a.last_log_ts = ts;
                                    a.last_log_text = text;
                                    a.last_log_level = lvl;
                                }
                            }
                        });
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

                    let ctx = APP.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| {
                            g.as_ref().map(|app| (app.handles(), app.log_target(), app.page))
                        })
                    });
                    let Some((handles, log_t, cur_page)) = ctx else {
                        return LRESULT(0);
                    };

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
                        ID_NAV_LOGS | ID_OPEN_LOGS => switch_to(Page::Logs),

                        ID_ONE_CLICK => match cur_page {
                            Page::Optimize => {
                                let (steps, nv) = APP.with(|cell| {
                                    cell.try_borrow()
                                        .ok()
                                        .and_then(|g| g.as_ref().map(|a| {
                                            let st: Vec<usize> = (0..STEP_COUNT).filter(|&i| a.step_checked[i]).collect();
                                            (st, a.nvidia_checked)
                                        }))
                                        .unwrap_or_default()
                                });
                                if steps.is_empty() {
                                    push_log("请至少勾选一项后再点击「一键优化」。");
                                } else {
                                    act = Action::Opt(steps, nv);
                                }
                            }
                            Page::Tools => act = Action::BsodScan,
                            Page::Apps => {
                                let (idxs, silent) = APP.with(|cell| {
                                    cell.try_borrow()
                                        .ok()
                                        .and_then(|g| g.as_ref().map(|a| {
                                            let ix: Vec<usize> = (0..APP_COUNT).filter(|&i| a.app_checked[i]).collect();
                                            (ix, a.app_silent_checked)
                                        }))
                                        .unwrap_or_default()
                                });
                                if idxs.is_empty() {
                                    push_log("请至少勾选一款软件后再点击批量安装。");
                                } else {
                                    act = Action::AppsBatch(idxs, silent);
                                }
                            }
                            Page::Logs => act = Action::ExportLog,
                        },

                        // Optimization toggles & batch selection
                        ID_SELECT_ALL => {
                            APP.with(|cell| {
                                if let Ok(mut g) = cell.try_borrow_mut() {
                                    if let Some(a) = g.as_mut() { a.step_checked = [true; STEP_COUNT]; }
                                }
                            });
                            refresh_now();
                        }
                        ID_SELECT_NONE => {
                            APP.with(|cell| {
                                if let Ok(mut g) = cell.try_borrow_mut() {
                                    if let Some(a) = g.as_mut() { a.step_checked = [false; STEP_COUNT]; }
                                }
                            });
                            refresh_now();
                        }
                        ID_SELECT_SYSTEM => {
                            APP.with(|cell| {
                                if let Ok(mut g) = cell.try_borrow_mut() {
                                    if let Some(a) = g.as_mut() {
                                        for i in 0..STEP_COUNT { a.step_checked[i] = i < 8; }
                                    }
                                }
                            });
                            refresh_now();
                        }
                        x if (ID_CHECK_BASE..ID_CHECK_BASE + STEP_COUNT as i32).contains(&x) => {
                            let idx = (x - ID_CHECK_BASE) as usize;
                            APP.with(|cell| {
                                if let Ok(mut g) = cell.try_borrow_mut() {
                                    if let Some(a) = g.as_mut() { a.step_checked[idx] = !a.step_checked[idx]; }
                                }
                            });
                            refresh_now();
                        }
                        ID_NVIDIA_APP => {
                            APP.with(|cell| {
                                if let Ok(mut g) = cell.try_borrow_mut() {
                                    if let Some(a) = g.as_mut() { a.nvidia_checked = !a.nvidia_checked; }
                                }
                            });
                            refresh_now();
                        }
                        x if (ID_EXEC_BASE..ID_EXEC_BASE + STEP_COUNT as i32).contains(&x) => {
                            let nv = APP.with(|cell| cell.try_borrow().ok().and_then(|g| g.as_ref().map(|a| a.nvidia_checked)).unwrap_or(true));
                            act = Action::Opt(vec![(x - ID_EXEC_BASE) as usize], nv);
                        }

                        // Logs toolbar
                        ID_LOG_COPY => act = Action::CopyLog,
                        ID_LOG_EXPORT => act = Action::ExportLog,
                        ID_LOG_DIR => act = Action::OpenLogDir,
                        ID_LOG_CLEAR => act = Action::ClearLog,

                        // Tools page
                        ID_BSOD_SCAN => act = Action::BsodScan,
                        ID_BSOD_OPEN => act = Action::OpenMinidump,
                        ID_REC_BROWSE => act = Action::BrowseRec,
                        ID_REC_REFRESH => act = Action::RecRefresh,
                        ID_REC_MOVE => {
                            APP.with(|cell| {
                                if let Ok(mut g) = cell.try_borrow_mut() {
                                    if let Some(a) = g.as_mut() { a.rec_move_checked = !a.rec_move_checked; }
                                }
                            });
                            let _ = InvalidateRect(handles.chk_rec_move, None, false);
                        }
                        ID_REC_TEMP => {
                            APP.with(|cell| {
                                if let Ok(mut g) = cell.try_borrow_mut() {
                                    if let Some(a) = g.as_mut() { a.rec_temp_checked = !a.rec_temp_checked; }
                                }
                            });
                            let _ = InvalidateRect(handles.chk_rec_temp, None, false);
                        }
                        ID_REC_APPLY => {
                            let (mv, tmp) = APP.with(|cell| {
                                cell.try_borrow()
                                    .ok()
                                    .and_then(|g| g.as_ref().map(|a| (a.rec_move_checked, a.rec_temp_checked)))
                                    .unwrap_or((true, true))
                            });
                            act = Action::RecMigrate(get_text(handles.edit_rec_target), mv, tmp);
                        }
                        ID_NPI_DOWNLOAD => act = Action::NpiDownload,
                        ID_NPI_OPEN => act = Action::OpenNpiGui,
                        ID_NPI_BROWSE => act = Action::BrowseExe,
                        ID_NPI_SCAN => act = Action::NpiScan,
                        ID_NPI_DISABLE => act = Action::NpiApply(get_text(handles.edit_npi_exe), OverlayMode::Disable),
                        ID_NPI_WHITELIST => act = Action::NpiApply(get_text(handles.edit_npi_exe), OverlayMode::Whitelist),
                        ID_NPI_DEFAULT => act = Action::NpiApply(get_text(handles.edit_npi_exe), OverlayMode::Default),

                        // Apps page
                        ID_APP_ALL => {
                            APP.with(|cell| {
                                if let Ok(mut g) = cell.try_borrow_mut() {
                                    if let Some(a) = g.as_mut() { a.app_checked = [true; APP_COUNT]; }
                                }
                            });
                            refresh_now();
                        }
                        ID_APP_NONE => {
                            APP.with(|cell| {
                                if let Ok(mut g) = cell.try_borrow_mut() {
                                    if let Some(a) = g.as_mut() { a.app_checked = [false; APP_COUNT]; }
                                }
                            });
                            refresh_now();
                        }
                        ID_APP_SILENT => {
                            APP.with(|cell| {
                                if let Ok(mut g) = cell.try_borrow_mut() {
                                    if let Some(a) = g.as_mut() { a.app_silent_checked = !a.app_silent_checked; }
                                }
                            });
                            let _ = InvalidateRect(handles.chk_app_silent, None, false);
                        }
                        x if (ID_APP_CHECK_BASE..ID_APP_CHECK_BASE + APP_COUNT as i32).contains(&x) => {
                            let idx = (x - ID_APP_CHECK_BASE) as usize;
                            APP.with(|cell| {
                                if let Ok(mut g) = cell.try_borrow_mut() {
                                    if let Some(a) = g.as_mut() { a.app_checked[idx] = !a.app_checked[idx]; }
                                }
                            });
                            refresh_now();
                        }
                        x if (ID_APP_INSTALL_BASE..ID_APP_INSTALL_BASE + APP_COUNT as i32).contains(&x) => {
                            let idx = (x - ID_APP_INSTALL_BASE) as usize;
                            let silent = APP.with(|cell| cell.try_borrow().ok().and_then(|g| g.as_ref().map(|a| a.app_silent_checked)).unwrap_or(false));
                            act = Action::AppsBatch(vec![idx], silent);
                        }
                        x if (ID_APP_SITE_BASE..ID_APP_SITE_BASE + APP_COUNT as i32).contains(&x) => {
                            act = Action::OpenAppSite((x - ID_APP_SITE_BASE) as usize);
                        }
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
                            APP.with(|cell| {
                                if let Ok(mut g) = cell.try_borrow_mut() {
                                    if let Some(a) = g.as_mut() {
                                        a.last_log_ts = ts;
                                        a.last_log_text = "界面日志已清空（完整会话记录仍保留在磁盘日志文件中）。".to_string();
                                        a.last_log_level = lvl;
                                    }
                                }
                            });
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
                        Action::BsodScan => start_tool_job("正在分析蓝屏日志…", |log, h| {
                            let summary = tools::run_bsod_analysis(log);
                            post_event(h, UiEvent::BsodStatus(summary));
                        }),
                        Action::RecRefresh => start_tool_job("正在刷新录制路径…", |log, h| {
                            let p = tools::get_nvidia_recording_path();
                            log(format!("当前 NVIDIA App 录制路径: {p}"));
                            post_event(h, UiEvent::RecPath(p));
                        }),
                        Action::RecMigrate(target, mv, tmp) => start_tool_job("正在迁移录制路径…", move |log, h| {
                            tools::migrate_nvidia_recording_path(&target, mv, tmp, log);
                            let p = tools::get_nvidia_recording_path();
                            post_event(h, UiEvent::RecPath(p));
                        }),
                        Action::NpiDownload => start_tool_job("正在准备 NPI…", |log, h| {
                            let _ = tools::ensure_npi_downloaded(log);
                            post_event(h, UiEvent::NpiChanged);
                        }),
                        Action::NpiApply(exe, mode) => start_tool_job("正在写入 NVIDIA 配置…", move |log, h| {
                            tools::apply_overlay_rule(&exe, mode, log);
                            post_event(h, UiEvent::NpiChanged);
                        }),
                        Action::NpiScan => start_tool_job("正在扫描运行中的程序…", |log, _| {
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
                            if !app.app_icon.is_invalid() {
                                let _ = DestroyIcon(app.app_icon);
                                app.app_icon = HICON::default();
                            }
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
