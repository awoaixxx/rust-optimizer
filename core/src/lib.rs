//! C ABI bridge exposing the existing Rust optimizer backend (`tasks`, `apps`,
//! `tools`, `logger`) to the native C# / WinUI 3 shell via P/Invoke.

mod apps;
mod logger;
mod tasks;
mod tools;

use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::Serialize;

use crate::apps::{APPS, APP_COUNT};
use crate::logger::Level;
use crate::tasks::{StepOutcome, STEP_COUNT, STEP_META};
use crate::tools::OverlayMode;

pub type EventCallback = extern "C" fn(kind: *const c_char, json: *const c_char);

static CALLBACK: Mutex<Option<usize>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Serialize)]
struct StepInfo {
    index: usize,
    category: usize,
    label: &'static str,
    hint: &'static str,
}

#[derive(Serialize)]
struct AppInfo {
    index: usize,
    name: &'static str,
    tag: &'static str,
    installed: bool,
    icon: String,
}

#[derive(Serialize)]
struct NpiRuleInfo {
    exe: String,
    mode: &'static str,
}

#[derive(Serialize)]
struct InitState {
    version: &'static str,
    steps: Vec<StepInfo>,
    apps: Vec<AppInfo>,
    bsod_status: String,
    rec_current_path: String,
    has_embedded_npi: bool,
    npi_rules: Vec<NpiRuleInfo>,
    log_path: String,
}

#[derive(Serialize)]
struct LogPayload {
    ts: String,
    text: String,
    level: &'static str,
}

#[derive(Serialize)]
struct ProgressPayload {
    done: usize,
    total: usize,
    label: String,
}

#[derive(Serialize)]
struct OptDonePayload {
    ok: usize,
    skip: usize,
    issue: usize,
}

fn to_c_string(s: String) -> *mut c_char {
    CString::new(s.replace('\0', ""))
        .unwrap_or_else(|_| CString::new("").unwrap())
        .into_raw()
}

unsafe fn from_c_str(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    CStr::from_ptr(ptr).to_string_lossy().into_owned()
}

fn level_str(lvl: Level) -> &'static str {
    match lvl {
        Level::Step => "step",
        Level::Ok => "ok",
        Level::Err => "err",
        Level::Warn => "warn",
        Level::Skip => "skip",
        Level::Cmd => "cmd",
        Level::Info => "info",
    }
}

fn emit_event(kind: &str, json: &str) {
    let cb_ptr = CALLBACK.lock().ok().and_then(|g| *g);
    let Some(addr) = cb_ptr else { return; };
    if addr == 0 {
        return;
    }
    let cb: EventCallback = unsafe { std::mem::transmute(addr) };
    let ck = CString::new(kind).unwrap_or_default();
    let cj = CString::new(json.replace('\0', "")).unwrap_or_default();
    cb(ck.as_ptr(), cj.as_ptr());
}

fn emit_log(msg: &str) {
    let (ts, lvl) = logger::record_ui_line(msg);
    if let Ok(json) = serde_json::to_string(&LogPayload {
        ts,
        text: msg.to_string(),
        level: level_str(lvl),
    }) {
        emit_event("ui-log", &json);
    }
}

fn emit_progress(done: usize, total: usize, label: String) {
    if let Ok(json) = serde_json::to_string(&ProgressPayload { done, total, label }) {
        emit_event("job-progress", &json);
    }
}

fn current_rules() -> Vec<NpiRuleInfo> {
    tools::load_overlay_rules()
        .into_iter()
        .map(|(exe, mode)| NpiRuleInfo {
            exe,
            mode: mode.label(),
        })
        .collect()
}

fn try_begin_job(label: &str, total: usize) -> bool {
    if RUNNING.swap(true, Ordering::SeqCst) {
        emit_log("已有任务正在运行，请等待完成后再操作。");
        return false;
    }
    emit_progress(0, total, label.to_string());
    true
}

#[no_mangle]
pub extern "C" fn core_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            let _ = CString::from_raw(ptr);
        }
    }
}

#[no_mangle]
pub extern "C" fn core_init(cb: Option<EventCallback>) {
    logger::init();
    if let Ok(mut g) = CALLBACK.lock() {
        *g = cb.map(|f| f as usize);
    }
    logger::write_trace(Level::Info, "WinUI 3 已加载 rust_optimizer_core.dll");
}

