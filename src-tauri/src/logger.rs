//! Structured, persistent diagnostic logger.
//!
//! Every session automatically writes UTF-8 (CRLF) logs to:
//!   `%APPDATA%\rust-optimizer\logs\optimizer-YYYYMMDD-HHMMSS.log`
//! (falling back to `%TEMP%\rust-optimizer\logs\`).
//! Keeps at most the latest 20 log files so disk usage stays bounded.
//! Also provides a panic hook so GUI-mode aborts leave a trace on disk.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use windows::core::{w, PCWSTR};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, MB_TOPMOST};

const MAX_LOG_FILES: usize = 20;

struct LoggerState {
    file: Option<File>,
    path: PathBuf,
    dir: PathBuf,
    buffer: String,
    line_count: usize,
    warn_count: usize,
    err_count: usize,
}

static LOGGER: OnceLock<Mutex<LoggerState>> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Step,
    Ok,
    Skip,
    Warn,
    Err,
    Cmd,
}

impl Level {
    pub fn tag(self) -> &'static str {
        match self {
            Level::Info => "INFO",
            Level::Step => "STEP",
            Level::Ok => " OK ",
            Level::Skip => "SKIP",
            Level::Warn => "WARN",
            Level::Err => "ERR ",
            Level::Cmd => "CMD ",
        }
    }
}

pub fn classify_level(line: &str) -> Level {
    let t = line.trim_start();
    if t.starts_with('▶') {
        Level::Step
    } else if t.starts_with('✔') {
        Level::Ok
    } else if t.starts_with('✘') {
        Level::Err
    } else if t.starts_with('▲') {
        Level::Warn
    } else if t.starts_with('⊘') {
        Level::Skip
    } else if t.starts_with("[CMD]") {
        Level::Cmd
    } else if t.contains("失败")
        || t.contains("错误")
        || t.contains("缺失")
        || t.contains("拿不到")
        || t.contains("未安装")
        || t.contains("未内置")
        || t.contains("缺少")
        || t.contains("PANIC")
    {
        Level::Err
    } else if t.contains("注意")
        || t.contains("未处理")
        || t.contains("可能失败")
        || t.contains("未成功")
        || t.contains("fallback")
    {
        Level::Warn
    } else if t.contains("跳过")
        || t.contains("已存在")
        || t.contains("已安装")
        || t.contains("已启用")
        || t.contains("本来就是")
        || t.contains("都有驱动")
        || t.contains("不处理")
        || t.contains("已位于非系统盘")
    {
        Level::Skip
    } else if t.contains("完成")
        || t.contains("已添加")
        || t.contains("已关闭")
        || t.contains("已禁用")
        || t.contains("已写入")
        || t.contains("已卸载")
        || t.contains("已清理")
        || t.contains("已精简")
        || t.contains("已重启")
        || t.contains("已把")
        || t.contains("已更新")
        || t.contains("已导入")
        || t.contains("已启动")
        || t.contains("已就绪")
        || t.contains("已迁移")
        || t.contains("已重定向")
        || t.contains("已设置")
    {
        Level::Ok
    } else {
        Level::Info
    }
}

fn logs_dir() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("rust-optimizer").join("logs");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn prune_old_logs(dir: &PathBuf) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().map(|x| x.eq_ignore_ascii_case("log")).unwrap_or(false) {
                let m = fs::metadata(&p).ok()?.modified().ok()?;
                Some((m, p))
            } else {
                None
            }
        })
        .collect();
    files.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, old) in files.into_iter().skip(MAX_LOG_FILES) {
        let _ = fs::remove_file(old);
    }
}

fn timestamp_parts() -> (String, String, String) {
    unsafe {
        let st = GetLocalTime();
        let file_ts = format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
        );
        let full_ts = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, st.wMilliseconds
        );
        let short_ts = format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond);
        (file_ts, full_ts, short_ts)
    }
}

