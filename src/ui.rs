//! Modern native Win32 UI for rust-optimizer.
//!
//! Pure Win32 + Common Controls v6 + optional RichEdit (Msftedit.dll) with
//! Per-Monitor V2 DPI scaling, double-buffered GDI card rendering, owner-drawn
//! rounded buttons with hover states, live per-step status pills, an animated
//! progress bar, and a color-coded dark console log.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWCP_ROUND, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateRoundRectRgn, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect,
    GetMonitorInfoW, InvalidateRect, LineTo, MonitorFromPoint, MoveToEx, Polygon, RoundRect,
    SelectClipRgn, SelectObject, SetBkColor, SetBkMode, SetTextColor, BACKGROUND_MODE,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DRAW_TEXT_FORMAT,
    DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT, DT_SINGLELINE, DT_VCENTER,
    FF_DONTCARE, FW_BOLD, FW_NORMAL, FW_SEMIBOLD, HBRUSH, HDC, HFONT, MONITORINFO,
    MONITOR_DEFAULTTOPRIMARY, NULL_BRUSH, OPAQUE, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID,
    SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::SystemInformation::GetLocalTime;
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
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::tasks::{self, StepOutcome, CATEGORY_TITLES, STEP_META};

// ---------------------------------------------------------------- constants

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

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

const WM_APP_UPDATE: u32 = WM_APP + 1;
const TIMER_ANIM_ID: usize = 1;
const CF_UNICODETEXT_FMT: u32 = 13;

// Logical pixel baseline (at 96 DPI)
const BASE_CLIENT_W: i32 = 1060;
const BASE_CLIENT_H: i32 = 634;
const MIN_CLIENT_W: i32 = 900;
const MIN_CLIENT_H: i32 = 610;

// ---------------------------------------------------------------- palette

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

const COL_BG: COLORREF = rgb(0xF3, 0xF5, 0xF8);
const COL_SURFACE: COLORREF = rgb(0xFF, 0xFF, 0xFF);
const COL_SURFACE_HDR: COLORREF = rgb(0xFA, 0xFB, 0xFD);
const COL_BORDER: COLORREF = rgb(0xDF, 0xE4, 0xEC);
const COL_DIVIDER: COLORREF = rgb(0xEB, 0xEF, 0xF5);
const COL_TEXT: COLORREF = rgb(0x18, 0x1C, 0x24);
const COL_TEXT_SUB: COLORREF = rgb(0x5B, 0x65, 0x74);
const COL_TEXT_MUTED: COLORREF = rgb(0x84, 0x90, 0xA0);

const COL_ACCENT: COLORREF = rgb(0x00, 0x67, 0xC0);
const COL_ACCENT_HOVER: COLORREF = rgb(0x00, 0x58, 0xA8);
const COL_ACCENT_PRESS: COLORREF = rgb(0x00, 0x48, 0x8A);
const COL_ACCENT_SOFT: COLORREF = rgb(0xEB, 0xF3, 0xFC);
const COL_ACCENT_DISABLED: COLORREF = rgb(0xA6, 0xB8, 0xCC);
const COL_ACCENT_SHIMMER: COLORREF = rgb(0x58, 0xA6, 0xFF);

const COL_BTN_BG: COLORREF = rgb(0xFF, 0xFF, 0xFF);
const COL_BTN_HOVER: COLORREF = rgb(0xEE, 0xF3, 0xF9);
const COL_BTN_PRESS: COLORREF = rgb(0xE1, 0xE9, 0xF3);
const COL_BTN_BORDER: COLORREF = rgb(0xD2, 0xD9, 0xE3);
const COL_BTN_BORDER_HOVER: COLORREF = rgb(0xAE, 0xBE, 0xD3);
const COL_BTN_DISABLED_TEXT: COLORREF = rgb(0xA3, 0xAD, 0xBA);

const COL_TRACK: COLORREF = rgb(0xE6, 0xEA, 0xF1);
const COL_GUIDE: COLORREF = rgb(0xCB, 0xD5, 0xE1);

// Status pill colors
const COL_IDLE_BG: COLORREF = rgb(0xF0, 0xF2, 0xF6);
const COL_IDLE_FG: COLORREF = rgb(0x64, 0x70, 0x81);
const COL_QUEUE_BG: COLORREF = rgb(0xEE, 0xF2, 0xF7);
const COL_QUEUE_FG: COLORREF = rgb(0x47, 0x55, 0x69);
const COL_RUN_BG: COLORREF = rgb(0xE8, 0xF2, 0xFD);
const COL_RUN_FG: COLORREF = rgb(0x00, 0x60, 0xB8);
const COL_OK_BG: COLORREF = rgb(0xE6, 0xF4, 0xEA);
const COL_OK_FG: COLORREF = rgb(0x13, 0x73, 0x33);
const COL_OK_BORDER: COLORREF = rgb(0xC5, 0xE3, 0xCF);
const COL_WARN_BG: COLORREF = rgb(0xFE, 0xF5, 0xDC);
const COL_WARN_FG: COLORREF = rgb(0x9A, 0x5B, 0x00);
const COL_WARN_BORDER: COLORREF = rgb(0xF0, 0xDC, 0xA2);
const COL_FAIL_BG: COLORREF = rgb(0xFC, 0xE8, 0xE6);
const COL_FAIL_FG: COLORREF = rgb(0xC5, 0x22, 0x1F);

// Dark console log colors
const COL_LOG_BG: COLORREF = rgb(0x16, 0x1B, 0x22);
const COL_LOG_TEXT: COLORREF = rgb(0xD6, 0xDC, 0xE5);
const COL_LOG_TIME: COLORREF = rgb(0x76, 0x83, 0x90);
const COL_LOG_BLUE: COLORREF = rgb(0x6C, 0xB6, 0xFF);
const COL_LOG_GREEN: COLORREF = rgb(0x57, 0xAB, 0x5A);
const COL_LOG_AMBER: COLORREF = rgb(0xE3, 0xB3, 0x41);
const COL_LOG_RED: COLORREF = rgb(0xFF, 0x7B, 0x72);

// ---------------------------------------------------------------- events & state

enum UiEvent {
    Log(String),
    StepStart(usize),
    StepDone {
        step_idx: usize,
        outcome: StepOutcome,
    },
    JobDone,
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

impl Default for Fonts {
    fn default() -> Self {
        Self {
            title: HFONT::default(),
            section: HFONT::default(),
            body: HFONT::default(),
            body_bold: HFONT::default(),
            small: HFONT::default(),
            small_bold: HFONT::default(),
            cta: HFONT::default(),
            log: HFONT::default(),
        }
    }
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
            title: mk(14.0, FW_BOLD.0 as i32, ui),
            section: mk(9.5, FW_BOLD.0 as i32, ui),
            body: mk(9.0, FW_NORMAL.0 as i32, ui),
            body_bold: mk(9.0, FW_SEMIBOLD.0 as i32, ui),
            small: mk(8.0, FW_NORMAL.0 as i32, ui),
            small_bold: mk(8.0, FW_SEMIBOLD.0 as i32, ui),
            cta: mk(10.0, FW_SEMIBOLD.0 as i32, ui),
            log: mk(9.0, FW_NORMAL.0 as i32, mono),
        }
    }

    unsafe fn destroy(&mut self) {
        let handles = [
            &mut self.title,
            &mut self.section,
            &mut self.body,
            &mut self.body_bold,
            &mut self.small,
            &mut self.small_bold,
            &mut self.cta,
            &mut self.log,
        ];
        for h in handles {
            if !h.is_invalid() {
                let _ = DeleteObject(*h);
                *h = HFONT::default();
            }
        }
    }
}

