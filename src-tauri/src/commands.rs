//! Tauri v2 IPC commands connecting the Apple Liquid Glass web UI to the
//! existing Windows optimizer backend (`tasks`, `apps`, `tools`, `logger`).

use std::cell::RefCell;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, FOS_FILEMUSTEXIST,
    FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};

use crate::apps::{self, APPS, APP_COUNT};
use crate::logger::{self, Level};
use crate::tasks::{self, StepOutcome, STEP_COUNT, STEP_META};
use crate::tools::{self, OverlayMode};

static RUNNING: AtomicBool = AtomicBool::new(false);

struct RunningGuard;
impl Drop for RunningGuard {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::SeqCst);
    }
}

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Serialize)]
pub struct LogPayload {
    pub ts: String,
    pub text: String,
    pub level: &'static str,
}

#[derive(Clone, Serialize)]
pub struct StepInfo {
    pub index: usize,
    pub category: usize,
    pub label: &'static str,
}

#[derive(Clone, Serialize)]
pub struct AppInfo {
    pub index: usize,
    pub name: &'static str,
    pub installed: bool,
    pub icon: String,
}

#[derive(Clone, Serialize)]
pub struct NpiRuleInfo {
    pub exe: String,
    pub mode: &'static str,
}

pub struct InitProbeCache {
    pub rec_path: Option<String>,
    pub migrate_dest: Option<String>,
    pub apps_installed: Option<Vec<bool>>,
}

static INIT_PROBE: std::sync::OnceLock<std::sync::Mutex<InitProbeCache>> = std::sync::OnceLock::new();

pub fn init_probe_cache() -> &'static std::sync::Mutex<InitProbeCache> {
    INIT_PROBE.get_or_init(|| {
        std::sync::Mutex::new(InitProbeCache {
            rec_path: None,
            migrate_dest: None,
            apps_installed: None,
        })
    })
}

#[derive(Clone, Serialize)]
pub struct InitState {
    pub version: &'static str,
    pub steps: Vec<StepInfo>,
    pub apps: Vec<AppInfo>,
    pub bsod_status: String,
    pub rec_current_path: String,
    pub migrate_dest: String,
    pub has_embedded_npi: bool,
    pub npi_rules: Vec<NpiRuleInfo>,
    pub log_path: String,
    pub log_stats: (usize, usize, usize),
    pub fixed_drives: Vec<String>,
}

#[derive(Clone, Serialize)]
pub struct ProgressPayload {
    pub done: usize,
    pub total: usize,
    pub label: String,
}