pub fn init() {
    let _ = LOGGER.get_or_init(|| {
        let dir = logs_dir();
        prune_old_logs(&dir);
        let (file_ts, _, _) = timestamp_parts();
        let path = dir.join(format!("optimizer-{file_ts}.log"));
        let file = OpenOptions::new().create(true).append(true).open(&path).ok();
        let mut state = LoggerState {
            file,
            path,
            dir,
            buffer: String::with_capacity(8192),
            line_count: 0,
            warn_count: 0,
            err_count: 0,
        };
        let header = format!(
            "==================== Windows 一键优化 v{} 诊断日志 ====================\r\n\
             日志路径: {}\r\n\
             程序路径: {}\r\n\
             ========================================================================\r\n",
            env!("CARGO_PKG_VERSION"),
            state.path.display(),
            std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| "unknown".into())
        );
        state.buffer.push_str(&header);
        if let Some(f) = state.file.as_mut() {
            let _ = f.write_all(header.as_bytes());
            let _ = f.flush();
        }
        Mutex::new(state)
    });

    // Record panics to disk and show a visible dialog before aborting (GUI subsystem has no console)
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".into());
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(|s| s.as_str()))
            .unwrap_or("(non-string panic payload)");
        let (_, full_ts, _) = timestamp_parts();
        let disk_line = format!("[{full_ts}] [ERR ] PANIC at {loc}: {msg}\r\n");

        let mut log_path_display = String::new();
        let mut wrote = false;
        if let Some(lock) = LOGGER.get() {
            // Use try_lock so panicking while holding LOGGER never deadlocks.
            if let Ok(mut st) = lock.try_lock() {
                log_path_display = st.path.display().to_string();
                st.buffer.push_str(&disk_line);
                if let Some(f) = st.file.as_mut() {
                    wrote = f.write_all(disk_line.as_bytes()).is_ok();
                    let _ = f.flush();
                }
            }
        }
        if !wrote {
            let fallback = logs_dir().join("panic-fallback.log");
            log_path_display = fallback.display().to_string();
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&fallback) {
                let _ = f.write_all(disk_line.as_bytes());
                let _ = f.flush();
            }
        }

        let body: Vec<u16> = format!(
            "程序发生致命错误并即将退出。\r\n\r\n位置: {loc}\r\n原因: {msg}\r\n\r\n日志路径:\r\n{log_path_display}\r\n\r\n请将此日志内容反馈以排查问题。"
        )
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
        unsafe {
            let _ = MessageBoxW(
                None,
                PCWSTR(body.as_ptr()),
                w!("Windows 一键优化 — 致命错误"),
                MB_OK | MB_ICONERROR | MB_TOPMOST,
            );
        }
    }));
}

fn push_formatted(level: Level, msg: &str, count_for_ui: bool) -> String {
    let (_, full_ts, short_ts) = timestamp_parts();
    let tag = level.tag();
    let disk_line = format!("[{full_ts}] [{tag}] {msg}\r\n");
    if let Some(lock) = LOGGER.get() {
        if let Ok(mut st) = lock.lock() {
            st.buffer.push_str(&disk_line);
            if count_for_ui {
                st.line_count += 1;
                match level {
                    Level::Warn => st.warn_count += 1,
                    Level::Err => st.err_count += 1,
                    _ => {}
                }
            }
            if let Some(f) = st.file.as_mut() {
                let _ = f.write_all(disk_line.as_bytes());
                let _ = f.flush();
            }
        }
    }
    short_ts
}

/// Record a user-visible UI log line (also persisted to disk with full timestamp + level).
pub fn record_ui_line(msg: &str) -> (String, Level) {
    let level = classify_level(msg);
    let short_ts = push_formatted(level, msg, true);
    (short_ts, level)
}

/// Record a detailed diagnostic trace line ONLY to the persistent file & export/copy buffer
/// (keeps the on-screen console readable while preserving complete command diagnostics).
pub fn write_trace(level: Level, msg: &str) {
    let _ = push_formatted(level, msg, false);
}

pub fn full_export_text() -> String {
    LOGGER
        .get()
        .and_then(|m| m.lock().ok())
        .map(|st| st.buffer.clone())
        .unwrap_or_default()
}