struct Brushes {
    bg: HBRUSH,
    surface: HBRUSH,
    accent_soft: HBRUSH,
    log_bg: HBRUSH,
}

impl Brushes {
    unsafe fn create() -> Self {
        Self {
            bg: CreateSolidBrush(COL_BG),
            surface: CreateSolidBrush(COL_SURFACE),
            accent_soft: CreateSolidBrush(COL_ACCENT_SOFT),
            log_bg: CreateSolidBrush(COL_LOG_BG),
        }
    }
    unsafe fn destroy(&mut self) {
        if !self.bg.is_invalid() {
            let _ = DeleteObject(self.bg);
            self.bg = HBRUSH::default();
        }
        if !self.surface.is_invalid() {
            let _ = DeleteObject(self.surface);
            self.surface = HBRUSH::default();
        }
        if !self.accent_soft.is_invalid() {
            let _ = DeleteObject(self.accent_soft);
            self.accent_soft = HBRUSH::default();
        }
        if !self.log_bg.is_invalid() {
            let _ = DeleteObject(self.log_bg);
            self.log_bg = HBRUSH::default();
        }
    }
}

struct Layout {
    client_w: i32,
    client_h: i32,
    header_h: i32,
    left_x: i32,
    left_w: i32,
    toolbar_y: i32,
    toolbar_h: i32,
    cards: [RECT; 4],
    card_hdr_h: i32,
    row_rects: [RECT; 13],
    sub_row_rect: RECT,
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
            header_h: 62,
            left_x: 16,
            left_w: 574,
            toolbar_y: 74,
            toolbar_h: 26,
            cards: [z; 4],
            card_hdr_h: 24,
            row_rects: [z; 13],
            sub_row_rect: z,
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
    fonts: Fonts,
    brushes: Brushes,
    layout: Layout,
    checks: [HWND; 13],
    exec_btns: [HWND; 13],
    nvidia_app: HWND,
    btn_all: HWND,
    btn_none: HWND,
    btn_sys: HWND,
    btn_cta: HWND,
    btn_copy: HWND,
    btn_clear: HWND,
    log: HWND,
    states: [StepState; 13],
    running: bool,
    job_total: usize,
    job_done: usize,
    current_step: Option<usize>,
    anim_tick: i32,
    raw_log: String,
}