#[derive(Clone, Serialize)]
pub struct OptDonePayload {
    pub ok: usize,
    pub skip: usize,
    pub issue: usize,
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

pub fn emit_log(app: &AppHandle, msg: &str) {
    let (ts, lvl) = logger::record_ui_line(msg);
    let _ = app.emit(
        "ui-log",
        LogPayload {
            ts,
            text: msg.to_string(),
            level: level_str(lvl),
        },
    );
    if let Some(rest) = msg.trim().strip_prefix("DISM 进度:") {
        if let Ok(pct) = rest.trim().trim_end_matches('%').parse::<u32>() {
            let _ = app.emit("sub-progress", pct.min(100));
        }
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

fn try_begin_job(app: &AppHandle, label: &str, total: usize) -> Option<RunningGuard> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        emit_log(app, "已有任务正在运行，请等待完成后再操作。");
        return None;
    }
    let _ = app.emit(
        "job-progress",
        ProgressPayload {
            done: 0,
            total,
            label: label.to_string(),
        },
    );
    Some(RunningGuard)
}

#[tauri::command]
pub fn get_init_state() -> InitState {
    let steps = (0..STEP_COUNT)
        .map(|i| StepInfo {
            index: i,
            category: STEP_META[i].category,
            label: STEP_META[i].label,
        })
        .collect();
    let probe = init_probe_cache().lock().ok();
    let cached_installed = probe.as_ref().and_then(|p| p.apps_installed.as_ref());
    let cached_rec = probe.as_ref().and_then(|p| p.rec_path.clone());
    let cached_mig = probe.as_ref().and_then(|p| p.migrate_dest.clone());
    let apps = (0..APP_COUNT)
        .map(|i| AppInfo {
            index: i,
            name: APPS[i].name,
            installed: cached_installed.and_then(|v| v.get(i).copied()).unwrap_or(false),
            icon: format!("icons/app-{i}.png"),
        })
        .collect();
    drop(probe);
    InitState {
        version: APP_VERSION,
        steps,
        apps,
        bsod_status: tools::bsod_quick_status(),
        rec_current_path: cached_rec.unwrap_or_else(|| "检测中…".into()),
        migrate_dest: cached_mig.unwrap_or_default(),
        has_embedded_npi: tools::has_embedded_npi(),
        npi_rules: current_rules(),
        log_path: logger::current_log_path().display().to_string(),
        log_stats: logger::stats(),
        fixed_drives: tools::list_fixed_drives(),
    }
}

fn is_parallel_safe_step(idx: usize) -> bool {
    match idx {
        // 原生 Rust 注册表/独立策略项（统一在末尾重启 Explorer，不触发 MSI 安装互斥）
        // 排除 7（卸载 OneDrive，会操作 {018D5C66-...} 键）、11（改刷新率）和 20（N 卡全屏缩放，与 11 共享 ChangeDisplaySettingsEx）
        0 | 1 | 2 | 3 | 4 | 5 | 6 | 14 | 15 | 16 | 17 | 19 => true,
        _ => false,
    }
}

#[tauri::command]
pub fn run_opt_steps(app: AppHandle, steps: Vec<usize>, nvidia_app: bool) {
    if steps.is_empty() {
        emit_log(&app, "请先在右上角设置中开启至少 1 项优化。");
        return;
    }
    let total = steps.len();
    let Some(_guard) = try_begin_job(&app, "正在执行优化…", total) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = _guard;
        use std::collections::VecDeque;
        use std::sync::atomic::AtomicUsize;
        use std::sync::Mutex;

        let clear_desktop_bags = steps.contains(&3);
        let clear_icon_cache = steps.contains(&15);
        let need_explorer_restart = steps
            .iter()
            .any(|s| matches!(s, 3 | 4 | 9 | 13 | 15 | 16));
        let mut parallel_steps = Vec::new();
        let mut seq_steps = Vec::new();
        for idx in steps {
            if is_parallel_safe_step(idx) {
                parallel_steps.push(idx);
            } else {
                seq_steps.push(idx);
            }
        }

        let ok_count = AtomicUsize::new(0);
        let skip_count = AtomicUsize::new(0);
        let issue_count = AtomicUsize::new(0);
        let done_count = AtomicUsize::new(0);

        let record_outcome = |outcome: StepOutcome| {
            match outcome {
                StepOutcome::Success => ok_count.fetch_add(1, Ordering::Relaxed),
                StepOutcome::Skipped => skip_count.fetch_add(1, Ordering::Relaxed),
                StepOutcome::Warning | StepOutcome::Failed => issue_count.fetch_add(1, Ordering::Relaxed),
            };
            let finished = done_count.fetch_add(1, Ordering::Relaxed) + 1;
            let _ = app.emit(
                "job-progress",
                ProgressPayload {
                    done: finished,
                    total,
                    label: format!("已完成 {finished}/{total}"),
                },
            );
        };

        if !parallel_steps.is_empty() {
            let n = parallel_steps.len();
            let workers = n.min(6);
            emit_log(
                &app,
                &format!("▶ 并发执行 {n} 项独立系统优化（{workers} 线程加速中）…"),
            );
            let queue = Mutex::new(VecDeque::from(parallel_steps));
            std::thread::scope(|s| {
                for _ in 0..workers {
                    s.spawn(|| {
                        while let Some(idx) = {
                            let mut guard = queue.lock().unwrap();
                            guard.pop_front()
                        } {
                            let outcome =
                                tasks::run_step(idx, nvidia_app, &|msg| emit_log(&app, &msg));
                            record_outcome(outcome);
                        }
                    });
                }
            });
        }

        for idx in seq_steps {
            let cur = done_count.load(Ordering::Relaxed);
            let _ = app.emit(
                "job-progress",
                ProgressPayload {
                    done: cur,
                    total,
                    label: format!("正在执行第 {} / {STEP_COUNT} 项", idx + 1),
                },
            );
            let outcome = tasks::run_step(idx, nvidia_app, &|msg| emit_log(&app, &msg));
            record_outcome(outcome);
        }

        if need_explorer_restart {
            tasks::restart_explorer(clear_desktop_bags, clear_icon_cache, &|msg| {
                emit_log(&app, &msg)
            });
        }

        let ok = ok_count.load(Ordering::Relaxed);
        let skip = skip_count.load(Ordering::Relaxed);
        let issue = issue_count.load(Ordering::Relaxed);
        emit_log(
            &app,
            &format!("全部完成：成功 {ok}，跳过 {skip}，异常/提示 {issue}。"),
        );
        let _ = app.emit("opt-done", OptDonePayload { ok, skip, issue });
        let _ = app.emit("job-done", ());
    });
}