#[no_mangle]
pub extern "C" fn core_get_init_state() -> *mut c_char {
    let steps = (0..STEP_COUNT)
        .map(|i| StepInfo {
            index: i,
            category: STEP_META[i].category,
            label: STEP_META[i].label,
            hint: STEP_META[i].hint,
        })
        .collect();
    let apps = (0..APP_COUNT)
        .map(|i| AppInfo {
            index: i,
            name: APPS[i].name,
            tag: APPS[i].tag,
            installed: false,
            icon: format!("app-{i}.png"),
        })
        .collect();
    let init = InitState {
        version: APP_VERSION,
        steps,
        apps,
        bsod_status: tools::bsod_quick_status(),
        rec_current_path: "检测中…".into(),
        has_embedded_npi: tools::has_embedded_npi(),
        npi_rules: current_rules(),
        log_path: logger::current_log_path().display().to_string(),
    };
    to_c_string(serde_json::to_string(&init).unwrap_or_else(|_| "{}".into()))
}

#[no_mangle]
pub extern "C" fn core_start_probe() {
    std::thread::spawn(|| {
        let snap = logger::collect_system_snapshot(tasks::ps);
        for line in snap {
            logger::write_trace(Level::Info, &line);
        }
        let rec = tools::get_nvidia_recording_path();
        if let Ok(j) = serde_json::to_string(&rec) {
            emit_event("rec-path", &j);
        }
        let installed: Vec<bool> = (0..APP_COUNT).map(apps::is_app_installed).collect();
        if let Ok(j) = serde_json::to_string(&installed) {
            emit_event("apps-installed", &j);
        }
    });
}

#[no_mangle]
pub extern "C" fn core_run_opt_steps(steps_json: *const c_char, nvidia_app: bool) {
    let raw = unsafe { from_c_str(steps_json) };
    let steps: Vec<usize> = serde_json::from_str(&raw).unwrap_or_default();
    if steps.is_empty() {
        emit_log("请先在右上角设置中开启至少 1 项优化。");
        return;
    }
    let total = steps.len();
    if !try_begin_job("正在执行优化…", total) {
        return;
    }
    std::thread::spawn(move || {
        let mut ok = 0usize;
        let mut skip = 0usize;
        let mut issue = 0usize;
        for (pos, idx) in steps.into_iter().enumerate() {
            emit_progress(pos, total, format!("正在执行第 {} / {STEP_COUNT} 项", idx + 1));
            let outcome = tasks::run_step(idx, nvidia_app, &|msg| emit_log(&msg));
            match outcome {
                StepOutcome::Success => ok += 1,
                StepOutcome::Skipped => skip += 1,
                StepOutcome::Warning | StepOutcome::Failed => issue += 1,
            }
            emit_progress(pos + 1, total, format!("已完成 {}/{total}", pos + 1));
        }
        emit_log(&format!("全部完成：成功 {ok}，跳过 {skip}，异常/提示 {issue}。"));
        if let Ok(j) = serde_json::to_string(&OptDonePayload { ok, skip, issue }) {
            emit_event("opt-done", &j);
        }
        emit_event("job-done", "null");
        RUNNING.store(false, Ordering::SeqCst);
    });
}

#[no_mangle]
pub extern "C" fn core_run_apps_install(indices_json: *const c_char, silent: bool) {
    let raw = unsafe { from_c_str(indices_json) };
    let indices: Vec<usize> = serde_json::from_str(&raw).unwrap_or_default();
    if indices.is_empty() {
        emit_log("请先开启至少 1 款软件。");
        return;
    }
    let total = indices.len();
    if !try_begin_job(&format!("正在安装 {total} 款软件…"), total) {
        return;
    }
    std::thread::spawn(move || {
        for (pos, idx) in indices.into_iter().enumerate() {
            emit_progress(pos, total, format!("正在安装 {}/{total}", pos + 1));
            apps::download_and_install(idx, silent, &|msg| emit_log(&msg));
        }
        let installed: Vec<bool> = (0..APP_COUNT).map(apps::is_app_installed).collect();
        if let Ok(j) = serde_json::to_string(&installed) {
            emit_event("apps-installed", &j);
        }
        emit_log("所选软件下载安装任务已结束。");
        emit_event("job-done", "null");
        RUNNING.store(false, Ordering::SeqCst);
    });
}

#[no_mangle]
pub extern "C" fn core_open_app_site(idx: usize) {
    let msgs = RefCell::new(Vec::new());
    apps::open_official_page(idx, &|m| msgs.borrow_mut().push(m));
    for m in msgs.into_inner() {
        emit_log(&m);
    }
}

#[no_mangle]
pub extern "C" fn core_bsod_scan() {
    if !try_begin_job("正在分析蓝屏转储…", 1) {
        return;
    }
    std::thread::spawn(|| {
        let summary = tools::run_bsod_analysis(&|msg| emit_log(&msg));
        if let Ok(j) = serde_json::to_string(&summary) {
            emit_event("bsod-status", &j);
        }
        emit_event("job-done", "null");
        RUNNING.store(false, Ordering::SeqCst);
    });
}