pub fn current_log_path() -> PathBuf {
    LOGGER
        .get()
        .and_then(|m| m.lock().ok())
        .map(|st| st.path.clone())
        .unwrap_or_else(logs_dir)
}

pub fn current_logs_dir() -> PathBuf {
    LOGGER
        .get()
        .and_then(|m| m.lock().ok())
        .map(|st| st.dir.clone())
        .unwrap_or_else(logs_dir)
}

pub fn stats() -> (usize, usize, usize) {
    LOGGER
        .get()
        .and_then(|m| m.lock().ok())
        .map(|st| (st.line_count, st.warn_count, st.err_count))
        .unwrap_or((0, 0, 0))
}

pub fn reset_ui_counters() {
    if let Some(lock) = LOGGER.get() {
        if let Ok(mut st) = lock.lock() {
            st.line_count = 0;
            st.warn_count = 0;
            st.err_count = 0;
            // Keep session file intact on disk, insert a clear marker instead of deleting history
            let (_, full_ts, _) = timestamp_parts();
            let marker = format!("[{full_ts}] [INFO] --- 用户清空了界面日志视图（磁盘文件完整保留）---\r\n");
            if let Some(f) = st.file.as_mut() {
                let _ = f.write_all(marker.as_bytes());
                let _ = f.flush();
            }
            st.buffer.push_str(&marker);
        }
    }
}

pub fn default_export_filename() -> String {
    let (file_ts, _, _) = timestamp_parts();
    format!("rust-optimizer-{file_ts}.log")
}

/// Write full structured log (UTF-8 with CRLF) to an arbitrary user-chosen file.
pub fn export_to_file(path: &std::path::Path) -> std::io::Result<usize> {
    let data = full_export_text();
    let bytes = data.as_bytes();
    fs::write(path, bytes)?;
    Ok(bytes.len())
}

/// Collect a concise, actionable system environment snapshot for diagnostics.
pub fn collect_system_snapshot(ps_fn: fn(&str) -> (bool, String)) -> Vec<String> {
    let (_, out) = ps_fn(r#"
$os = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion' -ErrorAction SilentlyContinue
$prod = if ($os.ProductName) { $os.ProductName } else { 'Windows' }
$dv   = if ($os.DisplayVersion) { $os.DisplayVersion } else { $os.ReleaseId }
$bld  = "$($os.CurrentBuild).$($os.UBR)"
$id   = [Security.Principal.WindowsIdentity]::GetCurrent()
$adm  = ([Security.Principal.WindowsPrincipal]$id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$cs   = Get-CimInstance Win32_ComputerSystem -ErrorAction SilentlyContinue
$cpu  = (Get-CimInstance Win32_Processor -ErrorAction SilentlyContinue | Select-Object -First 1).Name
$ram  = if ($cs.TotalPhysicalMemory) { [math]::Round($cs.TotalPhysicalMemory / 1GB, 1) } else { 0 }
Write-Output "系统信息: $prod $dv (Build $bld) | 账号: $($id.Name) | 管理员: $adm"
Write-Output "硬件配置: CPU $cpu | 内存 ${ram} GB"
$gpus = Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue
foreach ($g in $gpus) {
  Write-Output "显卡设备: $($g.Name) (驱动 $($g.DriverVersion))"
}
$drives = [System.IO.DriveInfo]::GetDrives() | Where-Object { $_.IsReady } | ForEach-Object {
  $free = [math]::Round($_.AvailableFreeSpace / 1GB, 1)
  $tot  = [math]::Round($_.TotalSize / 1GB, 1)
  "$($_.Name.TrimEnd('\'))($($_.DriveType)/$($_.DriveFormat)) ${free}/${tot}GB"
}
Write-Output ("磁盘信息: " + ($drives -join '  '))
"#);
    let mut lines: Vec<String> = out
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if lines.is_empty() {
        lines.push("系统信息采集失败（PowerShell 未返回输出）".to_string());
    }
    lines
}