#[tauri::command]
pub fn run_apps_install(app: AppHandle, indices: Vec<usize>, silent: bool) {
    if indices.is_empty() {
        emit_log(&app, "请先开启至少 1 款软件。");
        return;
    }
    let total = indices.len();
    let Some(_guard) = try_begin_job(&app, &format!("正在安装 {total} 款软件…"), total) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = _guard;
        for (pos, idx) in indices.into_iter().enumerate() {
            let _ = app.emit(
                "job-progress",
                ProgressPayload {
                    done: pos,
                    total,
                    label: format!("正在安装 {}/{total}", pos + 1),
                },
            );
            apps::download_and_install(idx, silent, &|msg| emit_log(&app, &msg));
        }
        let installed: Vec<bool> = (0..APP_COUNT).map(apps::is_app_installed).collect();
        let _ = app.emit("apps-installed", installed);
        emit_log(&app, "所选软件下载安装任务已结束。");
        let _ = app.emit("job-done", ());
    });
}

#[tauri::command]
pub fn open_app_site(app: AppHandle, idx: usize) {
    let msgs = RefCell::new(Vec::new());
    apps::open_official_page(idx, &|m| msgs.borrow_mut().push(m));
    for m in msgs.into_inner() {
        emit_log(&app, &m);
    }
}

#[tauri::command]
pub fn open_repo_url() {
    tasks::open_url("https://github.com/awoaixxx/rust-optimizer");
}

#[tauri::command]
pub fn bsod_scan(app: AppHandle) {
    let Some(_guard) = try_begin_job(&app, "正在分析蓝屏转储…", 1) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = _guard;
        let summary = tools::run_bsod_analysis(&|msg| emit_log(&app, &msg));
        let _ = app.emit("bsod-status", summary);
        let _ = app.emit("job-done", ());
    });
}

#[tauri::command]
pub fn open_minidump(app: AppHandle) {
    let msgs = RefCell::new(Vec::new());
    tools::open_minidump_folder(&|m| msgs.borrow_mut().push(m));
    for m in msgs.into_inner() {
        emit_log(&app, &m);
    }
}

#[tauri::command]
pub fn rec_refresh(app: AppHandle) {
    std::thread::spawn(move || {
        let p = tools::get_nvidia_recording_path();
        emit_log(&app, &format!("当前 NVIDIA App 录制路径: {p}"));
        let _ = app.emit("rec-path", p);
    });
}

#[tauri::command]
pub fn rec_migrate(app: AppHandle, target: String, move_files: bool, sync_temp: bool) {
    let Some(_guard) = try_begin_job(&app, "正在迁移录制路径…", 1) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = _guard;
        tools::migrate_nvidia_recording_path(&target, move_files, sync_temp, &|msg| {
            emit_log(&app, &msg)
        });
        let p = tools::get_nvidia_recording_path();
        let _ = app.emit("rec-path", p);
        let _ = app.emit("job-done", ());
    });
}

#[tauri::command]
pub fn npi_prepare(app: AppHandle) {
    let Some(_guard) = try_begin_job(&app, "正在准备 NPI 工具…", 1) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = _guard;
        let _ = tools::ensure_npi_downloaded(&|msg| emit_log(&app, &msg));
        let _ = app.emit("npi-rules", current_rules());
        let _ = app.emit("job-done", ());
    });
}

#[tauri::command]
pub fn npi_open_gui(app: AppHandle) {
    std::thread::spawn(move || {
        tools::launch_npi_gui(&|m| emit_log(&app, &m));
    });
}

#[tauri::command]
pub fn npi_scan(app: AppHandle) {
    let Some(_guard) = try_begin_job(&app, "正在扫描系统程序…", 1) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = _guard;
        let list = tools::scan_running_apps();
        if list.is_empty() {
            emit_log(&app, "未扫描到可配置的程序。");
        } else {
            emit_log(
                &app,
                &format!("扫描到 {} 个系统程序: {}", list.len(), list.join("、")),
            );
        }
        let _ = app.emit("npi-scanned", list);
        let _ = app.emit("job-done", ());
    });
}