thread_local! {
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct HoverState {
    hovered: bool,
    tracking: bool,
}

// ---------------------------------------------------------------- helpers

fn sc(val: i32, dpi: u32) -> i32 {
    ((val as f32 * dpi as f32) / 96.0).round() as i32
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn timestamp_now() -> String {
    unsafe {
        let st = GetLocalTime();
        format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
    }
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

unsafe fn fill_round_rect(
    hdc: HDC,
    r: RECT,
    radius: i32,
    fill: COLORREF,
    border: Option<COLORREF>,
) {
    let brush = CreateSolidBrush(fill);
    let old_brush = SelectObject(hdc, brush);
    let pen = border.map(|c| CreatePen(PS_SOLID, 1, c));
    let old_pen = if let Some(p) = pen {
        SelectObject(hdc, p)
    } else {
        let np = CreatePen(PS_SOLID, 1, fill);
        let op = SelectObject(hdc, np);
        // keep temporarily by returning via helper? easier: draw borderless with same color
        let _ = RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius, radius);
        SelectObject(hdc, op);
        SelectObject(hdc, old_brush);
        let _ = DeleteObject(np);
        let _ = DeleteObject(brush);
        return;
    };
    let _ = RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
    if let Some(p) = pen {
        let _ = DeleteObject(p);
    }
    let _ = DeleteObject(brush);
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
    // strip null terminator for slice passed to DrawTextW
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
                // SetClipboardData takes ownership of hmem on success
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

// ---------------------------------------------------------------- button subclass for hover + hand cursor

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
                    (*state).tracking = true;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            WM_MOUSELEAVE => {
                if !state.is_null() {
                    (*state).hovered = false;
                    (*state).tracking = false;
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
    parent: HWND,
    id: i32,
    instance: HINSTANCE,
    font: HFONT,
    subclass_hover: bool,
) -> HWND {
    let text_w = wide(text);
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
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

// ---------------------------------------------------------------- log rendering

fn classify_log_color(line: &str) -> (COLORREF, bool) {
    if line.starts_with('▶') {
        (COL_LOG_BLUE, true)
    } else if line.starts_with('✔') {
        (COL_LOG_GREEN, true)
    } else if line.starts_with('✘') {
        (COL_LOG_RED, true)
    } else if line.starts_with('▲') || line.starts_with('⊘') {
        (COL_LOG_AMBER, true)
    } else if line.contains("失败")
        || line.contains("错误")
        || line.contains("缺失")
        || line.contains("拿不到")
        || line.contains("未安装")
        || line.contains("未内置")
        || line.contains("缺少")
    {
        (COL_LOG_RED, false)
    } else if line.contains("跳过")
        || line.contains("已存在")
        || line.contains("已安装")
        || line.contains("已启用")
        || line.contains("注意:")
        || line.contains("未处理")
        || line.contains("fallback")
    {
        (COL_LOG_AMBER, false)
    } else if line.contains("完成")
        || line.contains("已添加")
        || line.contains("已关闭")
        || line.contains("已禁用")
        || line.contains("已写入")
        || line.contains("已卸载")
        || line.contains("已清理")
        || line.contains("已精简")
        || line.contains("已重启")
        || line.contains("已把")
    {
        (COL_LOG_GREEN, false)
    } else {
        (COL_LOG_TEXT, false)
    }
}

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

impl AppState {
    fn append_log(&mut self, line: &str) {
        let ts = timestamp_now();
        let full = format!("[{ts}] {line}\r\n");
        self.raw_log.push_str(&full);
        unsafe {
            if self.rich_edit {
                rich_append(self.log, &format!("[{ts}] "), COL_LOG_TIME, false);
                let (col, bold) = classify_log_color(line);
                rich_append(self.log, &format!("{line}\r\n"), col, bold);
            } else {
                let len = GetWindowTextLengthW(self.log);
                SendMessageW(self.log, EM_SETSEL, WPARAM(len as usize), LPARAM(len as isize));
                let w = wide(&full);
                SendMessageW(self.log, EM_REPLACESEL, WPARAM(0), LPARAM(w.as_ptr() as isize));
            }
            SendMessageW(self.log, WM_VSCROLL, WPARAM(SB_BOTTOM.0 as usize), LPARAM(0));
        }
    }

    fn clear_log(&mut self) {
        self.raw_log.clear();
        unsafe {
            let _ = SetWindowTextW(self.log, w!(""));
            if self.rich_edit {
                SendMessageW(self.log, EM_SETBKGNDCOLOR, WPARAM(0), LPARAM(COL_LOG_BG.0 as isize));
            }
        }
        self.append_log("日志已清空。");
    }

    fn selected_count(&self) -> usize {
        unsafe { (0..13).filter(|&i| is_checked(self.checks[i])).count() }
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

    fn refresh_controls(&self) {
        let count = self.selected_count();
        let busy = self.running;
        unsafe {
            for i in 0..13 {
                let _ = EnableWindow(self.checks[i], !busy);
                let _ = EnableWindow(self.exec_btns[i], !busy);
            }
            let gpu_checked = is_checked(self.checks[11]);
            let _ = EnableWindow(self.nvidia_app, !busy && gpu_checked);
            let _ = EnableWindow(self.btn_all, !busy);
            let _ = EnableWindow(self.btn_none, !busy);
            let _ = EnableWindow(self.btn_sys, !busy);
            let _ = EnableWindow(self.btn_cta, !busy && count > 0);
            let _ = EnableWindow(self.btn_clear, !busy);

            let cta_label = if busy {
                format!("正在执行 ({}/{})...", self.job_done + 1, self.job_total.max(1))
            } else if count == 0 {
                "请至少勾选 1 项".to_string()
            } else {
                format!("一键优化（执行 {count} 项）")
            };
            set_text(self.btn_cta, &cta_label);
            let _ = InvalidateRect(self.btn_cta, None, false);
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    fn apply_fonts(&self) {
        unsafe {
            for i in 0..13 {
                set_font(self.checks[i], self.fonts.body);
                set_font(self.exec_btns[i], self.fonts.small_bold);
            }
            set_font(self.nvidia_app, self.fonts.small);
            set_font(self.btn_all, self.fonts.small_bold);
            set_font(self.btn_none, self.fonts.small_bold);
            set_font(self.btn_sys, self.fonts.small_bold);
            set_font(self.btn_cta, self.fonts.cta);
            set_font(self.btn_copy, self.fonts.small_bold);
            set_font(self.btn_clear, self.fonts.small_bold);
            set_font(self.log, self.fonts.log);
        }
    }

    fn compute_and_apply_layout(&mut self, client_w: i32, client_h: i32) {
        let d = self.dpi;
        let s = |v: i32| sc(v, d);

        let pad_x = s(16);
        let gutter = s(14);
        let header_h = s(62);
        let top_y = header_h + s(12);
        let bottom_pad = s(12);
        let toolbar_h = s(26);
        let cards_top = top_y + toolbar_h + s(8);
        let card_gap = s(8);
        let card_hdr_h = s(24);
        let row_h = s(26);
        let sub_h = s(22);
        let inner_top = s(3);
        let inner_bot = s(4);
        let inner_x = s(12);

        // Left column stays comfortably sized; extra horizontal room expands the log console
        let max_left = (client_w - pad_x * 2 - gutter - s(300)).max(s(500));
        let left_w = s(574).min(max_left);
        let left_x = pad_x;

        let right_x = left_x + left_w + gutter;
        let right_w = (client_w - right_x - pad_x).max(s(260));

        // Toolbar buttons
        unsafe {
            let mut bx = left_x;
            let _ = MoveWindow(self.btn_all, bx, top_y, s(56), toolbar_h, true);
            bx += s(62);
            let _ = MoveWindow(self.btn_none, bx, top_y, s(64), toolbar_h, true);
            bx += s(70);
            let _ = MoveWindow(self.btn_sys, bx, top_y, s(82), toolbar_h, true);
        }

        // Group cards & rows
        let counts: [usize; 4] = std::array::from_fn(|cat| {
            STEP_META.iter().filter(|m| m.category == cat).count()
        });
        let mut cy = cards_top;
        let mut row_rects = [RECT::default(); 13];
        let mut cards = [RECT::default(); 4];
        let mut sub_row_rect = RECT::default();

        let btn_w = s(52);
        let btn_h = s(20);
        let pill_w = s(54);
        let hint_w = s(106);

        let mut step_cursor = 0usize;
        for (cat, &cnt) in counts.iter().enumerate() {
            let extra_sub = if cat == 3 { sub_h } else { 0 };
            let ch = card_hdr_h + inner_top + cnt as i32 * row_h + extra_sub + inner_bot;
            let rc = RECT {
                left: left_x,
                top: cy,
                right: left_x + left_w,
                bottom: cy + ch,
            };
            cards[cat] = rc;

            let mut ry = cy + card_hdr_h + inner_top;
            for _ in 0..cnt {
                let i = step_cursor;
                step_cursor += 1;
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
                let check_w = (check_right - check_x).max(s(180));
                let ctrl_y = ry + (row_h - s(20)) / 2;
                let btn_y = ry + (row_h - btn_h) / 2;
                unsafe {
                    let _ = MoveWindow(self.checks[i], check_x, ctrl_y, check_w, s(20), true);
                    let _ = MoveWindow(self.exec_btns[i], btn_x, btn_y, btn_w, btn_h, true);
                }
                ry += row_h;

                if i == 11 {
                    // Indented NVIDIA App sub-option under GPU driver step
                    sub_row_rect = RECT {
                        left: rc.left + inner_x,
                        top: ry,
                        right: rc.right - inner_x,
                        bottom: ry + sub_h,
                    };
                    unsafe {
                        let _ = MoveWindow(
                            self.nvidia_app,
                            rc.left + inner_x + s(24),
                            ry + (sub_h - s(18)) / 2,
                            (left_w - inner_x * 2 - s(28)).max(s(200)),
                            s(18),
                            true,
                        );
                    }
                    ry += sub_h;
                }
            }

            cy += ch + card_gap;
        }

        let left_bottom = cards[3].bottom;

        // Right column: Action card
        let action_h = s(132);
        let action_card = RECT {
            left: right_x,
            top: top_y,
            right: right_x + right_w,
            bottom: top_y + action_h,
        };
        let action_pad = s(16);
        let progress_rect = RECT {
            left: action_card.left + action_pad,
            top: action_card.top + s(60),
            right: action_card.right - action_pad,
            bottom: action_card.top + s(68),
        };
        unsafe {
            let _ = MoveWindow(
                self.btn_cta,
                action_card.left + action_pad,
                action_card.top + s(82),
                right_w - action_pad * 2,
                s(36),
                true,
            );
        }

        // Right column: Log card fills down to max(left_bottom, client_h - bottom_pad)
        let log_top = action_card.bottom + s(10);
        let log_bottom = (client_h - bottom_pad).max(left_bottom);
        let log_card = RECT {
            left: right_x,
            top: log_top,
            right: right_x + right_w,
            bottom: log_bottom,
        };
        let log_hdr_h = s(34);
        unsafe {
            let b_h = s(22);
            let b_y = log_card.top + (log_hdr_h - b_h) / 2;
            let clear_w = s(48);
            let copy_w = s(48);
            let clear_x = log_card.right - s(10) - clear_w;
            let copy_x = clear_x - s(6) - copy_w;
            let _ = MoveWindow(self.btn_clear, clear_x, b_y, clear_w, b_h, true);
            let _ = MoveWindow(self.btn_copy, copy_x, b_y, copy_w, b_h, true);

            let log_inset = s(1);
            let log_x = log_card.left + log_inset;
            let log_y = log_card.top + log_hdr_h;
            let log_w = (right_w - log_inset * 2).max(s(100));
            let log_h = (log_card.bottom - s(6) - log_y).max(s(80));
            let _ = MoveWindow(self.log, log_x, log_y, log_w, log_h, true);

            // Inner console padding so text never hugs the edges
            let inner_rc = RECT {
                left: s(10),
                top: s(8),
                right: (log_w - s(10)).max(s(40)),
                bottom: (log_h - s(8)).max(s(30)),
            };
            SendMessageW(self.log, EM_SETRECT, WPARAM(0), LPARAM(&inner_rc as *const _ as isize));
        }

        self.layout = Layout {
            client_w,
            client_h,
            header_h,
            left_x,
            left_w,
            toolbar_y: top_y,
            toolbar_h,
            cards,
            card_hdr_h,
            row_rects,
            sub_row_rect,
            action_card,
            progress_rect,
            log_card,
            log_hdr_h,
        };
    }

    // ------------------------------------------------------------ custom painting

    unsafe fn paint(&self, hdc_screen: HDC) {
        let w = self.layout.client_w.max(1);
        let h = self.layout.client_h.max(1);
        let d = self.dpi;

        // Double-buffer into offscreen bitmap for flicker-free rendering
        let mem_dc = CreateCompatibleDC(hdc_screen);
        let bmp = CreateCompatibleBitmap(hdc_screen, w, h);
        let old_bmp = SelectObject(mem_dc, bmp);

        let full = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        FillRect(mem_dc, &full, self.brushes.bg);

        self.paint_header(mem_dc, w, d);
        self.paint_toolbar_counter(mem_dc, d);
        self.paint_cards(mem_dc, d);
        self.paint_action_card(mem_dc, d);
        self.paint_log_card(mem_dc, d);

        let _ = BitBlt(hdc_screen, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem_dc);
    }

    unsafe fn paint_header(&self, hdc: HDC, w: i32, d: u32) {
        let s = |v: i32| sc(v, d);
        let hdr = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: self.layout.header_h,
        };
        FillRect(hdc, &hdr, self.brushes.surface);

        // Bottom hairline divider
        let div = RECT {
            left: 0,
            top: self.layout.header_h - 1,
            right: w,
            bottom: self.layout.header_h,
        };
        let div_br = CreateSolidBrush(COL_BORDER);
        FillRect(hdc, &div, div_br);
        let _ = DeleteObject(div_br);

        // Vector app icon badge (blue rounded square + crisp shield/bolt)
        let badge = RECT {
            left: s(16),
            top: s(13),
            right: s(52),
            bottom: s(49),
        };
        fill_round_rect(hdc, badge, s(10), COL_ACCENT, None);

        // White lightning/optimization glyph inside badge
        let bx = badge.left;
        let by = badge.top;
        let pts = [
            POINT { x: bx + s(21), y: by + s(7) },
            POINT { x: bx + s(11), y: by + s(20) },
            POINT { x: bx + s(18), y: by + s(20) },
            POINT { x: bx + s(15), y: by + s(29) },
            POINT { x: bx + s(25), y: by + s(16) },
            POINT { x: bx + s(18), y: by + s(16) },
        ];
        let white_br = CreateSolidBrush(COL_SURFACE);
        let white_pen = CreatePen(PS_SOLID, 1, COL_SURFACE);
        let ob = SelectObject(hdc, white_br);
        let op = SelectObject(hdc, white_pen);
        let _ = Polygon(hdc, &pts);
        SelectObject(hdc, op);
        SelectObject(hdc, ob);
        let _ = DeleteObject(white_pen);
        let _ = DeleteObject(white_br);

        // App title + version pill
        let title_str = "Windows 一键优化";
        let title_x = s(64);
        let title_w = measure_text_w(hdc, title_str, self.fonts.title);
        draw_rect_text(
            hdc,
            title_str,
            RECT {
                left: title_x,
                top: s(11),
                right: title_x + title_w + s(4),
                bottom: s(34),
            },
            self.fonts.title,
            COL_TEXT,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );

        let ver_text = format!("v{APP_VERSION}");
        let ver_w = measure_text_w(hdc, &ver_text, self.fonts.small_bold) + s(12);
        let ver_rc = RECT {
            left: title_x + title_w + s(10),
            top: s(14),
            right: title_x + title_w + s(10) + ver_w,
            bottom: s(32),
        };
        fill_round_rect(hdc, ver_rc, s(8), COL_ACCENT_SOFT, None);
        draw_rect_text(
            hdc,
            &ver_text,
            ver_rc,
            self.fonts.small_bold,
            COL_ACCENT,
            (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
        );

        // Subtitle
        draw_rect_text(
            hdc,
            "13 项系统优化 · 内置离线运行库 · 官方驱动自动检测",
            RECT {
                left: title_x,
                top: s(35),
                right: w - s(240),
                bottom: s(53),
            },
            self.fonts.small,
            COL_TEXT_SUB,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );

        // Right status pills
        let mut rx = w - s(16);
        let pills = [
            ("管理员权限", COL_OK_BG, COL_OK_FG, COL_OK_BORDER),
            ("未真机测试 · 建议先备份", COL_WARN_BG, COL_WARN_FG, COL_WARN_BORDER),
        ];
        for (text, bg, fg, border) in pills {
            let pw = measure_text_w(hdc, text, self.fonts.small_bold) + s(18);
            let prc = RECT {
                left: rx - pw,
                top: s(19),
                right: rx,
                bottom: s(43),
            };
            fill_round_rect(hdc, prc, s(12), bg, Some(border));
            draw_rect_text(
                hdc,
                text,
                prc,
                self.fonts.small_bold,
                fg,
                (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
            );
            rx -= pw + s(8);
        }
    }

    unsafe fn paint_toolbar_counter(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let sel = self.selected_count();
        let text = format!("已选 {sel} / 13 项");
        let rc = RECT {
            left: self.layout.left_x + s(240),
            top: self.layout.toolbar_y,
            right: self.layout.left_x + self.layout.left_w - s(4),
            bottom: self.layout.toolbar_y + self.layout.toolbar_h,
        };
        draw_rect_text(
            hdc,
            &text,
            rc,
            self.fonts.small_bold,
            if sel > 0 { COL_TEXT_SUB } else { COL_FAIL_FG },
            (DT_RIGHT | DT_VCENTER | DT_SINGLELINE).0,
        );
    }

    unsafe fn paint_cards(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let counts: [usize; 4] = std::array::from_fn(|cat| {
            STEP_META.iter().filter(|m| m.category == cat).count()
        });
        let mut cursor = 0usize;
        let btn_w = s(52);
        let pill_w = s(54);
        let pill_h = s(18);
        let hint_w = s(106);
        let inner_x = s(12);

        for (cat, &cnt) in counts.iter().enumerate() {
            let rc = self.layout.cards[cat];
            fill_round_rect(hdc, rc, s(10), COL_SURFACE, Some(COL_BORDER));

            // Clip header strip to the card's rounded bounds so corners stay crisp
            let clip = CreateRoundRectRgn(rc.left, rc.top, rc.right + 1, rc.bottom + 1, s(10), s(10));
            SelectClipRgn(hdc, clip);

            let hdr_br = CreateSolidBrush(COL_SURFACE_HDR);
            let hdr_rc = RECT {
                left: rc.left + 1,
                top: rc.top + 1,
                right: rc.right - 1,
                bottom: rc.top + self.layout.card_hdr_h,
            };
            FillRect(hdc, &hdr_rc, hdr_br);
            let _ = DeleteObject(hdr_br);

            let div_br = CreateSolidBrush(COL_DIVIDER);
            FillRect(
                hdc,
                &RECT {
                    left: rc.left + 1,
                    top: rc.top + self.layout.card_hdr_h - 1,
                    right: rc.right - 1,
                    bottom: rc.top + self.layout.card_hdr_h,
                },
                div_br,
            );
            let _ = DeleteObject(div_br);

            SelectClipRgn(hdc, None);
            let _ = DeleteObject(clip);

            // Re-stroke rounded border cleanly over header edges
            let border_pen = CreatePen(PS_SOLID, 1, COL_BORDER);
            let op = SelectObject(hdc, border_pen);
            let nb = SelectObject(hdc, windows::Win32::Graphics::Gdi::GetStockObject(NULL_BRUSH));
            let _ = RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, s(10), s(10));
            SelectObject(hdc, nb);
            SelectObject(hdc, op);
            let _ = DeleteObject(border_pen);

            // Accent indicator bar + category title
            let bar_rc = RECT {
                left: rc.left + s(12),
                top: rc.top + s(7),
                right: rc.left + s(15),
                bottom: rc.top + self.layout.card_hdr_h - s(7),
            };
            fill_round_rect(hdc, bar_rc, s(2), COL_ACCENT, None);

            draw_rect_text(
                hdc,
                CATEGORY_TITLES[cat],
                RECT {
                    left: rc.left + s(21),
                    top: rc.top,
                    right: rc.right - s(60),
                    bottom: rc.top + self.layout.card_hdr_h,
                },
                self.fonts.small_bold,
                COL_TEXT_SUB,
                (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
            );

            let cat_sel = (cursor..cursor + cnt)
                .filter(|&i| is_checked(self.checks[i]))
                .count();
            draw_rect_text(
                hdc,
                &format!("{cat_sel}/{cnt}"),
                RECT {
                    left: rc.right - s(56),
                    top: rc.top,
                    right: rc.right - s(12),
                    bottom: rc.top + self.layout.card_hdr_h,
                },
                self.fonts.small,
                COL_TEXT_MUTED,
                (DT_RIGHT | DT_VCENTER | DT_SINGLELINE).0,
            );

            // Rows: hint text + status pill + active highlight
            for _ in 0..cnt {
                let i = cursor;
                cursor += 1;
                let row = self.layout.row_rects[i];

                if self.states[i] == StepState::Running {
                    fill_round_rect(hdc, row, s(5), COL_ACCENT_SOFT, None);
                }

                let btn_x = rc.right - inner_x - btn_w;
                let pill_left = btn_x - s(8) - pill_w;
                let hint_right = pill_left - s(8);
                let hint_left = hint_right - hint_w;

                draw_rect_text(
                    hdc,
                    STEP_META[i].hint,
                    RECT {
                        left: hint_left,
                        top: row.top,
                        right: hint_right,
                        bottom: row.bottom,
                    },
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
                let pill_rc = RECT {
                    left: pill_left,
                    top: pill_y,
                    right: pill_left + pill_w,
                    bottom: pill_y + pill_h,
                };
                fill_round_rect(hdc, pill_rc, s(9), bg, None);
                draw_rect_text(
                    hdc,
                    label,
                    pill_rc,
                    self.fonts.small_bold,
                    fg,
                    (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
                );

                if i == 11 {
                    // Draw tree connector └ for NVIDIA App sub-option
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
        }
    }

    unsafe fn paint_action_card(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let rc = self.layout.action_card;
        fill_round_rect(hdc, rc, s(10), COL_SURFACE, Some(COL_BORDER));

        let (ok, skip, issue) = self.summary_counts();
        let sel = self.selected_count();
        let pad = s(16);

        let (headline, headline_color, pct) = if self.running {
            let p = if self.job_total > 0 {
                (self.job_done * 100 / self.job_total).min(99)
            } else {
                0
            };
            let title = if let Some(idx) = self.current_step {
                format!("正在执行 · 第 {} 项", idx + 1)
            } else {
                "正在执行...".to_string()
            };
            (title, COL_ACCENT, p)
        } else if self.job_total > 0 && self.job_done == self.job_total {
            if issue > 0 {
                (format!("执行结束（{issue} 项需注意）"), COL_WARN_FG, 100)
            } else {
                ("全部执行完成".to_string(), COL_OK_FG, 100)
            }
        } else {
            ("准备就绪".to_string(), COL_TEXT, 0)
        };

        draw_rect_text(
            hdc,
            &headline,
            RECT {
                left: rc.left + pad,
                top: rc.top + s(14),
                right: rc.right - s(70),
                bottom: rc.top + s(36),
            },
            self.fonts.section,
            headline_color,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS).0,
        );

        draw_rect_text(
            hdc,
            &format!("{pct}%"),
            RECT {
                left: rc.right - s(70),
                top: rc.top + s(14),
                right: rc.right - pad,
                bottom: rc.top + s(36),
            },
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

        let stats = format!(
            "已选 {sel} 项  ·  完成 {ok}  ·  跳过 {skip}  ·  异常/提示 {issue}"
        );
        draw_rect_text(
            hdc,
            &stats,
            RECT {
                left: rc.left + pad,
                top: rc.top + s(36),
                right: rc.right - pad,
                bottom: rc.top + s(54),
            },
            self.fonts.small,
            COL_TEXT_SUB,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
        );

        // Progress bar track + fill + animated shimmer while running
        let tr = self.layout.progress_rect;
        fill_round_rect(hdc, tr, s(4), COL_TRACK, None);

        let bar_color = if issue > 0 && !self.running && self.job_done == self.job_total {
            COL_WARN_FG
        } else if !self.running && self.job_total > 0 && self.job_done == self.job_total {
            COL_OK_FG
        } else {
            COL_ACCENT
        };

        let tw = tr.right - tr.left;
        if self.running {
            let base_frac = if self.job_total > 0 {
                self.job_done as f32 / self.job_total as f32
            } else {
                0.0
            };
            let min_fill = (tw as f32 * (base_frac + 0.08 / self.job_total.max(1) as f32))
                .round() as i32;
            let fw = min_fill.clamp(s(14), tw);
            let fill_rc = RECT {
                left: tr.left,
                top: tr.top,
                right: tr.left + fw,
                bottom: tr.bottom,
            };
            fill_round_rect(hdc, fill_rc, s(4), bar_color, None);

            // Moving highlight band inside active track
            let band_w = s(56).min(tw / 3);
            let span = tw + band_w;
            let off = (self.anim_tick * s(6)) % span.max(1);
            let sl = (tr.left + off - band_w).max(tr.left);
            let sr = (tr.left + off).min(tr.right);
            if sr > sl + s(4) {
                fill_round_rect(
                    hdc,
                    RECT {
                        left: sl,
                        top: tr.top,
                        right: sr,
                        bottom: tr.bottom,
                    },
                    s(4),
                    COL_ACCENT_SHIMMER,
                    None,
                );
            }
        } else if self.job_total > 0 && self.job_done > 0 {
            let fw = ((tw * self.job_done as i32) / self.job_total as i32).clamp(s(8), tw);
            fill_round_rect(
                hdc,
                RECT {
                    left: tr.left,
                    top: tr.top,
                    right: tr.left + fw,
                    bottom: tr.bottom,
                },
                s(4),
                bar_color,
                None,
            );
        }
    }

    unsafe fn paint_log_card(&self, hdc: HDC, d: u32) {
        let s = |v: i32| sc(v, d);
        let rc = self.layout.log_card;
        fill_round_rect(hdc, rc, s(10), COL_LOG_BG, Some(COL_BORDER));

        // Clip white header strip to the card's rounded bounds
        let clip = CreateRoundRectRgn(rc.left, rc.top, rc.right + 1, rc.bottom + 1, s(10), s(10));
        SelectClipRgn(hdc, clip);

        let hdr_br = CreateSolidBrush(COL_SURFACE);
        FillRect(
            hdc,
            &RECT {
                left: rc.left + 1,
                top: rc.top + 1,
                right: rc.right - 1,
                bottom: rc.top + self.layout.log_hdr_h,
            },
            hdr_br,
        );
        let _ = DeleteObject(hdr_br);

        let div_br = CreateSolidBrush(COL_BORDER);
        FillRect(
            hdc,
            &RECT {
                left: rc.left + 1,
                top: rc.top + self.layout.log_hdr_h - 1,
                right: rc.right - 1,
                bottom: rc.top + self.layout.log_hdr_h,
            },
            div_br,
        );
        let _ = DeleteObject(div_br);

        SelectClipRgn(hdc, None);
        let _ = DeleteObject(clip);

        // Re-stroke outer rounded border cleanly
        let border_pen = CreatePen(PS_SOLID, 1, COL_BORDER);
        let op = SelectObject(hdc, border_pen);
        let nb = SelectObject(hdc, windows::Win32::Graphics::Gdi::GetStockObject(NULL_BRUSH));
        let _ = RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, s(10), s(10));
        SelectObject(hdc, nb);
        SelectObject(hdc, op);
        let _ = DeleteObject(border_pen);

        // Live status dot + title
        let dot_col = if self.running {
            COL_ACCENT
        } else {
            COL_LOG_GREEN
        };
        fill_round_rect(
            hdc,
            RECT {
                left: rc.left + s(12),
                top: rc.top + (self.layout.log_hdr_h - s(8)) / 2,
                right: rc.left + s(20),
                bottom: rc.top + (self.layout.log_hdr_h + s(8)) / 2,
            },
            s(8),
            dot_col,
            None,
        );

        draw_rect_text(
            hdc,
            "执行日志",
            RECT {
                left: rc.left + s(27),
                top: rc.top,
                right: rc.right - s(130),
                bottom: rc.top + self.layout.log_hdr_h,
            },
            self.fonts.body_bold,
            COL_TEXT,
            (DT_LEFT | DT_VCENTER | DT_SINGLELINE).0,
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

        let is_cta = id == ID_ONE_CLICK;

        // Fill parent background behind button corners so rounded edges blend cleanly
        let parent_bg = if is_cta || (ID_EXEC_BASE..ID_EXEC_BASE + 13).contains(&id) || id == ID_LOG_COPY || id == ID_LOG_CLEAR {
            self.brushes.surface
        } else {
            self.brushes.bg
        };
        FillRect(dis.hDC, &rc, parent_bg);

        let (bg, border, fg, font, radius) = if is_cta {
            if disabled {
                (COL_ACCENT_DISABLED, None, COL_SURFACE, self.fonts.cta, s(7))
            } else if pressed {
                (COL_ACCENT_PRESS, None, COL_SURFACE, self.fonts.cta, s(7))
            } else if hovered {
                (COL_ACCENT_HOVER, None, COL_SURFACE, self.fonts.cta, s(7))
            } else {
                (COL_ACCENT, None, COL_SURFACE, self.fonts.cta, s(7))
            }
        } else if disabled {
            (COL_BTN_BG, Some(COL_DIVIDER), COL_BTN_DISABLED_TEXT, self.fonts.small_bold, s(5))
        } else if pressed {
            (COL_BTN_PRESS, Some(COL_BTN_BORDER_HOVER), COL_ACCENT, self.fonts.small_bold, s(5))
        } else if hovered {
            (COL_BTN_HOVER, Some(COL_BTN_BORDER_HOVER), COL_ACCENT, self.fonts.small_bold, s(5))
        } else {
            (COL_BTN_BG, Some(COL_BTN_BORDER), COL_TEXT, self.fonts.small_bold, s(5))
        };

        fill_round_rect(dis.hDC, rc, radius, bg, border);

        let len = GetWindowTextLengthW(dis.hwndItem);
        let mut buf = vec![0u16; (len + 1) as usize];
        let got = GetWindowTextW(dis.hwndItem, &mut buf);
        let label = String::from_utf16_lossy(&buf[..got as usize]);
        draw_rect_text(
            dis.hDC,
            &label,
            rc,
            font,
            fg,
            (DT_CENTER | DT_VCENTER | DT_SINGLELINE).0,
        );
    }
}

// ---------------------------------------------------------------- worker thread

fn post_event(hwnd: HWND, ev: UiEvent) {
    if let Some(tx) = EVENT_TX.get() {
        let _ = tx.send(ev);
    }
    unsafe {
        let _ = PostMessageW(hwnd, WM_APP_UPDATE, WPARAM(0), LPARAM(0));
    }
}

fn start_job(steps: Vec<usize>, nvidia_app: bool) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        APP.with(|cell| {
            if let Some(app) = cell.borrow_mut().as_mut() {
                app.append_log("已有任务正在运行，请等待完成后再点击。");
            }
        });
        return;
    }

    let hwnd_val = APP.with(|cell| {
        if let Some(app) = cell.borrow_mut().as_mut() {
            app.running = true;
            app.job_total = steps.len();
            app.job_done = 0;
            app.current_step = steps.first().copied();
            app.anim_tick = 0;
            for &idx in &steps {
                app.states[idx] = StepState::Queued;
            }
            app.refresh_controls();
            unsafe {
                SetTimer(app.hwnd, TIMER_ANIM_ID, 40, None);
            }
            app.hwnd.0 as usize
        } else {
            0
        }
    });

    if hwnd_val == 0 {
        RUNNING.store(false, Ordering::SeqCst);
        return;
    }

    std::thread::spawn(move || {
        let hwnd = HWND(hwnd_val as *mut _);
        for idx in steps {
            post_event(hwnd, UiEvent::StepStart(idx));
            let outcome = tasks::run_step(idx, nvidia_app, &|msg| {
                post_event(hwnd, UiEvent::Log(msg));
            });
            post_event(
                hwnd,
                UiEvent::StepDone {
                    step_idx: idx,
                    outcome,
                },
            );
        }
        post_event(hwnd, UiEvent::JobDone);
        RUNNING.store(false, Ordering::SeqCst);
    });
}

// ---------------------------------------------------------------- window procedure

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                // Enable Windows 11 rounded corners when supported (ignored on Win10)
                let pref = DWMWCP_ROUND;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &pref as *const _ as *const _,
                    std::mem::size_of_val(&pref) as u32,
                );

                let dpi = {
                    let d = GetDpiForWindow(hwnd);
                    if d == 0 { 96 } else { d }
                };
                let fonts = Fonts::create(dpi);
                let brushes = Brushes::create();
                let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();

                let rich_ok = LoadLibraryW(w!("Msftedit.dll")).is_ok();

                let btn_all = create_control(
                    w!("BUTTON"),
                    "全选",
                    WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
                    hwnd,
                    ID_SELECT_ALL,
                    instance,
                    fonts.small_bold,
                    true,
                );
                let btn_none = create_control(
                    w!("BUTTON"),
                    "全不选",
                    WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
                    hwnd,
                    ID_SELECT_NONE,
                    instance,
                    fonts.small_bold,
                    true,
                );
                let btn_sys = create_control(
                    w!("BUTTON"),
                    "仅系统项",
                    WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
                    hwnd,
                    ID_SELECT_SYSTEM,
                    instance,
                    fonts.small_bold,
                    true,
                );

                let mut checks = [HWND::default(); 13];
                let mut exec_btns = [HWND::default(); 13];
                for i in 0..13 {
                    checks[i] = create_control(
                        w!("BUTTON"),
                        STEP_META[i].label,
                        WINDOW_STYLE(BS_AUTOCHECKBOX as u32) | WS_TABSTOP,
                        hwnd,
                        ID_CHECK_BASE + i as i32,
                        instance,
                        fonts.body,
                        false,
                    );
                    set_checked(checks[i], true);

                    exec_btns[i] = create_control(
                        w!("BUTTON"),
                        "执行",
                        WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
                        hwnd,
                        ID_EXEC_BASE + i as i32,
                        instance,
                        fonts.small_bold,
                        true,
                    );
                }

                let nvidia_app = create_control(
                    w!("BUTTON"),
                    "包含 NVIDIA App（取消勾选则尝试卸载驱动包带入版本）",
                    WINDOW_STYLE(BS_AUTOCHECKBOX as u32) | WS_TABSTOP,
                    hwnd,
                    ID_NVIDIA_APP,
                    instance,
                    fonts.small,
                    false,
                );
                set_checked(nvidia_app, true);

                let btn_cta = create_control(
                    w!("BUTTON"),
                    "一键优化（执行 13 项）",
                    WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
                    hwnd,
                    ID_ONE_CLICK,
                    instance,
                    fonts.cta,
                    true,
                );

                let btn_copy = create_control(
                    w!("BUTTON"),
                    "复制",
                    WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
                    hwnd,
                    ID_LOG_COPY,
                    instance,
                    fonts.small_bold,
                    true,
                );
                let btn_clear = create_control(
                    w!("BUTTON"),
                    "清空",
                    WINDOW_STYLE(BS_OWNERDRAW as u32) | WS_TABSTOP,
                    hwnd,
                    ID_LOG_CLEAR,
                    instance,
                    fonts.small_bold,
                    true,
                );

                let log_class = if rich_ok {
                    w!("RICHEDIT50W")
                } else {
                    w!("EDIT")
                };
                let log = create_control(
                    log_class,
                    "",
                    WINDOW_STYLE(
                        ES_MULTILINE as u32 | ES_READONLY as u32 | ES_AUTOVSCROLL as u32,
                    ) | WS_VSCROLL,
                    hwnd,
                    ID_LOG,
                    instance,
                    fonts.log,
                    false,
                );

                if rich_ok {
                    SendMessageW(
                        log,
                        EM_SETBKGNDCOLOR,
                        WPARAM(0),
                        LPARAM(COL_LOG_BG.0 as isize),
                    );
                    SendMessageW(log, EM_EXLIMITTEXT, WPARAM(0), LPARAM(0));
                } else {
                    // Raise default 30KB limit on plain EDIT fallback
                    SendMessageW(log, EM_SETLIMITTEXT, WPARAM(0), LPARAM(0));
                }

                let mut state = AppState {
                    hwnd,
                    dpi,
                    rich_edit: rich_ok,
                    fonts,
                    brushes,
                    layout: Layout::default(),
                    checks,
                    exec_btns,
                    nvidia_app,
                    btn_all,
                    btn_none,
                    btn_sys,
                    btn_cta,
                    btn_copy,
                    btn_clear,
                    log,
                    states: [StepState::Idle; 13],
                    running: false,
                    job_total: 0,
                    job_done: 0,
                    current_step: None,
                    anim_tick: 0,
                    raw_log: String::new(),
                };

                let mut cr = RECT::default();
                let _ = GetClientRect(hwnd, &mut cr);
                state.compute_and_apply_layout(cr.right - cr.left, cr.bottom - cr.top);
                state.append_log("就绪。勾选要执行的优化项，点击「一键优化」按 1→13 顺序执行，或点击右侧「执行」单独运行。");
                state.append_log("提示：本工具以管理员权限运行；目前未真机测试，重要数据请先备份。");
                state.refresh_controls();

                APP.with(|cell| *cell.borrow_mut() = Some(state));
                LRESULT(0)
            }
            WM_SIZE => {
                let cw = (lparam.0 & 0xffff) as i16 as i32;
                let ch = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                if cw > 0 && ch > 0 {
                    APP.with(|cell| {
                        if let Some(app) = cell.borrow_mut().as_mut() {
                            app.compute_and_apply_layout(cw, ch);
                            let _ = InvalidateRect(hwnd, None, false);
                        }
                    });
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
                    let mut rc = RECT {
                        left: 0,
                        top: 0,
                        right: sc(MIN_CLIENT_W, dpi),
                        bottom: sc(MIN_CLIENT_H, dpi),
                    };
                    let _ = AdjustWindowRectExForDpi(
                        &mut rc,
                        WS_OVERLAPPEDWINDOW,
                        false,
                        WINDOW_EX_STYLE(0),
                        dpi,
                    );
                    (*mmi).ptMinTrackSize = POINT {
                        x: rc.right - rc.left,
                        y: rc.bottom - rc.top,
                    };
                }
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let new_dpi = (wparam.0 & 0xffff) as u32;
                let suggested = lparam.0 as *const RECT;
                APP.with(|cell| {
                    if let Some(app) = cell.borrow_mut().as_mut() {
                        app.dpi = new_dpi;
                        app.fonts.destroy();
                        app.fonts = Fonts::create(new_dpi);
                        app.apply_fonts();
                        if !suggested.is_null() {
                            let r = *suggested;
                            let _ = SetWindowPos(
                                hwnd,
                                None,
                                r.left,
                                r.top,
                                r.right - r.left,
                                r.bottom - r.top,
                                SWP_NOZORDER | SWP_NOACTIVATE,
                            );
                        }
                        let mut cr = RECT::default();
                        let _ = GetClientRect(hwnd, &mut cr);
                        app.compute_and_apply_layout(cr.right - cr.left, cr.bottom - cr.top);
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                });
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                APP.with(|cell| {
                    if let Some(app) = cell.borrow().as_ref() {
                        app.paint(hdc);
                    }
                });
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_CTLCOLORSTATIC => {
                let hdc = HDC(wparam.0 as *mut _);
                let ctrl = HWND(lparam.0 as *mut _);
                let ret = APP.with(|cell| {
                    if let Some(app) = cell.borrow().as_ref() {
                        if ctrl == app.log && !app.rich_edit {
                            SetTextColor(hdc, COL_LOG_TEXT);
                            SetBkColor(hdc, COL_LOG_BG);
                            return Some(LRESULT(app.brushes.log_bg.0 as isize));
                        }
                        if let Some(idx) = (0..13).find(|&i| app.checks[i] == ctrl) {
                            if app.states[idx] == StepState::Running {
                                SetTextColor(hdc, COL_RUN_FG);
                                SetBkColor(hdc, COL_ACCENT_SOFT);
                                SetBkMode(hdc, OPAQUE);
                                return Some(LRESULT(app.brushes.accent_soft.0 as isize));
                            }
                        }
                        SetTextColor(hdc, if ctrl == app.nvidia_app { COL_TEXT_SUB } else { COL_TEXT });
                        SetBkColor(hdc, COL_SURFACE);
                        SetBkMode(hdc, OPAQUE);
                        return Some(LRESULT(app.brushes.surface.0 as isize));
                    }
                    None
                });
                ret.unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
            }
            WM_CTLCOLORBTN => {
                let ret = APP.with(|cell| {
                    cell.borrow()
                        .as_ref()
                        .map(|app| LRESULT(app.brushes.surface.0 as isize))
                });
                ret.unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
            }
            WM_DRAWITEM => {
                let dis = lparam.0 as *const DRAWITEMSTRUCT;
                if !dis.is_null() {
                    APP.with(|cell| {
                        if let Some(app) = cell.borrow().as_ref() {
                            app.draw_owner_button(&*dis);
                        }
                    });
                    return LRESULT(1);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_TIMER => {
                if wparam.0 == TIMER_ANIM_ID {
                    APP.with(|cell| {
                        if let Some(app) = cell.borrow_mut().as_mut() {
                            if app.running {
                                app.anim_tick = app.anim_tick.wrapping_add(1);
                                let _ = InvalidateRect(
                                    hwnd,
                                    Some(&app.layout.progress_rect),
                                    false,
                                );
                            }
                        }
                    });
                }
                LRESULT(0)
            }
            WM_APP_UPDATE => {
                APP.with(|cell| {
                    if let Some(app) = cell.borrow_mut().as_mut() {
                        let mut changed_ui = false;
                        if let Some(rx) = EVENT_RX.get() {
                            if let Ok(rx) = rx.try_lock() {
                                while let Ok(ev) = rx.try_recv() {
                                    match ev {
                                        UiEvent::Log(line) => app.append_log(&line),
                                        UiEvent::StepStart(step_idx) => {
                                            app.current_step = Some(step_idx);
                                            app.states[step_idx] = StepState::Running;
                                            changed_ui = true;
                                        }
                                        UiEvent::StepDone { step_idx, outcome } => {
                                            app.states[step_idx] = StepState::Done(outcome);
                                            app.job_done += 1;
                                            changed_ui = true;
                                        }
                                        UiEvent::JobDone => {
                                            app.running = false;
                                            app.current_step = None;
                                            let _ = KillTimer(hwnd, TIMER_ANIM_ID);
                                            let (ok, skip, issue) = app.summary_counts();
                                            app.append_log(&format!(
                                                "全部完成：成功 {ok}，跳过 {skip}，异常/提示 {issue}。"
                                            ));
                                            changed_ui = true;
                                        }
                                    }
                                }
                            }
                        }
                        if changed_ui {
                            app.refresh_controls();
                        }
                    }
                });
                LRESULT(0)
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xffff) as i32;
                let code = ((wparam.0 >> 16) & 0xffff) as u32;
                if code == BN_CLICKED {
                    let mut job: Option<(Vec<usize>, bool)> = None;
                    APP.with(|cell| {
                        if let Some(app) = cell.borrow_mut().as_mut() {
                            match id {
                                ID_ONE_CLICK => {
                                    let steps: Vec<usize> = (0..13)
                                        .filter(|&i| is_checked(app.checks[i]))
                                        .collect();
                                    if steps.is_empty() {
                                        app.append_log("请至少勾选一项后再点击「一键优化」。");
                                    } else {
                                        job = Some((steps, is_checked(app.nvidia_app)));
                                    }
                                }
                                ID_SELECT_ALL => {
                                    for i in 0..13 {
                                        set_checked(app.checks[i], true);
                                    }
                                    app.refresh_controls();
                                }
                                ID_SELECT_NONE => {
                                    for i in 0..13 {
                                        set_checked(app.checks[i], false);
                                    }
                                    app.refresh_controls();
                                }
                                ID_SELECT_SYSTEM => {
                                    for i in 0..13 {
                                        set_checked(app.checks[i], i < 8);
                                    }
                                    app.refresh_controls();
                                }
                                ID_LOG_COPY => {
                                    let text = app.raw_log.clone();
                                    if copy_to_clipboard(hwnd, &text) {
                                        app.append_log("已复制全部日志到剪贴板。");
                                    } else {
                                        app.append_log("复制日志失败：无法打开剪贴板。");
                                    }
                                }
                                ID_LOG_CLEAR => app.clear_log(),
                                x if (ID_CHECK_BASE..ID_CHECK_BASE + 13).contains(&x) => {
                                    app.refresh_controls();
                                }
                                x if (ID_EXEC_BASE..ID_EXEC_BASE + 13).contains(&x) => {
                                    job = Some((
                                        vec![(x - ID_EXEC_BASE) as usize],
                                        is_checked(app.nvidia_app),
                                    ));
                                }
                                _ => {}
                            }
                        }
                    });
                    if let Some((steps, nv)) = job {
                        start_job(steps, nv);
                    }
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = KillTimer(hwnd, TIMER_ANIM_ID);
                APP.with(|cell| {
                    if let Some(mut app) = cell.borrow_mut().take() {
                        app.fonts.destroy();
                        app.brushes.destroy();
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
        let mut wr = RECT {
            left: 0,
            top: 0,
            right: sc(BASE_CLIENT_W, sys_dpi),
            bottom: sc(BASE_CLIENT_H, sys_dpi),
        };
        let _ = AdjustWindowRectExForDpi(&mut wr, style, false, WINDOW_EX_STYLE(0), sys_dpi);
        let win_w = wr.right - wr.left;
        let win_h = wr.bottom - wr.top;

        // Center within primary monitor work area and clamp so it never overflows 1366x768
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let (x, y, final_w, final_h) = if GetMonitorInfoW(mon, &mut mi).as_bool() {
            let wa = mi.rcWork;
            let fw = win_w.min(wa.right - wa.left);
            let fh = win_h.min(wa.bottom - wa.top);
            let fx = wa.left + ((wa.right - wa.left) - fw) / 2;
            let fy = wa.top + ((wa.bottom - wa.top) - fh) / 2;
            (fx, fy, fw, fh)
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
            final_w,
            final_h,
            HWND::default(),
            HMENU::default(),
            instance,
            None,
        )
        .unwrap_or_default();

        let _ = ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
