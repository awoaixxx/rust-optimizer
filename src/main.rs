#![windows_subsystem = "windows"]

mod tasks;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, DEFAULT_GUI_FONT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{EM_REPLACESEL, EM_SETSEL};
use windows::Win32::UI::WindowsAndMessaging::*;

const ID_CHECK_BASE: i32 = 100;
const ID_EXEC_BASE: i32 = 200;
const ID_NVIDIA_APP: i32 = 300;
const ID_ONE_CLICK: i32 = 301;
const ID_LOG: i32 = 302;
const TIMER_ID: usize = 1;

static LOG_TX: OnceLock<Sender<String>> = OnceLock::new();
static LOG_RX: OnceLock<Mutex<Receiver<String>>> = OnceLock::new();
static RUNNING: AtomicBool = AtomicBool::new(false);

struct Ui {
    checks: [HWND; 13],
    nvidia_app: HWND,
    log: HWND,
}

// SAFETY: only touched on the UI thread.
static mut UI: Option<Ui> = None;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn create_control(
    class: PCWSTR,
    text: &str,
    style: WINDOW_STYLE,
    x: i32,
    y: i32,
    w_: i32,
    h: i32,
    parent: HWND,
    id: i32,
    instance: HINSTANCE,
) -> HWND {
    let text_w = wide(text);
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        class,
        PCWSTR(text_w.as_ptr()),
        style | WS_CHILD | WS_VISIBLE,
        x,
        y,
        w_,
        h,
        Some(parent),
        Some(windows::Win32::UI::WindowsAndMessaging::HMENU(id as isize as *mut _)),
        Some(instance),
        None,
    )
    .unwrap_or_default();
    let font = GetStockObject(DEFAULT_GUI_FONT);
    SendMessageW(hwnd, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
    hwnd
}

fn append_log(text: &str) {
    unsafe {
        if let Some(ui) = &*(&raw const UI) {
            let len = GetWindowTextLengthW(ui.log);
            SendMessageW(ui.log, EM_SETSEL, Some(WPARAM(len as usize)), Some(LPARAM(len as isize)));
            let line = wide(&format!("{text}\r\n"));
            SendMessageW(
                ui.log,
                EM_REPLACESEL,
                Some(WPARAM(0)),
                Some(LPARAM(line.as_ptr() as isize)),
            );
            SendMessageW(ui.log, WM_VSCROLL, Some(WPARAM(SB_BOTTOM.0 as usize)), None);
        }
    }
}

fn start_job(steps: Vec<usize>, nvidia_app: bool) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        append_log("已有任务在运行，等它跑完再点。");
        return;
    }
    let tx = LOG_TX.get().unwrap().clone();
    std::thread::spawn(move || {
        let log = |s: String| {
            let _ = tx.send(s);
        };
        for i in steps {
            tasks::run_step(i, nvidia_app, &log);
        }
        let _ = tx.send("全部完成。".to_string());
        RUNNING.store(false, Ordering::SeqCst);
    });
}

unsafe fn is_checked(hwnd: HWND) -> bool {
    SendMessageW(hwnd, BM_GETCHECK, None, None).0 == BST_CHECKED.0 as isize
}

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
                let mut checks = [HWND::default(); 13];
                let mut y = 14;
                for (i, name) in tasks::STEP_NAMES.iter().enumerate() {
                    checks[i] = create_control(
                        w!("BUTTON"),
                        name,
                        WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
                        16,
                        y,
                        620,
                        24,
                        hwnd,
                        ID_CHECK_BASE + i as i32,
                        instance,
                    );
                    SendMessageW(checks[i], BM_SETCHECK, Some(WPARAM(BST_CHECKED.0 as usize)), None);
                    create_control(
                        w!("BUTTON"),
                        "单独执行",
                        WINDOW_STYLE(BS_PUSHBUTTON as u32),
                        648,
                        y,
                        84,
                        24,
                        hwnd,
                        ID_EXEC_BASE + i as i32,
                        instance,
                    );
                    y += 30;
                    if i == 11 {
                        // NVIDIA App sub-option under the GPU step
                        let nv = create_control(
                            w!("BUTTON"),
                            "    └ 带 NVIDIA App（取消勾选则不带）",
                            WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
                            36,
                            y,
                            400,
                            22,
                            hwnd,
                            ID_NVIDIA_APP,
                            instance,
                        );
                        SendMessageW(nv, BM_SETCHECK, Some(WPARAM(BST_CHECKED.0 as usize)), None);
                        UI = Some(Ui { checks, nvidia_app: nv, log: HWND::default() });
                        y += 26;
                    }
                }
                create_control(
                    w!("BUTTON"),
                    "一键优化（按 1→13 顺序跑勾选项）",
                    WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
                    16,
                    y + 6,
                    716,
                    40,
                    hwnd,
                    ID_ONE_CLICK,
                    instance,
                );
                let log = create_control(
                    w!("EDIT"),
                    "",
                    WINDOW_STYLE(
                        (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL | WS_VSCROLL) as u32,
                    ),
                    16,
                    y + 56,
                    716,
                    220,
                    hwnd,
                    ID_LOG,
                    instance,
                );
                if let Some(ui) = &mut *(&raw mut UI) {
                    ui.log = log;
                }
                SetTimer(Some(hwnd), TIMER_ID, 200, None);
                append_log("就绪。勾选要跑的项，点「一键优化」按顺序执行，或逐项单独执行。");
                append_log("本工具以管理员权限运行；未真机测试，重要数据先备份。");
                LRESULT(0)
            }
            WM_TIMER => {
                if let Some(rx) = LOG_RX.get() {
                    if let Ok(rx) = rx.try_lock() {
                        while let Ok(line) = rx.try_recv() {
                            append_log(&line);
                        }
                    }
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xffff) as i32;
                if let Some(ui) = &*(&raw const UI) {
                    let nvidia_app = is_checked(ui.nvidia_app);
                    if id == ID_ONE_CLICK {
                        let steps: Vec<usize> = (0..13)
                            .filter(|&i| is_checked(ui.checks[i]))
                            .collect();
                        if steps.is_empty() {
                            append_log("一项都没勾选。");
                        } else {
                            start_job(steps, nvidia_app);
                        }
                    } else if (ID_EXEC_BASE..ID_EXEC_BASE + 13).contains(&id) {
                        start_job(vec![(id - ID_EXEC_BASE) as usize], nvidia_app);
                    }
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

fn main() {
    let (tx, rx) = channel::<String>();
    let _ = LOG_TX.set(tx);
    let _ = LOG_RX.set(Mutex::new(rx));

    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class_name = w!("RustOptimizerWnd");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(
                (COLOR_BTNFACE.0 + 1) as *mut _,
            ),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let title = wide("一键优化 (Rust 版)");
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            764,
            800,
            None,
            None,
            Some(instance),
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