#[tauri::command]
pub fn get_npi_profiles() -> Vec<String> {
    tools::enum_npi_profiles()
}

#[tauri::command]
pub fn npi_query_status(name: String) -> String {
    tools::query_overlay_status(&name)
}

#[tauri::command]
pub fn npi_apply(app: AppHandle, exe: String, mode: String) {
    let parsed = match mode.as_str() {
        "disable" => OverlayMode::Disable,
        "allow" => OverlayMode::Whitelist,
        _ => OverlayMode::Default,
    };
    let Some(_guard) = try_begin_job(&app, "正在写入覆盖层规则…", 1) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = _guard;
        tools::apply_overlay_rule(&exe, parsed, &|msg| emit_log(&app, &msg));
        let _ = app.emit("npi-rules", current_rules());
        let _ = app.emit("job-done", ());
    });
}

#[tauri::command]
pub fn migrate_scan(app: AppHandle) {
    let Some(_guard) = try_begin_job(&app, "正在扫描 C 盘软件目录…", 1) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = _guard;
        let dest = tools::default_migrate_root();
        let list = tools::scan_migrate_candidates();
        let count = list.len();
        emit_log(&app, &format!("扫描到 {count} 个可迁移 C 盘软件目录"));
        let _ = app.emit("migrate-dest", dest);
        let _ = app.emit("clean-hogs", list);
        let _ = app.emit("clean-status", format!("✔ 已扫描 C 盘软件目录：发现 {count} 个可迁移项"));
        let _ = app.emit("job-done", ());
    });
}

#[tauri::command]
pub fn open_folder(path: String) {
    let clean = path.trim();
    if !clean.is_empty() {
        let _ = std::process::Command::new("explorer.exe").arg(clean).spawn();
    }
}

#[tauri::command]
pub fn migrate_folders_batch(app: AppHandle, srcs: Vec<String>, dest_parent: String) {
    if srcs.is_empty() {
        emit_log(&app, "请先勾选至少 1 个要迁移的文件夹。");
        return;
    }
    if CLEAN_RUNNING.load(Ordering::SeqCst) {
        emit_log(&app, "后台垃圾清理正在进行中，请等待清理完成后再执行文件夹迁移。");
        return;
    }
    let total = srcs.len();
    let Some(_guard) = try_begin_job(&app, &format!("正在批量迁移 {total} 个文件夹…"), total) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = _guard;
        let mut ok_count = 0usize;
        for (pos, src) in srcs.into_iter().enumerate() {
            let _ = app.emit(
                "job-progress",
                ProgressPayload {
                    done: pos,
                    total,
                    label: format!("正在迁移 {}/{total}", pos + 1),
                },
            );
            if tools::migrate_folder_with_junction(&src, &dest_parent, &|msg| emit_log(&app, &msg)) {
                ok_count += 1;
                let st = tools::check_folder_junction_status(&src);
                let _ = app.emit("clean-hog-migrated", (src, st));
            }
        }
        let _ = app.emit(
            "clean-status",
            format!("✔ 批量迁移完成：成功 {ok_count} / {total} 个目录"),
        );
        let _ = app.emit("job-done", ());
    });
}

static CLEAN_RUNNING: AtomicBool = AtomicBool::new(false);

struct CleanRunningGuard;
impl Drop for CleanRunningGuard {
    fn drop(&mut self) {
        CLEAN_RUNNING.store(false, Ordering::SeqCst);
    }
}

#[tauri::command]
pub fn clean_system_cache(app: AppHandle, deep: bool) {
    if CLEAN_RUNNING.swap(true, Ordering::SeqCst) {
        emit_log(&app, "后台垃圾清理正在进行中，请稍候…");
        return;
    }
    let _guard = CleanRunningGuard;
    std::thread::spawn(move || {
        let _guard = _guard;
        let summary = tools::run_system_cleanup(deep, &|msg| emit_log(&app, &msg));
        let _ = app.emit("clean-status", summary);
    });
}