#[no_mangle]
pub extern "C" fn core_open_minidump() {
    let msgs = RefCell::new(Vec::new());
    tools::open_minidump_folder(&|m| msgs.borrow_mut().push(m));
    for m in msgs.into_inner() {
        emit_log(&m);
    }
}

#[no_mangle]
pub extern "C" fn core_rec_refresh() {
    if !try_begin_job("正在刷新录制路径…", 1) {
        return;
    }
    std::thread::spawn(|| {
        let p = tools::get_nvidia_recording_path();
        emit_log(&format!("当前 NVIDIA App 录制路径: {p}"));
        if let Ok(j) = serde_json::to_string(&p) {
            emit_event("rec-path", &j);
        }
        emit_event("job-done", "null");
        RUNNING.store(false, Ordering::SeqCst);
    });
}

#[no_mangle]
pub extern "C" fn core_rec_migrate(target: *const c_char, move_files: bool, sync_temp: bool) {
    let target = unsafe { from_c_str(target) };
    if !try_begin_job("正在迁移录制路径…", 1) {
        return;
    }
    std::thread::spawn(move || {
        tools::migrate_nvidia_recording_path(&target, move_files, sync_temp, &|msg| {
            emit_log(&msg)
        });
        let p = tools::get_nvidia_recording_path();
        if let Ok(j) = serde_json::to_string(&p) {
            emit_event("rec-path", &j);
        }
        emit_event("job-done", "null");
        RUNNING.store(false, Ordering::SeqCst);
    });
}

#[no_mangle]
pub extern "C" fn core_npi_prepare() {
    if !try_begin_job("正在准备 NPI 工具…", 1) {
        return;
    }
    std::thread::spawn(|| {
        let _ = tools::ensure_npi_downloaded(&|msg| emit_log(&msg));
        if let Ok(j) = serde_json::to_string(&current_rules()) {
            emit_event("npi-rules", &j);
        }
        emit_event("job-done", "null");
        RUNNING.store(false, Ordering::SeqCst);
    });
}

#[no_mangle]
pub extern "C" fn core_npi_open_gui() {
    let msgs = RefCell::new(Vec::new());
    tools::launch_npi_gui(&|m| msgs.borrow_mut().push(m));
    for m in msgs.into_inner() {
        emit_log(&m);
    }
}

#[no_mangle]
pub extern "C" fn core_npi_scan() {
    if !try_begin_job("正在扫描运行中程序…", 1) {
        return;
    }
    std::thread::spawn(|| {
        let list = tools::scan_running_apps();
        if list.is_empty() {
            emit_log("未扫描到带窗口的第三方程序。");
        } else {
            emit_log(&format!("发现 {} 个运行中的程序: {}", list.len(), list.join("、")));
        }
        emit_event("job-done", "null");
        RUNNING.store(false, Ordering::SeqCst);
    });
}

#[no_mangle]
pub extern "C" fn core_npi_apply(exe: *const c_char, mode: *const c_char) {
    let exe = unsafe { from_c_str(exe) };
    let mode_s = unsafe { from_c_str(mode) };
    let parsed = match mode_s.as_str() {
        "disable" => OverlayMode::Disable,
        "allow" => OverlayMode::Whitelist,
        _ => OverlayMode::Default,
    };
    if !try_begin_job("正在写入覆盖层规则…", 1) {
        return;
    }
    std::thread::spawn(move || {
        tools::apply_overlay_rule(&exe, parsed, &|msg| emit_log(&msg));
        if let Ok(j) = serde_json::to_string(&current_rules()) {
            emit_event("npi-rules", &j);
        }
        emit_event("job-done", "null");
        RUNNING.store(false, Ordering::SeqCst);
    });
}

#[no_mangle]
pub extern "C" fn core_get_log_export_text() -> *mut c_char {
    to_c_string(logger::full_export_text())
}

#[no_mangle]
pub extern "C" fn core_default_export_filename() -> *mut c_char {
    to_c_string(logger::default_export_filename())
}

#[no_mangle]
pub extern "C" fn core_export_log_file(dest: *const c_char) -> i64 {
    let dest = unsafe { from_c_str(dest) };
    match logger::export_to_file(Path::new(&dest)) {
        Ok(bytes) => {
            emit_log(&format!("✔ 完整诊断日志已导出: {dest} ({bytes} 字节)"));
            bytes as i64
        }
        Err(e) => {
            emit_log(&format!("✘ 导出日志失败: {e}"));
            -1
        }
    }
}

#[no_mangle]
pub extern "C" fn core_open_log_dir() {
    let dir = logger::current_logs_dir();
    let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
    emit_log(&format!("已打开日志目录: {}", dir.display()));
}

#[no_mangle]
pub extern "C" fn core_clear_log_view() {
    logger::reset_ui_counters();
    emit_log("界面日志已清空（完整会话记录仍保留在磁盘日志文件中）。");
}