#[tauri::command]
pub fn scan_c_bloated(app: AppHandle, drives: Option<Vec<String>>) {
    let Some(_guard) = try_begin_job(&app, "正在排查大文件夹…", 1) else {
        return;
    };
    let target_drives = drives.unwrap_or_default();
    std::thread::spawn(move || {
        let _guard = _guard;
        let list = tools::scan_drives_bloated_folders(&target_drives, &|msg| emit_log(&app, &msg));
        let count = list.len();
        let _ = app.emit("clean-hogs", list);
        let _ = app.emit("clean-status", format!("✔ 文件排查完成：发现 {count} 个大文件夹"));
        let _ = app.emit("job-done", ());
    });
}

#[tauri::command]
pub fn dx_smart_repair(app: AppHandle) {
    let Some(_guard) = try_begin_job(&app, "正在智能校验并修复运行库…", 1) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = _guard;
        let summary = tools::smart_repair_dx_and_vc(&|msg| emit_log(&app, &msg));
        let _ = app.emit("dx-status", summary);
        let _ = app.emit("job-done", ());
    });
}

#[tauri::command]
pub fn dx_full_repair(app: AppHandle) {
    let Some(_guard) = try_begin_job(&app, "正在下载并强制修复全套运行库…", 1) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = _guard;
        let summary = tools::force_repair_full_dx_and_vc(&|msg| emit_log(&app, &msg));
        let _ = app.emit("dx-status", summary);
        let _ = app.emit("job-done", ());
    });
}

#[tauri::command]
pub fn sfc_repair(app: AppHandle) {
    let Some(_guard) = try_begin_job(&app, "正在执行系统文件修复 (sfc /scannow)…", 1) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = _guard;
        let summary = tools::run_sfc_scan(&|msg| emit_log(&app, &msg));
        let _ = app.emit("dx-status", summary);
        let _ = app.emit("job-done", ());
    });
}

#[tauri::command]
pub fn tb_launch(app: AppHandle) {
    std::thread::spawn(move || {
        let status = tools::launch_transparent_taskbar(&|msg| emit_log(&app, &msg));
        let _ = app.emit("tb-status", status);
    });
}

#[tauri::command]
pub fn tb_stop(app: AppHandle) {
    std::thread::spawn(move || {
        let status = tools::stop_transparent_taskbar(&|msg| emit_log(&app, &msg));
        let _ = app.emit("tb-status", status);
    });
}

#[tauri::command]
pub fn tb_open_dir(app: AppHandle) {
    let msgs = RefCell::new(Vec::new());
    tools::open_transparent_taskbar_folder(&|m| msgs.borrow_mut().push(m));
    for m in msgs.into_inner() {
        emit_log(&app, &m);
    }
}

#[tauri::command]
pub fn ddu_launch(app: AppHandle) {
    std::thread::spawn(move || {
        let status = tools::launch_ddu(&|msg| emit_log(&app, &msg));
        let _ = app.emit("nv-misc-status", status);
    });
}

#[tauri::command]
pub fn nv_panel_repair(app: AppHandle) {
    let Some(_guard) = try_begin_job(&app, "正在静默修复 NVIDIA 控制面板…", 1) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = _guard;
        let status = tools::repair_nvidia_control_panel(&|msg| emit_log(&app, &msg));
        let _ = app.emit("nv-misc-status", status);
        let _ = app.emit("job-done", ());
    });
}

#[tauri::command]
pub fn hibit_launch(app: AppHandle) {
    let Some(_guard) = try_begin_job(&app, "正在准备并启动 HiBit Uninstaller…", 1) else {
        return;
    };
    std::thread::spawn(move || {
        let _guard = _guard;
        let status = tools::launch_hibit_uninstaller(&|msg| emit_log(&app, &msg));
        let _ = app.emit("hibit-status", status);
        let _ = app.emit("job-done", ());
    });
}

#[tauri::command]
pub fn get_log_export_text() -> String {
    logger::full_export_text()
}

#[tauri::command]
pub fn get_log_stats() -> (usize, usize, usize) {
    logger::stats()
}

#[tauri::command]
pub fn open_log_dir(app: AppHandle) {
    let dir = logger::current_logs_dir();
    let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
    emit_log(&app, &format!("已打开日志目录: {}", dir.display()));
}

#[tauri::command]
pub fn clear_log_view(app: AppHandle) {
    logger::reset_ui_counters();
    emit_log(&app, "界面日志已清空（完整会话记录仍保留在磁盘日志文件中）。");
}

#[tauri::command]
pub fn export_log_dialog(app: AppHandle, window: tauri::WebviewWindow) -> Option<String> {
    let owner = window
        .hwnd()
        .map(|h| HWND(h.0 as usize as *mut _))
        .unwrap_or_default();
    let default_name = logger::default_export_filename();
    let dest = unsafe { pick_save_log_file(owner, &default_name) }?;
    match logger::export_to_file(Path::new(&dest)) {
        Ok(bytes) => {
            emit_log(&app, &format!("✔ 完整诊断日志已导出: {dest} ({bytes} 字节)"));
            Some(dest)
        }
        Err(e) => {
            emit_log(&app, &format!("✘ 导出日志失败: {e}"));
            None
        }
    }
}

#[tauri::command]
pub fn pick_folder_dialog(window: tauri::WebviewWindow, title: String) -> Option<String> {
    let owner = window
        .hwnd()
        .map(|h| HWND(h.0 as usize as *mut _))
        .unwrap_or_default();
    unsafe { pick_folder(owner, &title) }
}

#[tauri::command]
pub fn pick_exe_dialog(window: tauri::WebviewWindow, title: String) -> Option<String> {
    let owner = window
        .hwnd()
        .map(|h| HWND(h.0 as usize as *mut _))
        .unwrap_or_default();
    unsafe { pick_exe_file(owner, &title) }
}

// ---------------------------------------------------------------- Win32 shell dialogs

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn pwstr_to_string(pw: PWSTR) -> String {
    if pw.0.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *pw.0.add(len) != 0 {
        len += 1;
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(pw.0, len));
    CoTaskMemFree(Some(pw.0 as *const _));
    s
}

struct ComInitGuard(bool);
impl ComInitGuard {
    unsafe fn new() -> Self {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // S_OK (0) or S_FALSE (1) mean we owe a matching CoUninitialize().
        Self(hr.0 == 0 || hr.0 == 1)
    }
}
impl Drop for ComInitGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

unsafe fn pick_folder(owner: HWND, title: &str) -> Option<String> {
    let _com = ComInitGuard::new();
    let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
    let opts = dlg.GetOptions().unwrap_or_default();
    let _ = dlg.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST);
    let t = wide(title);
    let _ = dlg.SetTitle(PCWSTR(t.as_ptr()));
    dlg.Show(owner).ok().and_then(|_| {
        let item = dlg.GetResult().ok()?;
        let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        Some(pwstr_to_string(pw))
    })
}

unsafe fn pick_exe_file(owner: HWND, title: &str) -> Option<String> {
    let _com = ComInitGuard::new();
    let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
    let opts = dlg.GetOptions().unwrap_or_default();
    let _ = dlg.SetOptions(opts | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST);
    let t = wide(title);
    let _ = dlg.SetTitle(PCWSTR(t.as_ptr()));
    let name = wide("可执行程序 (*.exe)");
    let spec = wide("*.exe");
    let filters = [COMDLG_FILTERSPEC {
        pszName: PCWSTR(name.as_ptr()),
        pszSpec: PCWSTR(spec.as_ptr()),
    }];
    let _ = dlg.SetFileTypes(&filters);
    dlg.Show(owner).ok().and_then(|_| {
        let item = dlg.GetResult().ok()?;
        let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        Some(pwstr_to_string(pw))
    })
}

unsafe fn pick_save_log_file(owner: HWND, default_name: &str) -> Option<String> {
    let _com = ComInitGuard::new();
    let dlg: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
    let opts = dlg.GetOptions().unwrap_or_default();
    let _ = dlg.SetOptions(opts | FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST);
    let t = wide("导出诊断日志");
    let _ = dlg.SetTitle(PCWSTR(t.as_ptr()));
    let dn = wide(default_name);
    let _ = dlg.SetFileName(PCWSTR(dn.as_ptr()));
    let name = wide("日志文件 (*.log)");
    let spec = wide("*.log");
    let filters = [COMDLG_FILTERSPEC {
        pszName: PCWSTR(name.as_ptr()),
        pszSpec: PCWSTR(spec.as_ptr()),
    }];
    let _ = dlg.SetFileTypes(&filters);
    dlg.Show(owner).ok().and_then(|_| {
        let item = dlg.GetResult().ok()?;
        let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        Some(pwstr_to_string(pw))
    })
}
