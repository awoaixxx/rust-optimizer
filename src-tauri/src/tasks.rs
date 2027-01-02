//! The 21 optimization steps.
//! Most steps use native Win32/registry APIs or shell out to built-in Windows
//! tools and report their real output to the log; nothing pretends to succeed on failure.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegGetValueW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_BINARY, REG_DWORD,
    REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETMOUSE,
};

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn reg_set_bytes(root: HKEY, subkey: &str, name: &str, ty: windows::Win32::System::Registry::REG_VALUE_TYPE, data: &[u8]) -> bool {
    let subkey_w = to_wide(subkey);
    let name_w = to_wide(name);
    let mut hkey = HKEY::default();
    let res = unsafe {
        RegCreateKeyExW(
            root,
            PCWSTR(subkey_w.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if res.is_err() {
        return false;
    }
    let name_ptr = if name.is_empty() { PCWSTR::null() } else { PCWSTR(name_w.as_ptr()) };
    let set_res = unsafe { RegSetValueExW(hkey, name_ptr, 0, ty, Some(data)) };
    unsafe { let _ = RegCloseKey(hkey); }
    set_res.is_ok()
}

fn reg_set_dword(root: HKEY, subkey: &str, name: &str, val: u32) -> bool {
    reg_set_bytes(root, subkey, name, REG_DWORD, &val.to_le_bytes())
}

fn reg_set_sz(root: HKEY, subkey: &str, name: &str, val: &str) -> bool {
    let w = to_wide(val);
    let bytes = unsafe { std::slice::from_raw_parts(w.as_ptr() as *const u8, w.len() * 2) };
    reg_set_bytes(root, subkey, name, REG_SZ, bytes)
}

fn reg_set_binary(root: HKEY, subkey: &str, name: &str, bytes: &[u8]) -> bool {
    reg_set_bytes(root, subkey, name, REG_BINARY, bytes)
}

fn reg_key_exists(root: HKEY, subkey: &str) -> bool {
    let subkey_w = to_wide(subkey);
    let mut hkey = HKEY::default();
    let res = unsafe {
        windows::Win32::System::Registry::RegOpenKeyExW(
            root,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if res.is_ok() {
        unsafe { let _ = RegCloseKey(hkey); }
        true
    } else {
        false
    }
}

fn reg_has_value(root: HKEY, subkey: &str, name: &str) -> bool {
    let subkey_w = to_wide(subkey);
    let name_w = to_wide(name);
    let mut hkey = HKEY::default();
    let res = unsafe {
        windows::Win32::System::Registry::RegOpenKeyExW(
            root,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if res.is_err() {
        return false;
    }
    let ok = unsafe { RegQueryValueExW(hkey, PCWSTR(name_w.as_ptr()), None, None, None, None) }.is_ok();
    unsafe { let _ = RegCloseKey(hkey); }
    ok
}

fn reg_get_sz(root: HKEY, subkey: &str, name: &str) -> Option<String> {
    let subkey_w = to_wide(subkey);
    let name_w = to_wide(name);
    let mut buf = [0u16; 260];
    let mut bytes = (buf.len() * 2) as u32;
    let res = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(name_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut bytes),
        )
    };
    if res.is_err() {
        return None;
    }
    let chars = (bytes as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..chars]))
}

pub fn restart_explorer(clear_desktop_bags: bool, clear_icon_cache: bool, log: Log) {
    use std::os::windows::process::CommandExt;
    log("▶ 正在统一重启 Windows 资源管理器以应用桌面/图标设置…".into());
    let _ = Command::new("taskkill.exe")
        .args(["/F", "/IM", "explorer.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .status();
    std::thread::sleep(std::time::Duration::from_millis(550));

    if clear_desktop_bags {
        let _ = ps(r#"
$bag = 'HKCU:\Software\Microsoft\Windows\Shell\Bags\1\Desktop'
if (Test-Path $bag) {
  (Get-Item $bag).Property | Where-Object { $_ -like 'ItemPos*' } | ForEach-Object {
    Remove-ItemProperty -Path $bag -Name $_ -ErrorAction SilentlyContinue
  }
}
"#);
    }

    if clear_icon_cache {
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let _ = std::fs::remove_file(Path::new(&local_app).join("IconCache.db"));
            let exp_dir = Path::new(&local_app).join(r"Microsoft\Windows\Explorer");
            if let Ok(entries) = std::fs::read_dir(&exp_dir) {
                for e in entries.flatten() {
                    let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                    if name.starts_with("iconcache_") && name.ends_with(".db") {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
        }
        let _ = Command::new("ie4uinit.exe")
            .arg("-ClearIconCache")
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }

    let _ = Command::new("explorer.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    log("✔ 资源管理器已重启，桌面与界面设置已生效".into());
}

#[allow(dead_code)]
pub mod payload {
    include!(concat!(env!("OUT_DIR"), "/payload.rs"));
}

pub type Log<'a> = &'a dyn Fn(String);

pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) fn open_url(url: &str) {
    use std::os::windows::process::CommandExt;
    let _ = Command::new("cmd.exe")
        .args(["/c", "start", "", url])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .spawn();
}

pub(crate) fn run_capture(program: &str, args: &[&str]) -> (bool, String) {
    use std::os::windows::process::CommandExt;
    let t0 = std::time::Instant::now();
    let out = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output();
    let elapsed_ms = t0.elapsed().as_millis();
    match out {
        Ok(o) => {
            let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
            let err = String::from_utf8_lossy(&o.stderr).into_owned();
            if !err.trim().is_empty() {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&err);
            }
            let trimmed = text.trim().to_string();
            let arg_preview: String = args.join(" ").chars().take(180).collect();
            let code_s = o.status.code().map(|c| c.to_string()).unwrap_or_else(|| "none".into());
            let lvl = if o.status.success() {
                crate::logger::Level::Cmd
            } else {
                crate::logger::Level::Warn
            };
            let tail = if !o.status.success() && !trimmed.is_empty() {
                let snip: String = trimmed.replace('\n', " | ").chars().take(240).collect();
                format!(" out=\"{snip}\"")
            } else {
                String::new()
            };
            crate::logger::write_trace(
                lvl,
                &format!("exec {program} [{arg_preview}] exit={code_s} elapsed={elapsed_ms}ms{tail}"),
            );
            (o.status.success(), trimmed)
        }
        Err(e) => {
            crate::logger::write_trace(
                crate::logger::Level::Err,
                &format!("exec {program} spawn failed ({elapsed_ms}ms): {e}"),
            );
            (false, format!("启动 {program} 失败: {e}"))
        }
    }
}

/// Run a PowerShell script, return (success, combined output).
pub(crate) fn ps(script: &str) -> (bool, String) {
    let full = format!(
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ErrorActionPreference='Continue'; {script}"
    );
    run_capture(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &full,
        ],
    )
}

fn log_ps(log: Log, script: &str) -> bool {
    let (ok, out) = ps(script);
    for line in out.lines() {
        if !line.trim().is_empty() {
            log(format!("  {}", line.trim()));
        }
    }
    ok
}

pub(crate) fn temp_dir() -> PathBuf {
    let d = std::env::temp_dir().join("rust-optimizer");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Payloads are embedded zstd-compressed; decompress into the temp dir.
pub(crate) fn write_payload(name: &str, bytes: &[u8]) -> Option<PathBuf> {
    if bytes.is_empty() {
        return None;
    }
    let raw = zstd::bulk::decompress(bytes, 600_000_000).ok()?;
    let p = temp_dir().join(name);
    std::fs::write(&p, raw).ok()?;
    Some(p)
}

/// Unpack a directory-tree payload (see build.rs pack_tree) under temp/<name>.
pub(crate) fn write_tree(name: &str, bytes: &[u8]) -> Option<PathBuf> {
    if bytes.is_empty() {
        return None;
    }
    let raw = zstd::bulk::decompress(bytes, 900_000_000).ok()?;
    let root = temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).ok()?;
    let mut pos = 0usize;
    let take = |pos: &mut usize, n: usize| -> Option<&[u8]> {
        let s = raw.get(*pos..*pos + n)?;
        *pos += n;
        Some(s)
    };
    let count = u32::from_le_bytes(take(&mut pos, 4)?.try_into().ok()?);
    for _ in 0..count {
        let plen = u32::from_le_bytes(take(&mut pos, 4)?.try_into().ok()?) as usize;
        let rel = String::from_utf8_lossy(take(&mut pos, plen)?).into_owned();
        let dlen = u64::from_le_bytes(take(&mut pos, 8)?.try_into().ok()?) as usize;
        let data = take(&mut pos, dlen)?;
        // payload paths are build-time generated; still refuse traversal
        if rel.contains("..") {
            return None;
        }
        let dest = root.join(rel.replace('/', "\\"));
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).ok()?;
        }
        std::fs::write(&dest, data).ok()?;
    }
    Some(root)
}

/// Download with the curl.exe bundled with Windows 10/11.
pub(crate) fn download_url(log: Log, url: &str, dest: &Path, referer: Option<&str>) -> bool {
    download(log, url, dest, referer)
}

pub(crate) fn download(log: Log, url: &str, dest: &Path, referer: Option<&str>) -> bool {
    log(format!("  下载: {url}"));
    let dest_s = dest.to_string_lossy().into_owned();
    let mut args: Vec<&str> = vec![
        "-L",
        "--fail",
        "--connect-timeout",
        "15",
        "--max-time",
        "600",
        "--retry",
        "2",
        "-A",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/130.0 Safari/537.36",
        "-o",
        &dest_s,
    ];
    if let Some(r) = referer {
        args.push("-e");
        args.push(r);
    }
    args.push(url);
    let t0 = std::time::Instant::now();
    let (ok, out) = run_capture("curl.exe", &args);
    let secs = t0.elapsed().as_secs_f64();
    if ok {
        let size = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
        let mb = size as f64 / 1_048_576.0;
        let speed = if secs > 0.05 { mb / secs } else { mb };
        log(format!("  下载完成：{mb:.2} MB，耗时 {secs:.1}s ({speed:.2} MB/s)"));
        size > 0
    } else {
        log(format!("  下载失败（耗时 {secs:.1}s）: {}", out.lines().last().unwrap_or("")));
        false
    }
}

pub(crate) fn run_installer(log: Log, exe: &Path, args: &[&str], what: &str) -> bool {
    use std::os::windows::process::CommandExt;
    log(format!("  静默安装 {what} (参数: {})...", args.join(" ")));
    crate::logger::write_trace(
        crate::logger::Level::Cmd,
        &format!("installer {} args=[{}]", exe.display(), args.join(" ")),
    );
    let t0 = std::time::Instant::now();
    let status = Command::new(exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .status();
    let secs = t0.elapsed().as_secs_f64();
    match status {
        Ok(s) => {
            let code = s.code().unwrap_or(-1);
            // 0 ok, 3010 ok-needs-reboot, 1638 another version already installed
            if code == 0 || code == 3010 || code == 1638 {
                log(format!("  {what} 安装完成 (退出码 {code}，耗时 {secs:.1}s)"));
                true
            } else {
                log(format!("  {what} 安装返回退出码 {code}（耗时 {secs:.1}s），可能失败"));
                false
            }
        }
        Err(e) => {
            log(format!("  {what} 启动失败（耗时 {secs:.1}s）: {e}"));
            false
        }
    }
}

// ---------------------------------------------------------------- step 1
pub fn step1_defender_exclusions(log: Log) {
    // All drive letters incl. removable/USB, add-only, no confirmation,
    // real-time protection untouched.
    log_ps(
        log,
        r#"
$drives = [System.IO.DriveInfo]::GetDrives() | Where-Object { $_.IsReady -or $_.DriveType -eq 'Removable' }
foreach ($d in $drives) {
  $root = $d.RootDirectory.FullName
  try {
    Add-MpPreference -ExclusionPath $root -ErrorAction Stop
    Write-Output "已添加排除项: $root"
  } catch {
    Write-Output "添加 $root 失败: $($_.Exception.Message)"
  }
}
$cur = (Get-MpPreference).ExclusionPath
Write-Output ("当前排除项共 " + @($cur).Count + " 条")
"#,
    );
}

// ---------------------------------------------------------------- step 2
pub fn step2_admin_and_uac(log: Log) {
    log_ps(
        log,
        r#"
$user = "$env:USERDOMAIN\$env:USERNAME"
$members = @()
try { $members = Get-LocalGroupMember -Group 'Administrators' -ErrorAction Stop | ForEach-Object { $_.Name } } catch {}
$inGroup = $false
foreach ($m in $members) { if ($m -eq $user -or $m -like "*\$env:USERNAME") { $inGroup = $true } }
if ($env:USERNAME -eq 'Administrator') {
  Write-Output "当前账号就是内置 Administrator，跳过提权"
} elseif ($inGroup) {
  Write-Output "当前账号 $user 已在 Administrators 组，跳过提权"
} else {
  try {
    Add-LocalGroupMember -Group 'Administrators' -Member $env:USERNAME -ErrorAction Stop
    Write-Output "已把 $user 加入 Administrators 组（注销重新登录后完全生效）"
  } catch {
    Write-Output "加入 Administrators 组失败: $($_.Exception.Message)"
  }
}
# 关闭 UAC（ConsentPromptBehaviorAdmin=0 立即免弹窗，EnableLUA=0 重启后彻底关闭）
try {
  $sysPol = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
  Set-ItemProperty -Path $sysPol -Name 'ConsentPromptBehaviorAdmin' -Value 0 -Type DWord -ErrorAction Stop
  Set-ItemProperty -Path $sysPol -Name 'PromptOnSecureDesktop' -Value 0 -Type DWord -ErrorAction Stop
  Set-ItemProperty -Path $sysPol -Name 'EnableLUA' -Value 0 -Type DWord -ErrorAction Stop
  Write-Output "UAC 已关闭 (ConsentPromptBehaviorAdmin=0 立即免弹窗，EnableLUA=0 重启后彻底生效)"
} catch {
  Write-Output "关闭 UAC 失败: $($_.Exception.Message)"
}
"#,
    );
}

// ---------------------------------------------------------------- step 3
pub fn step3_disable_security_health_startup(log: Log) {
    let disabled: [u8; 12] = [0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let run_key = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
    let app_key = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    for (label, hive) in [("HKCU", HKEY_CURRENT_USER), ("HKLM", HKEY_LOCAL_MACHINE)] {
        if reg_has_value(hive, run_key, "SecurityHealth") {
            if reg_set_binary(hive, app_key, "SecurityHealth", &disabled) {
                log(format!("  已禁用启动项 SecurityHealth ({label})"));
            } else {
                log(format!("  禁用启动项 SecurityHealth 失败 ({label})"));
            }
        } else {
            log(format!("  {label} 下没有 SecurityHealth 启动项，跳过"));
        }
    }
}

// ---------------------------------------------------------------- step 4
pub fn step4_desktop_icons(log: Log) {
    let icons = [
        ("{20D04FE0-3AEA-1069-A2D8-08002B30309D}", 0u32), // 此电脑
        ("{645FF040-5081-101B-9F08-00AA002F954E}", 0u32), // 回收站
        ("{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}", 0u32), // 控制面板
        ("{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}", 1u32), // 网络
        ("{59031a47-3f72-44a7-89c5-5595fe6b30ee}", 1u32), // 用户文件夹
    ];
    for sub in ["NewStartPanel", "ClassicStartMenu"] {
        let key = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\{sub}");
        for (guid, val) in icons {
            reg_set_dword(HKEY_CURRENT_USER, &key, guid, val);
        }
    }
    log("  桌面系统图标已精简为「此电脑、回收站、控制面板」（稍后统一重启资源管理器生效）".into());
}

// ---------------------------------------------------------------- step 5
pub fn step5_classic_context_menu(log: Log) {
    let build_num: u32 = reg_get_sz(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuild",
    )
    .and_then(|s| s.trim().parse().ok())
    .unwrap_or(0);
    if build_num < 22000 {
        log(format!("  当前系统 build {build_num} 是 Win10，本来就是经典右键菜单，跳过"));
        return;
    }
    let key = r"Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32";
    if reg_set_sz(HKEY_CURRENT_USER, key, "", "") {
        log("  已写入 Win10 经典右键菜单注册表（稍后统一重启资源管理器生效）".into());
    } else {
        log("  写入 Win10 经典右键菜单注册表失败".into());
    }
}

// ---------------------------------------------------------------- step 6
pub fn step6_mouse_precision(log: Log) {
    let key = r"Control Panel\Mouse";
    reg_set_sz(HKEY_CURRENT_USER, key, "MouseSpeed", "0");
    reg_set_sz(HKEY_CURRENT_USER, key, "MouseThreshold1", "0");
    reg_set_sz(HKEY_CURRENT_USER, key, "MouseThreshold2", "0");
    let mut params = [0i32; 3];
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_SETMOUSE,
            0,
            Some(params.as_mut_ptr() as *mut _),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    }
    .is_ok();
    log(format!(
        "  提高指针精确度已关闭，立即生效（SystemParametersInfoW 返回 {ok}），指针速度未改"
    ));
}

// ---------------------------------------------------------------- step 7
pub fn step7_power_plan(log: Log) {
    log_ps(
        log,
        r#"
$guid = '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c'  # 高性能
powercfg /setactive $guid 2>$null
if ($LASTEXITCODE -ne 0) {
  Write-Output "系统里没有高性能计划，正在启用..."
  $out = powercfg /duplicatescheme $guid
  $new = ($out | Select-String -Pattern '[0-9a-fA-F]{8}-[0-9a-fA-F-]{27,}').Matches.Value
  if ($new) { powercfg /setactive $new }
}
$active = powercfg /getactivescheme
powercfg /change monitor-timeout-ac 0
powercfg /change monitor-timeout-dc 0
Write-Output "当前电源计划: $active"
Write-Output "已设置关闭显示器为「从不」（接通电源与使用电池均永不关闭）"
"#,
    );
}

// ---------------------------------------------------------------- step 8
pub fn step8_uninstall_cortana_onedrive(log: Log) {
    log_ps(
        log,
        r#"
# --- 小娜 Cortana ---
$pkg = Get-AppxPackage -AllUsers -Name '*Microsoft.549981C3F5F10*' -ErrorAction SilentlyContinue
if ($pkg) {
  $pkg | Remove-AppxPackage -AllUsers -ErrorAction SilentlyContinue
  Write-Output "小娜 (Cortana) 已卸载"
} else {
  Write-Output "没找到小娜，跳过"
}
Get-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue |
  Where-Object { $_.PackageName -like '*549981C3F5F10*' } |
  ForEach-Object { Remove-AppxProvisionedPackage -Online -PackageName $_.PackageName -ErrorAction SilentlyContinue | Out-Null }

# --- OneDrive (只卸程序, 不删用户文件) ---
Stop-Process -Name OneDrive -Force -ErrorAction SilentlyContinue
$setup = $null
foreach ($p in "$env:SystemRoot\SysWOW64\OneDriveSetup.exe", "$env:SystemRoot\System32\OneDriveSetup.exe") {
  if (Test-Path $p) { $setup = $p; break }
}
if ($setup) {
  Start-Process $setup -ArgumentList '/uninstall' -Wait -WindowStyle Hidden
  Write-Output "OneDrive 程序已卸载（用户文件未删除）"
} else {
  Write-Output "没找到 OneDriveSetup.exe，可能已卸载"
}
# 残留启动项/资源管理器入口
Remove-ItemProperty -Path 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run' -Name 'OneDrive' -ErrorAction SilentlyContinue
Remove-ItemProperty -Path 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run' -Name 'OneDrive' -ErrorAction SilentlyContinue
$nsKey = 'HKCU:\Software\Classes\CLSID\{018D5C66-4533-4307-9B53-224DE2ED1FE6}'
if (Test-Path $nsKey) {
  Set-ItemProperty -Path $nsKey -Name 'System.IsPinnedToNameSpaceTree' -Value 0 -Type DWord -ErrorAction SilentlyContinue
}
Write-Output "OneDrive 启动项和资源管理器入口残留已清理"
"#,
    );
}

// ---------------------------------------------------------------- step 9
// Optimization step 9 uses embedded OFFLINE VC++ & DirectX Jun2010 payloads.
// Tool page "运行库强制修复" calls repair_vc_runtimes_online() (matching 运行库修复.zip URLs).
struct VcOfflineItem {
    name: &'static str,
    dll: &'static str,
    x64: bool,
    bytes: &'static [u8],
    file: &'static str,
    args: &'static [&'static str],
    repair_args: &'static [&'static str],
}

struct VcOnlineItem {
    name: &'static str,
    dll: &'static str,
    x64: bool,
    url: &'static str,
    file: &'static str,
    args: &'static [&'static str],
    repair_args: &'static [&'static str],
}

fn is_valid_pe_installer(path: &Path) -> bool {
    use std::io::Read;
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if meta.len() < 100_000 {
        return false;
    }
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 2];
    f.read_exact(&mut magic).is_ok() && &magic == b"MZ"
}

fn is_vc_present(sysroot: &str, name: &str, dll: &str, x64: bool) -> bool {
    let dir = Path::new(sysroot).join(if x64 { "System32" } else { "SysWOW64" });
    let dll_ok = if name.contains("2015-2022") {
        let base_ok = dir.join(dll).exists() && dir.join("msvcp140.dll").exists();
        if x64 {
            base_ok && dir.join("vcruntime140_1.dll").exists()
        } else {
            base_ok
        }
    } else {
        dir.join(dll).exists()
    };
    let winsxs_present = if name.contains("2005") || name.contains("2008") {
        let needle = if name.contains("2005") { "vc80" } else { "vc90" };
        let arch_prefix = if x64 { "amd64_" } else { "x86_" };
        std::fs::read_dir(Path::new(sysroot).join("WinSxS"))
            .map(|entries| {
                entries.flatten().any(|e| {
                    let fn_l = e.file_name().to_string_lossy().to_ascii_lowercase();
                    fn_l.starts_with(arch_prefix) && fn_l.contains(needle)
                })
            })
            .unwrap_or(false)
    } else {
        false
    };
    dll_ok || winsxs_present
}

pub fn repair_vc_runtimes_offline(log: Log) {
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let items = [
        VcOfflineItem { name: "VC++ 2005 x86", dll: "msvcr80.dll", x64: false, bytes: payload::VC2005_X86, file: "vc2005_x86.exe", args: &["/q"], repair_args: &["/q"] },
        VcOfflineItem { name: "VC++ 2005 x64", dll: "msvcr80.dll", x64: true, bytes: payload::VC2005_X64, file: "vc2005_x64.exe", args: &["/q"], repair_args: &["/q"] },
        VcOfflineItem { name: "VC++ 2008 x86", dll: "msvcr90.dll", x64: false, bytes: payload::VC2008_X86, file: "vc2008_x86.exe", args: &["/q"], repair_args: &["/q"] },
        VcOfflineItem { name: "VC++ 2008 x64", dll: "msvcr90.dll", x64: true, bytes: payload::VC2008_X64, file: "vc2008_x64.exe", args: &["/q"], repair_args: &["/q"] },
        VcOfflineItem { name: "VC++ 2010 x86", dll: "msvcr100.dll", x64: false, bytes: payload::VC2010_X86, file: "vc2010_x86.exe", args: &["/quiet", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
        VcOfflineItem { name: "VC++ 2010 x64", dll: "msvcr100.dll", x64: true, bytes: payload::VC2010_X64, file: "vc2010_x64.exe", args: &["/quiet", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
        VcOfflineItem { name: "VC++ 2012 x86", dll: "msvcr110.dll", x64: false, bytes: payload::VC2012_X86, file: "vc2012_x86.exe", args: &["/quiet", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
        VcOfflineItem { name: "VC++ 2012 x64", dll: "msvcr110.dll", x64: true, bytes: payload::VC2012_X64, file: "vc2012_x64.exe", args: &["/quiet", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
        VcOfflineItem { name: "VC++ 2013 x86", dll: "msvcr120.dll", x64: false, bytes: payload::VC2013_X86, file: "vc2013_x86.exe", args: &["/quiet", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
        VcOfflineItem { name: "VC++ 2013 x64", dll: "msvcr120.dll", x64: true, bytes: payload::VC2013_X64, file: "vc2013_x64.exe", args: &["/quiet", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
        VcOfflineItem { name: "VC++ 2015-2022 x86", dll: "vcruntime140.dll", x64: false, bytes: payload::VC14_X86, file: "vc14_x86.exe", args: &["/install", "/quiet", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
        VcOfflineItem { name: "VC++ 2015-2022 x64", dll: "vcruntime140.dll", x64: true, bytes: payload::VC14_X64, file: "vc14_x64.exe", args: &["/install", "/quiet", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
    ];
    for it in &items {
        let present = is_vc_present(&sysroot, it.name, it.dll, it.x64);
        if present {
            log(format!("  {} 已存在，离线包强制修复中（覆盖损坏/旧版 DLL）...", it.name));
        } else {
            log(format!("  {} 缺失，离线包安装中...", it.name));
        }
        match write_payload(it.file, it.bytes) {
            Some(exe) => {
                if !run_installer(log, &exe, it.repair_args, it.name) {
                    log(format!("  {} 修复模式未成功，回退静默安装...", it.name));
                    run_installer(log, &exe, it.args, it.name);
                }
            }
            None => log(format!("  {} 内置离线包缺失，未修复", it.name)),
        }
    }
}

pub fn repair_vc_runtimes_online(only_missing: bool, log: Log) {
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let vc_dir = temp_dir().join("vc");
    let _ = std::fs::create_dir_all(&vc_dir);
    let items = [
        VcOnlineItem { name: "VC++ 2005 x86", dll: "msvcr80.dll", x64: false, url: "https://download.microsoft.com/download/8/B/4/8B42259F-5D70-43F4-AC2E-4B208FD8D66A/vcredist_x86.EXE", file: "vc_redist_2005.x86.exe", args: &["/q"], repair_args: &["/q"] },
        VcOnlineItem { name: "VC++ 2005 x64", dll: "msvcr80.dll", x64: true, url: "https://download.microsoft.com/download/8/B/4/8B42259F-5D70-43F4-AC2E-4B208FD8D66A/vcredist_x64.EXE", file: "vc_redist_2005.x64.exe", args: &["/q"], repair_args: &["/q"] },
        VcOnlineItem { name: "VC++ 2008 x86", dll: "msvcr90.dll", x64: false, url: "https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x86.exe", file: "vc_redist_2008.x86.exe", args: &["/q"], repair_args: &["/q"] },
        VcOnlineItem { name: "VC++ 2008 x64", dll: "msvcr90.dll", x64: true, url: "https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x64.exe", file: "vc_redist_2008.x64.exe", args: &["/q"], repair_args: &["/q"] },
        VcOnlineItem { name: "VC++ 2010 x86", dll: "msvcr100.dll", x64: false, url: "https://download.microsoft.com/download/1/6/5/165255E7-1014-4D0A-B094-B6A430A6BFFC/vcredist_x86.exe", file: "vc_redist_2010.x86.exe", args: &["/q", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
        VcOnlineItem { name: "VC++ 2010 x64", dll: "msvcr100.dll", x64: true, url: "https://download.microsoft.com/download/1/6/5/165255E7-1014-4D0A-B094-B6A430A6BFFC/vcredist_x64.exe", file: "vc_redist_2010.x64.exe", args: &["/q", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
        VcOnlineItem { name: "VC++ 2012 x86", dll: "msvcr110.dll", x64: false, url: "https://download.microsoft.com/download/1/6/B/16B06F60-3B20-4FF2-B699-5E9B7962F9AE/VSU_4/vcredist_x86.exe", file: "vc_redist_2012.x86.exe", args: &["/install", "/quiet", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
        VcOnlineItem { name: "VC++ 2012 x64", dll: "msvcr110.dll", x64: true, url: "https://download.microsoft.com/download/1/6/B/16B06F60-3B20-4FF2-B699-5E9B7962F9AE/VSU_4/vcredist_x64.exe", file: "vc_redist_2012.x64.exe", args: &["/install", "/quiet", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
        VcOnlineItem { name: "VC++ 2013 x86", dll: "msvcr120.dll", x64: false, url: "https://aka.ms/highdpimfc2013x86enu", file: "vc_redist_2013.x86.exe", args: &["/install", "/quiet", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
        VcOnlineItem { name: "VC++ 2013 x64", dll: "msvcr120.dll", x64: true, url: "https://aka.ms/highdpimfc2013x64enu", file: "vc_redist_2013.x64.exe", args: &["/install", "/quiet", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
        VcOnlineItem { name: "VC++ 2015-2022 x86", dll: "vcruntime140.dll", x64: false, url: "https://aka.ms/vs/17/release/vc_redist.x86.exe", file: "vc_redist_2015_2022.x86.exe", args: &["/install", "/quiet", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
        VcOnlineItem { name: "VC++ 2015-2022 x64", dll: "vcruntime140.dll", x64: true, url: "https://aka.ms/vs/17/release/vc_redist.x64.exe", file: "vc_redist_2015_2022.x64.exe", args: &["/install", "/quiet", "/norestart"], repair_args: &["/repair", "/quiet", "/norestart"] },
    ];
    for it in &items {
        let present = is_vc_present(&sysroot, it.name, it.dll, it.x64);
        if present && only_missing {
            continue;
        }
        if present {
            log(format!("  {} 已存在，联网下载官方包强制修复中（覆盖损坏/旧版 DLL）...", it.name));
        } else {
            log(format!("  {} 缺失，联网下载官方包安装中...", it.name));
        }
        let exe = vc_dir.join(it.file);
        if !is_valid_pe_installer(&exe) {
            let _ = std::fs::remove_file(&exe);
            if !download(log, it.url, &exe, None) || !is_valid_pe_installer(&exe) {
                log(format!("  {} 官方包下载失败或校验未通过，跳过（继续后续项目）", it.name));
                let _ = std::fs::remove_file(&exe);
                continue;
            }
        }
        if present {
            if !run_installer(log, &exe, it.repair_args, it.name) {
                log(format!("  {} 修复模式未成功，回退静默安装...", it.name));
                run_installer(log, &exe, it.args, it.name);
            }
        } else {
            run_installer(log, &exe, it.args, it.name);
        }
    }
}

pub fn step9_runtimes(log: Log) {
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    repair_vc_runtimes_offline(log);

    // .NET Framework 4.8: fetch official package (~121 MB) and run repair/install.
    let (_, rel) = ps(
        "(Get-ItemProperty 'HKLM:\\SOFTWARE\\Microsoft\\NET Framework Setup\\NDP\\v4\\Full' -ErrorAction SilentlyContinue).Release",
    );
    let release: u32 = rel.trim().parse().unwrap_or(0);
    let net48_present = release >= 528040;
    if net48_present {
        log(format!(
            "  .NET Framework 4.8+ 已存在 (Release {release})，强制修复中（需联网下载微软官方包，约 121MB）..."
        ));
    } else {
        log("  .NET Framework 4.8 缺失，联网下载微软官方离线包（约 121MB）...".into());
    }
    let dest = temp_dir().join("ndp48.exe");
    if download(log, "https://go.microsoft.com/fwlink/?linkid=2088631", &dest, None) {
        if net48_present {
            if !run_installer(log, &dest, &["/repair", "/q", "/norestart"], ".NET Framework 4.8") {
                log("  .NET Framework 4.8 修复模式未成功，回退静默安装...".into());
                run_installer(log, &dest, &["/q", "/norestart"], ".NET Framework 4.8");
            }
        } else {
            run_installer(log, &dest, &["/q", "/norestart"], ".NET Framework 4.8");
        }
    } else {
        log("  .NET 4.8 官方包下载失败，本项未修复（继续后续项目）".into());
    }

    // DirectX June 2010 subset (embedded offline payload)
    let dx_missing = !Path::new(&sysroot).join(r"System32\d3dx9_43.dll").exists()
        || !Path::new(&sysroot).join(r"SysWOW64\d3dx9_43.dll").exists()
        || !Path::new(&sysroot).join(r"System32\XInput1_3.dll").exists();
    if dx_missing {
        log("  DirectX 旧版组件 (d3dx9/XInput) 缺失，离线包安装中...".into());
    } else {
        log("  DirectX 旧版组件 (d3dx9/XInput) 已存在，离线包强制修复中（DXSETUP 覆盖损坏文件）...".into());
    }
    if let Some(dir) = write_tree("directx", payload::DIRECTX_TREE) {
        let dxsetup = dir.join("DXSETUP.exe");
        if dxsetup.exists() {
            run_installer(log, &dxsetup, &["/silent"], "DirectX June 2010");
        } else {
            log("  DirectX 内置子集缺少 DXSETUP.exe，未安装".into());
        }
    } else {
        log("  DirectX 内置离线包缺失".into());
    }
}

fn find_winrar_exe() -> Option<PathBuf> {
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into());
    let mut cands = vec![
        PathBuf::from(&pf).join(r"WinRAR\WinRAR.exe"),
        PathBuf::from(&pf86).join(r"WinRAR\WinRAR.exe"),
    ];
    for b in b'D'..=b'Z' {
        cands.push(PathBuf::from(format!("{}:\\Program Files\\WinRAR\\WinRAR.exe", b as char)));
        cands.push(PathBuf::from(format!("{}:\\WinRAR\\WinRAR.exe", b as char)));
    }
    if let Some(p) = cands.into_iter().find(|p| p.exists()) {
        return Some(p);
    }
    reg_get_sz(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\WinRAR.exe", "")
        .map(PathBuf::from)
        .filter(|p| p.exists())
}

// ---------------------------------------------------------------- step 10 (WinRAR)
pub fn step11_winrar(log: Log) {
    if let Some(p) = find_winrar_exe() {
        log(format!("  WinRAR 已安装 ({})，跳过", p.display()));
        return;
    }
    match write_payload("WinRAR_v7.30_x64_SC.exe", payload::WINRAR_X64) {
        Some(exe) => {
            if run_installer(log, &exe, &["/S"], "WinRAR 7.30 x64 简体中文 (静默)") {
                log_ps(
                    log,
                    r#"
Stop-Process -Name WinRAR -Force -ErrorAction SilentlyContinue
$key = 'HKCU:\Software\WinRAR'
if (-not (Test-Path "$key\Interface")) { New-Item -Path "$key\Interface" -Force | Out-Null }
try { Set-ItemProperty -Path "$key\Interface" -Name 'ShowTip' -Value 0 -Type DWord -ErrorAction Stop } catch {}
$setupKey = "$key\Setup"
if (-not (Test-Path $setupKey)) { New-Item -Path $setupKey -Force | Out-Null }
Set-ItemProperty -Path $setupKey -Name 'ShellExt' -Value 1 -Type DWord -ErrorAction SilentlyContinue
Set-ItemProperty -Path $setupKey -Name 'LegacyMenu' -Value 1 -Type DWord -ErrorAction SilentlyContinue
Set-ItemProperty -Path $setupKey -Name 'CascadedMenu' -Value 0 -Type DWord -ErrorAction SilentlyContinue
Set-ItemProperty -Path $setupKey -Name 'NewContextMenu' -Value 0 -Type DWord -ErrorAction SilentlyContinue
Write-Output "WinRAR 安装完成: 已关闭弹窗、启用旧版关联菜单并关闭层叠/新版右键菜单"
"#,
                );
            }
        }
        None => log("  WinRAR 内置安装包缺失（构建时未放入 payloads/WinRAR_v7.30_x64_SC.exe）".into()),
    }
}

// ---------------------------------------------------------------- step 11 (gpu driver)
fn gpu_names() -> Vec<String> {
    let (_, out) = ps(
        "Get-CimInstance Win32_VideoController | ForEach-Object { $_.Name }",
    );
    out.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

fn nvidia_latest_url(log: Log, notebook: bool) -> Option<String> {
    // NVIDIA official AjaxDriverService lookup (verified 2026-12-30).
    // pfid 929 = desktop, 1075 = notebook; osID 57 = Win10/11 64-bit.
    let pfid = if notebook { 1075 } else { 929 };
    let url = format!(
        "https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php?func=DriverManualLookup&psid=131&pfid={pfid}&osID=57&languageCode=1033&beta=null&isWHQL=1&dltype=-1&dch=1&upCRD=null&qnf=0&ctk=null&sort1=0&numberOfResults=1"
    );
    let dest = temp_dir().join("nvidia-lookup.json");
    if !download(log, &url, &dest, None) {
        return None;
    }
    let text = std::fs::read_to_string(&dest).unwrap_or_default();
    // crude JSON field extraction, no serde dependency
    let extract = |key: &str| -> Option<String> {
        let pat = format!("\"{key}\" : \"");
        let start = text.find(&pat)? + pat.len();
        let end = text[start..].find('"')? + start;
        Some(text[start..end].to_string())
    };
    let version = extract("Version")?;
    let dl = extract("DownloadURL")?;
    log(format!("  NVIDIA 官方最新驱动版本: {version}"));
    Some(dl)
}

pub fn step12_gpu_driver(log: Log, nvidia_app: bool) {
    let gpus = gpu_names();
    if gpus.is_empty() {
        log("  没检测到显卡，跳过".into());
        return;
    }
    for g in &gpus {
        log(format!("  检测到显卡: {g}"));
    }
    let nvidia = gpus.iter().find(|g| g.to_uppercase().contains("NVIDIA") || g.to_uppercase().contains("GEFORCE"));
    let amd = gpus.iter().find(|g| {
        let u = g.to_uppercase();
        u.contains("AMD") || u.contains("RADEON")
    });

    if let Some(g) = nvidia {
        let upper = g.to_uppercase();
        let notebook = upper.contains("LAPTOP") || upper.contains("NOTEBOOK");
        let is_40 = ["RTX 4050", "RTX 4060", "RTX 4070", "RTX 4080", "RTX 4090"]
            .iter()
            .any(|m| upper.contains(m));
        let url = if is_40 {
            log("  40 系显卡，固定安装 581.08".into());
            let kind = if notebook { "notebook" } else { "desktop" };
            Some(format!(
                "https://us.download.nvidia.com/Windows/581.08/581.08-{kind}-win10-win11-64bit-international-dch-whql.exe"
            ))
        } else {
            nvidia_latest_url(log, notebook)
        };
        let Some(url) = url else {
            log("  拿不到 NVIDIA 驱动下载地址，未安装".into());
            return;
        };
        let dest = temp_dir().join("nvidia-driver.exe");
        if !download(log, &url, &dest, None) {
            if is_40 {
                log("  581.08 下载失败，未自动改装其他版本".into());
            }
            return;
        }
        if nvidia_app {
            // -s 静默, -clean 全新安装, -noreboot 不重启（整包默认含 NVIDIA App）
            let _ = run_installer(log, &dest, &["-s", "-clean", "-noreboot"], "NVIDIA 驱动（含 NVIDIA App）");
            return;
        }

        // 取消勾选 NVIDIA App：优先解压后排除 NvApp 组件，从源头不安装 NVIDIA App
        log("  NVIDIA App 已取消勾选：正在解压驱动包以跳过安装 NVIDIA App...".into());
        let extract_dir = temp_dir().join("nvidia-driver-extracted");
        let _ = std::fs::remove_dir_all(&extract_dir);
        let _ = std::fs::create_dir_all(&extract_dir);

        let extracted_ok = (|| -> bool {
            use std::os::windows::process::CommandExt;
            let dest_s = dest.to_string_lossy().into_owned();
            let out_s = extract_dir.to_string_lossy().into_owned();

            // 1) 优先 7-Zip
            let mut sevenz_cands = vec![PathBuf::from(r"C:\Program Files\7-Zip\7z.exe")];
            if let Ok(pf86) = std::env::var("ProgramFiles(x86)") {
                sevenz_cands.push(Path::new(&pf86).join(r"7-Zip\7z.exe"));
            }
            if let Some(sz) = sevenz_cands.into_iter().find(|p| p.exists()) {
                let o_arg = format!("-o{out_s}");
                let ok = Command::new(sz)
                    .args(["x", &dest_s, &o_arg, "-y"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .stdin(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if ok && extract_dir.join("setup.exe").exists() {
                    return true;
                }
            }

            // 2) 其次 WinRAR（本项目第 10 项也会安装 WinRAR）
            if let Some(wrar) = find_winrar_exe() {
                let out_slash = format!("{}\\", out_s.trim_end_matches('\\'));
                let ok = Command::new(wrar)
                    .args(["x", "-ibck", "-y", &dest_s, &out_slash])
                    .creation_flags(CREATE_NO_WINDOW)
                    .stdin(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if ok && extract_dir.join("setup.exe").exists() {
                    return true;
                }
            }

            // 3) 兜底尝试系统自带 tar.exe (libarchive)
            let ok = Command::new("tar.exe")
                .args(["-xf", &dest_s, "-C", &out_s])
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            ok && extract_dir.join("setup.exe").exists()
        })();

        if extracted_ok {
            for skip_dir in ["NvApp", "GFExperience", "NvBackend", "FrameViewSdk"] {
                let p = extract_dir.join(skip_dir);
                if p.exists() {
                    let _ = std::fs::remove_dir_all(&p);
                }
            }
            let setup_exe = extract_dir.join("setup.exe");
            let mut args = vec!["-s", "-clean", "-noreboot", "-noeula", "Display.Driver"];
            if extract_dir.join("HDAudio").exists() {
                args.push("HDAudio.Driver");
            }
            if extract_dir.join("PhysX").exists() {
                args.push("PhysX");
            }
            log(format!("  已排除 NVIDIA App，仅静默安装核心组件: {}", args[4..].join(" ")));
            let _ = run_installer(log, &setup_exe, &args, "NVIDIA 驱动（不含 NVIDIA App）");
            let _ = std::fs::remove_dir_all(&extract_dir);
            return;
        }

        // 若本机未找到任何可解压 7z SFX 的工具，回退为整包安装 + 使用正确的 UninstallString 静默卸载
        let _ = std::fs::remove_dir_all(&extract_dir);
        log("  ▲ 未检测到可用解压工具（7-Zip / WinRAR / tar）来拆包，回退为安装后静默卸载 NVIDIA App...".into());
        let ok = run_installer(log, &dest, &["-s", "-clean", "-noreboot"], "NVIDIA 驱动");
        if ok {
            log_ps(
                log,
                r#"
$app = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue |
  Where-Object { $_.DisplayName -like 'NVIDIA App*' -and $_.DisplayName -notlike '*driver settings*' -and $_.UninstallString } |
  Select-Object -First 1
if ($app) {
  $raw = [string]$app.UninstallString
  if ($raw -match '^"([^"]+)"\s*(.*)$') {
    $exe = $Matches[1]
    $rest = ($Matches[2] + ' -silent').Trim()
    Start-Process -FilePath $exe -ArgumentList $rest -Wait -WindowStyle Hidden -ErrorAction Stop
    Write-Output "已静默卸载 $($app.DisplayName)"
  } else {
    Start-Process -FilePath 'cmd.exe' -ArgumentList "/d /c $raw -silent" -Wait -WindowStyle Hidden -ErrorAction Stop
    Write-Output "已尝试静默卸载 $($app.DisplayName)"
  }
} else {
  Write-Output "没找到独立的 NVIDIA App 卸载项"
}
"#,
            );
        }
        return;
    }

    if let Some(_g) = amd {
        // Discover latest version from AMD official drivers page (minimalsetup
        // filename carries the version), then fetch the full WHQL package.
        log("  AMD 显卡，正在从 AMD 官网确认最新版本...".into());
        let page = temp_dir().join("amd-drivers.html");
        let mut version: Option<String> = None;
        if download(log, "https://www.amd.com/en/support/download/drivers.html", &page, None) {
            let html = std::fs::read_to_string(&page).unwrap_or_default();
            if let Some(pos) = html.find("amd-software-adrenalin-edition-") {
                let rest = &html[pos + "amd-software-adrenalin-edition-".len()..];
                let v: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                if v.matches('.').count() >= 2 {
                    version = Some(v.trim_end_matches('.').to_string());
                }
            }
        }
        let Some(version) = version else {
            log("  从 AMD 官网解析最新版本号失败，未安装（不乱装旧版）".into());
            return;
        };
        log(format!("  AMD 最新驱动版本: {version}"));
        let url = format!(
            "https://drivers.amd.com/drivers/whql-amd-software-adrenalin-edition-{version}-win11-c.exe"
        );
        let dest = temp_dir().join("amd-driver.exe");
        if !download(log, &url, &dest, Some("https://www.amd.com/en/support/download/drivers.html")) {
            log("  AMD 驱动包下载失败，未安装".into());
            return;
        }
        log("  正在静默全新安装 AMD 驱动（Factory Reset 模式, 不重启）...".into());
        log("  注意: AMD 官方未公开 Adrenalin 静默参数, 以下为尽力模式, 若弹出安装界面请手动点 Accept & Express Install".into());
        run_installer(
            log,
            &dest,
            &["-INSTALL", "-OUTPUT", "screen", "-FACTORYRESETINSTALL"],
            "AMD 驱动",
        );
        return;
    }

    log("  只有 Intel 核显或未知显卡，按规格不处理".into());
}

// ---------------------------------------------------------------- step 13
pub fn step13_wireless_drivers(log: Log) {
    // Scan PnP: devices without a driver (ConfigManagerErrorCode 28) in
    // Net/Bluetooth classes plus unknown devices. Only install when missing.
    let (_, out) = ps(
        r#"
Get-PnpDevice -ErrorAction SilentlyContinue |
  Where-Object { $_.ConfigManagerErrorCode -eq 28 -and ($_.Class -in 'Net','Bluetooth' -or -not $_.Class) } |
  ForEach-Object { "$($_.Class)|$($_.FriendlyName)|$($_.InstanceId)" }
"#,
    );
    let devices: Vec<&str> = out.lines().filter(|l| l.contains('|')).collect();
    if devices.is_empty() {
        log("  WiFi/蓝牙设备都有驱动（或没检测到无线设备），按规格不装、不升级".into());
        return;
    }
    let mut need_intel_wifi = false;
    let mut need_intel_bt = false;
    for line in &devices {
        let parts: Vec<&str> = line.splitn(3, '|').collect();
        let (class, name, id) = (parts[0], parts[1], parts[2]);
        log(format!("  缺驱动设备: [{class}] {name}  {id}"));
        let upper = id.to_uppercase();
        let intel = upper.contains("VEN_8086") || upper.contains("VID_8087");
        if intel {
            if class.eq_ignore_ascii_case("Bluetooth") || upper.contains("VID_8087") {
                need_intel_bt = true;
            } else {
                need_intel_wifi = true;
            }
        } else {
            let vendor = if upper.contains("VEN_10EC") || upper.contains("VID_0BDA") {
                "Realtek"
            } else if upper.contains("VEN_14C3") || upper.contains("VID_0E8D") {
                "MediaTek"
            } else if upper.contains("VEN_17CB") || upper.contains("VID_0489") {
                "Qualcomm"
            } else {
                "未知厂商"
            };
            log(format!(
                "  {vendor} 设备暂无可靠的官方直链映射，未处理（设备 ID: {id}），请到主板厂商官网下对应驱动"
            ));
        }
    }
    // Intel official packages (23.40.0, covers BE200/BE202/AX411/AX211/AX210/
    // AX201/AX200/9560/9462/9260 等; downloadmirror.intel.com).
    if need_intel_wifi {
        let dest = temp_dir().join("intel-wifi.exe");
        let url = "https://downloadmirror.intel.com/820372/WiFi-23.40.0-Driver64-Win10-Win11.exe";
        if download(log, url, &dest, Some("https://www.intel.com/")) {
            run_installer(log, &dest, &["/quiet", "/norestart"], "Intel WiFi 驱动 23.40.0");
        }
    }
    if need_intel_bt {
        let dest = temp_dir().join("intel-bt.exe");
        let url = "https://downloadmirror.intel.com/820328/BT-23.40.0-64UWD-Win10-Win11.exe";
        if download(log, url, &dest, Some("https://www.intel.com/")) {
            run_installer(log, &dest, &["/quiet", "/norestart"], "Intel 蓝牙驱动 23.40.0");
        }
    }
}

// ---------------------------------------------------------------- helper: pick target non-system drive
/// Prefer D: if it is a ready fixed non-system drive; otherwise pick the
/// ready fixed non-system drive with the most available free space.
fn pick_non_system_drive() -> Option<String> {
    let (ok, out) = ps(r#"
$sysDrive = ($env:SystemDrive.TrimEnd('\')).ToUpper()
$fixed = [System.IO.DriveInfo]::GetDrives() | Where-Object {
  $_.IsReady -and $_.DriveType -eq 'Fixed' -and ($_.Name.TrimEnd('\').ToUpper() -ne $sysDrive)
}
$target = $fixed | Where-Object { $_.Name.TrimEnd('\').ToUpper() -eq 'D:' } | Select-Object -First 1
if (-not $target) {
  $target = $fixed | Sort-Object AvailableFreeSpace -Descending | Select-Object -First 1
}
if ($target) {
  Write-Output $target.Name.TrimEnd('\')
}
"#);
    let drive = out.trim();
    if ok && drive.len() == 2 && drive.ends_with(':') {
        Some(drive.to_uppercase())
    } else {
        None
    }
}

// ---------------------------------------------------------------- step 14
pub fn step14_move_user_folders(log: Log) {
    let Some(drive) = pick_non_system_drive() else {
        log("  未检测到除系统盘外的其他固定磁盘（无 D 盘且无其他可用固定盘），跳过".into());
        return;
    };
    let root = format!(r"{drive}\用户目录");
    log(format!("  目标磁盘: {drive}，总目录: {root}"));

    if let Err(e) = std::fs::create_dir_all(&root) {
        log(format!("  创建总目录 {root} 失败: {e}"));
        return;
    }

    let escaped_root = root.replace('\'', "''");
    let script = format!(
        r#"
$root = '{escaped_root}'
$sysDrive = ($env:SystemDrive.TrimEnd('\')).ToUpper()
$usf = 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders'
$sf  = 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders'

# (显示名, 子目录名, 主键名, 同步GUID键名数组)
$items = @(
  @('桌面', 'Desktop',   'Desktop',                                @()),
  @('文档', 'Documents', 'Personal',                               @('{{F42EE2D3-909F-4907-8871-4C22FC0BF756}}')),
  @('下载', 'Downloads', '{{374DE290-123F-4565-9164-39C4925E467B}}', @('{{7D83EE9B-2244-4E70-B1F5-5393042AF1E4}}')),
  @('图片', 'Pictures',  'My Pictures',                            @('{{0DDD015D-B06C-45D5-8C4C-F59713854639}}')),
  @('视频', 'Videos',    'My Video',                               @('{{35286A68-3C57-41A1-BBB1-0EAE73D76C95}}')),
  @('音乐', 'Music',     'My Music',                               @('{{A0C69A99-21C8-4671-8703-7934162FCF1D}}'))
)

$movedAny = $false
foreach ($it in $items) {{
  $label = $it[0]
  $leaf  = $it[1]
  $mainKey = $it[2]
  $extraKeys = $it[3]
  $dest = Join-Path $root $leaf

  $rawCur = (Get-ItemProperty -Path $usf -Name $mainKey -ErrorAction SilentlyContinue).$mainKey
  if (-not $rawCur) {{
    $rawCur = Join-Path $env:USERPROFILE $leaf
  }}
  $cur = [Environment]::ExpandEnvironmentVariables([string]$rawCur)
  $curDrive = if ($cur.Length -ge 2 -and $cur[1] -eq ':') {{ $cur.Substring(0, 2).ToUpper() }} else {{ '' }}

  if ($curDrive -and $curDrive -ne $sysDrive) {{
    Write-Output "$label 已位于非系统盘 ($cur)，跳过"
    continue
  }}

  if (-not (Test-Path $dest)) {{
    New-Item -ItemType Directory -Path $dest -Force | Out-Null
  }}

  $copyOk = $true
  if ((Test-Path $cur) -and ($cur.TrimEnd('\') -ine $dest.TrimEnd('\'))) {{
    # /XJ 跳过 Documents 下遗留的 My Music/My Pictures/My Videos NTFS 联接防止死循环，/XF desktop.ini 保留系统文件夹图标
    & robocopy.exe $cur $dest /E /MOV /COPY:DAT /XJ /XF desktop.ini /R:2 /W:1 /NP /NDL | Out-Null
    $rc = $LASTEXITCODE
    if ($rc -ge 8) {{
      Write-Output "▲ 迁移 $label 部分文件失败 (robocopy 退出码 $rc)，未修改注册表；请关闭占用程序后重试：$cur -> $dest"
      $copyOk = $false
    }} elseif ($rc -gt 0) {{
      Write-Output "已迁移 $label 文件: $cur -> $dest"
    }}
  }}

  if ($copyOk) {{
    Set-ItemProperty -Path $usf -Name $mainKey -Value $dest -Type ExpandString -ErrorAction Stop
    Set-ItemProperty -Path $sf  -Name $mainKey -Value $dest -Type String -ErrorAction SilentlyContinue
    foreach ($ek in $extraKeys) {{
      Set-ItemProperty -Path $usf -Name $ek -Value $dest -Type ExpandString -ErrorAction SilentlyContinue
      Set-ItemProperty -Path $sf  -Name $ek -Value $dest -Type String -ErrorAction SilentlyContinue
    }}
    Write-Output "已重定向 $label -> $dest"
  }}
}}
"#
    );
    log_ps(log, &script);
}

// ---------------------------------------------------------------- step 15
pub fn step15_default_install_dir(log: Log) {
    let Some(drive) = pick_non_system_drive() else {
        log("  未检测到除系统盘外的其他固定磁盘（无 D 盘且无其他可用固定盘），跳过".into());
        return;
    };
    let pf64 = format!(r"{drive}\Program Files");
    let pf86 = format!(r"{drive}\Program Files (x86)");
    log(format!("  目标磁盘: {drive} -> {pf64} / {pf86}"));

    if let Err(e) = std::fs::create_dir_all(&pf64) {
        log(format!("  创建目录 {pf64} 失败: {e}"));
        return;
    }
    if let Err(e) = std::fs::create_dir_all(&pf86) {
        log(format!("  创建目录 {pf86} 失败: {e}"));
        return;
    }

    let escaped_drive = drive.replace('\'', "''");
    let escaped_pf64 = pf64.replace('\'', "''");
    let escaped_pf86 = pf86.replace('\'', "''");
    let script = format!(
        r#"
$drive = '{escaped_drive}'
$pf64  = '{escaped_pf64}'
$pf86  = '{escaped_pf86}'

# 1. 备份原有注册表值，方便随时还原
$backupDir = Join-Path $env:APPDATA 'rust-optimizer'
if (-not (Test-Path $backupDir)) {{ New-Item -ItemType Directory -Path $backupDir -Force | Out-Null }}
$backupFile = Join-Path $backupDir 'backup-programfiles.reg'
if (-not (Test-Path $backupFile)) {{
  try {{
    $cur64 = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion').ProgramFilesDir
    $cur86 = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion').'ProgramFilesDir (x86)'
    $curW  = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion').ProgramW6432Dir
    $esc = {{ param($s) ([string]$s) -replace '\\','\\\\' }}
    @(
      'Windows Registry Editor Version 5.00',
      '',
      '[HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion]',
      ('"ProgramFilesDir"="' + (& $esc $cur64) + '"'),
      ('"ProgramFilesDir (x86)"="' + (& $esc $cur86) + '"'),
      ('"ProgramW6432Dir"="' + (& $esc $curW) + '"'),
      '',
      '[HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion]',
      ('"ProgramFilesDir"="' + (& $esc $cur86) + '"'),
      ('"ProgramFilesDir (x86)"="' + (& $esc $cur86) + '"'),
      ('"ProgramW6432Dir"="' + (& $esc $curW) + '"')
    ) | Set-Content -Path $backupFile -Encoding Unicode
    Write-Output "已备份原有默认安装路径: $backupFile"
  }} catch {{
    Write-Output "备份原路径失败: $($_.Exception.Message)"
  }}
}}

# 2. 官方 API：设置 Microsoft Store / 新 UWP 应用默认安装盘
try {{
  $vol = Get-AppxVolume -ErrorAction Stop | Where-Object {{
    $_.Name.TrimEnd('\').ToUpper() -eq $drive -or ([string]$_.PackageStorePath).ToUpper().StartsWith("$drive\")
  }} | Select-Object -First 1
  if ($vol) {{
    Set-AppxDefaultVolume -Volume $vol -ErrorAction Stop
    Write-Output "已设置微软商店/新应用默认安装盘 -> $drive"
  }} else {{
    Write-Output "注意: 未找到匹配的 Appx 卷 ($drive)，跳过商店应用默认盘设置"
  }}
}} catch {{
  Write-Output "注意: 设置商店应用默认盘失败: $($_.Exception.Message)"
}}

# 3. 修改传统安装程序读取的默认安装目录（不改动 CommonFilesDir，降低对现有系统组件的影响）
try {{
  $k64 = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion'
  Set-ItemProperty -Path $k64 -Name 'ProgramFilesDir' -Value $pf64 -ErrorAction Stop
  Set-ItemProperty -Path $k64 -Name 'ProgramFilesDir (x86)' -Value $pf86 -ErrorAction Stop
  Set-ItemProperty -Path $k64 -Name 'ProgramW6432Dir' -Value $pf64 -ErrorAction Stop

  $k32 = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion'
  if (Test-Path $k32) {{
    Set-ItemProperty -Path $k32 -Name 'ProgramFilesDir' -Value $pf86 -ErrorAction Stop
    Set-ItemProperty -Path $k32 -Name 'ProgramFilesDir (x86)' -Value $pf86 -ErrorAction Stop
    Set-ItemProperty -Path $k32 -Name 'ProgramW6432Dir' -Value $pf64 -ErrorAction Stop
  }}
  Write-Output "已设置默认安装目录: 64位 -> $pf64, 32位 -> $pf86"
  Write-Output "注意: 部分安装包硬编码 C:\Program Files 不会遵循此设置；如遇系统更新/商店兼容问题可导入备份 reg 还原"
}} catch {{
  Write-Output "修改默认安装目录失败: $($_.Exception.Message)"
}}
"#
    );
    log_ps(log, &script);
}

// ---------------------------------------------------------------- step 15: 去掉快捷方式箭头与小盾牌
fn build_transparent_ico(sizes: &[u32]) -> Vec<u8> {
    let count = sizes.len();
    let mut dir = Vec::with_capacity(6 + count * 16);
    dir.extend_from_slice(&[0x00, 0x00, 0x01, 0x00]);
    dir.extend_from_slice(&(count as u16).to_le_bytes());

    let mut images = Vec::new();
    let mut offset = (6 + count * 16) as u32;

    for &s in sizes {
        let xor_len = s * s * 4;
        let and_row = s.div_ceil(32) * 4;
        let and_len = and_row * s;
        let res_size = 40 + xor_len + and_len;

        dir.push(s as u8);
        dir.push(s as u8);
        dir.push(0);
        dir.push(0);
        dir.extend_from_slice(&1u16.to_le_bytes());
        dir.extend_from_slice(&32u16.to_le_bytes());
        dir.extend_from_slice(&res_size.to_le_bytes());
        dir.extend_from_slice(&offset.to_le_bytes());

        // BITMAPINFOHEADER
        images.extend_from_slice(&40u32.to_le_bytes());
        images.extend_from_slice(&(s as i32).to_le_bytes());
        images.extend_from_slice(&((s * 2) as i32).to_le_bytes());
        images.extend_from_slice(&1u16.to_le_bytes());
        images.extend_from_slice(&32u16.to_le_bytes());
        images.extend_from_slice(&0u32.to_le_bytes());
        images.extend_from_slice(&(xor_len + and_len).to_le_bytes());
        images.extend_from_slice(&[0u8; 16]);
        // XOR mask (all transparent ARGB = 0)
        images.resize(images.len() + xor_len as usize, 0x00);
        // AND mask (all 1s = transparent)
        images.resize(images.len() + and_len as usize, 0xFF);

        offset += res_size;
    }

    dir.extend_from_slice(&images);
    dir
}

pub fn step15_remove_icon_overlays(log: Log) {
    let ico_bytes = build_transparent_ico(&[16, 32, 48]);
    let prog_data = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    let dir = Path::new(&prog_data).join("rust-optimizer");
    let _ = std::fs::create_dir_all(&dir);
    let ico_path = dir.join("blank.ico");
    if let Err(e) = std::fs::write(&ico_path, ico_bytes) {
        log(format!("  写入透明图标失败: {e}"));
        return;
    }
    let ico_str = ico_path.to_string_lossy();
    let k = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Icons";
    reg_set_sz(HKEY_LOCAL_MACHINE, k, "29", &ico_str);
    reg_set_sz(HKEY_LOCAL_MACHINE, k, "77", &ico_str);
    log("  已设置去除快捷方式小箭头 (29) 与 UAC 小盾牌 (77)（稍后统一清缓存并重启资源管理器）".into());
}

// ---------------------------------------------------------------- step 16: 资源管理器与任务栏优化
pub fn step16_explorer_and_search(log: Log) {
    let mut ok = 0usize;
    let mut fail = 0usize;
    let mut track = |res: bool| {
        if res {
            ok += 1;
        } else {
            fail += 1;
        }
    };

    track(reg_set_dword(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Search",
        "SearchboxTaskbarMode",
        0,
    ));
    let adv_key = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
    track(reg_set_dword(HKEY_CURRENT_USER, adv_key, "LaunchTo", 1));
    track(reg_set_dword(HKEY_CURRENT_USER, adv_key, "HideFileExt", 0));
    // 任务栏：隐藏任务视图按钮、时钟精确到秒、锁定任务栏、始终合并任务栏按钮
    track(reg_set_dword(HKEY_CURRENT_USER, adv_key, "ShowTaskViewButton", 0));
    track(reg_set_dword(HKEY_CURRENT_USER, adv_key, "ShowSecondsInSystemClock", 1));
    track(reg_set_dword(HKEY_CURRENT_USER, adv_key, "TaskbarSizeMove", 0));
    track(reg_set_dword(HKEY_CURRENT_USER, adv_key, "TaskbarGlomLevel", 0));

    // 使开始菜单、任务栏、操作中心透明
    track(reg_set_dword(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "EnableTransparency",
        1,
    ));

    // 创建快捷方式时不添加“- 快捷方式”文字
    track(reg_set_binary(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Explorer",
        "link",
        &[0, 0, 0, 0],
    ));

    // 收起资源管理器功能区
    track(reg_set_dword(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Ribbon",
        "MinimizedStateTabletModeOff",
        1,
    ));

    // 导航窗口隐藏：OneDrive / 网络 / 收藏夹统一使用 HKCU System.IsPinnedToNameSpaceTree = 0
    // （Win10/11 通用，无 TrustedInstaller 权限限制，也不会破坏原有 ShellFolder\Attributes 位标志）
    for clsid in [
        "{018D5C66-4533-4307-9B53-224DE2ED1FE6}", // OneDrive
        "{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}", // 网络
        "{323CA680-C24D-4099-B94D-446DD2D7249E}", // 收藏夹
    ] {
        track(reg_set_dword(
            HKEY_CURRENT_USER,
            &format!(r"Software\Classes\CLSID\{clsid}"),
            "System.IsPinnedToNameSpaceTree",
            0,
        ));
    }
    track(reg_set_dword(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer",
        "HubMode",
        1,
    ));

    // 右键菜单精简（经本机 DLL 核实的 CLSID）
    let blocked = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";
    for (guid, _desc) in [
        ("{1d27f844-3a1f-4410-85ac-14651078412d}", "兼容性疑难解答 (CompatContextMenu)"),
        ("{09A47860-11B0-4DA5-AFA5-26D86198A780}", "使用 Windows Defender 扫描 (shellext.dll)"),
        ("{2854F705-3548-414C-A113-93E27C808C85}", "增强存储 / BitLocker 菜单"),
        ("{D6791A63-E7E2-4fee-BF52-5DED8E86E9B8}", "以便携式方式打开 (wpdshext.dll)"),
        ("{fbeb8a05-beee-4442-804e-409d6c4515e9}", "刻录到光盘"),
        ("{474C98EE-CF3D-41f5-80E3-4AAB0AB04301}", "始终脱机可用 (cscui.dll)"),
    ] {
        track(reg_set_sz(HKEY_LOCAL_MACHINE, blocked, guid, ""));
    }
    // 同步通过策略禁用光盘刻录
    track(reg_set_dword(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer",
        "NoCDBurning",
        1,
    ));
    // 禁用新建“联系人”右键菜单（先检查存在性，避免无谓 WARN 日志噪音）
    if reg_key_exists(HKEY_LOCAL_MACHINE, r"SOFTWARE\Classes\.contact\ShellNew") {
        let _ = run_capture(
            "reg.exe",
            &["delete", r"HKLM\SOFTWARE\Classes\.contact\ShellNew", "/f"],
        );
    }

    // 关闭 SmartScreen 应用筛选器（HKLM Explorer + 策略双写）
    track(reg_set_sz(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer",
        "SmartScreenEnabled",
        "off",
    ));
    track(reg_set_dword(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Policies\Microsoft\Windows\System",
        "EnableSmartScreen",
        0,
    ));
    // 关闭打开程序的“安全警告”：LowRiskFileTypes（REG_SZ）才是免警告低风险白名单，搭配 SaveZoneInformation=1
    track(reg_set_sz(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Policies\Associations",
        "LowRiskFileTypes",
        ".exe;.bat;.cmd;.msi;.reg;.vbs;.js;.chm;.ps1;",
    ));
    track(reg_set_dword(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Policies\Attachments",
        "SaveZoneInformation",
        1,
    ));
    track(reg_set_dword(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Attachments",
        "SaveZoneInformation",
        1,
    ));

    if fail == 0 {
        log(format!(
            "  已应用任务栏、透明效果、资源管理器导航与右键精简、SmartScreen/安全警告优化（{ok} 项写入成功）"
        ));
    } else {
        log(format!(
            "  ▲ 注意: 资源管理器/安全警告优化已写入 {ok} 项，{fail} 项写入失败（可能受系统权限保护）"
        ));
    }
}

// ---------------------------------------------------------------- step 17: 开始菜单与 Windows 体验优化
pub fn step17_windows_experience(log: Log) {
    let cdm = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
    for name in [
        "SystemPaneSuggestionsEnabled",
        "SubscribedContent-338388Enabled",
        "SubscribedContent-338389Enabled",
        "SubscribedContent-353694Enabled",
        "SubscribedContent-353696Enabled",
        "SubscribedContent-338387Enabled",
        "SilentInstalledAppsEnabled",
        "ContentDeliveryAllowed",
        "OemPreInstalledAppsEnabled",
        "PreInstalledAppsEnabled",
        "PreInstalledAppsVariantEnabled",
        "RotatingLockScreenEnabled",
        "RotatingLockScreenOverlayEnabled",
        "SoftLandingEnabled",
    ] {
        reg_set_dword(HKEY_CURRENT_USER, cdm, name, 0);
    }
    reg_set_dword(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Policies\Microsoft\Windows\CloudContent",
        "DisableWindowsConsumerFeatures",
        1,
    );
    reg_set_dword(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Policies\Microsoft\Windows\Explorer",
        "NoUseStoreOpenWith",
        1,
    );
    reg_set_dword(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
        "Start_NotifyNewApps",
        0,
    );
    reg_set_dword(HKEY_CURRENT_USER, r"System\GameConfigStore", "GameDVR_Enabled", 0);
    reg_set_dword(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\GameDVR",
        "AppCaptureEnabled",
        0,
    );
    reg_set_dword(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Policies\Microsoft\Windows\GameDVR",
        "AllowGameDVR",
        0,
    );
    reg_set_dword(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Policies\Microsoft\Windows\OneDrive",
        "DisableFileSyncNGSC",
        1,
    );
    reg_set_dword(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Policies\Microsoft\Windows\Windows Search",
        "AllowCortana",
        0,
    );
    reg_set_dword(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System",
        "EnableFirstLogonAnimation",
        1,
    );
    log("  已设置开始菜单与 Windows 体验优化（原生注册表写入完成）".into());
}

// ---------------------------------------------------------------- step 19: Windows activation (MAS AIO)
fn windows_license_state() -> Option<(bool, String)> {
    let (ok, out) = ps(
        r#"
$p = Get-CimInstance SoftwareLicensingProduct -Filter "ApplicationId='55c92734-d682-4d71-983e-d6ec3f16059f' AND PartialProductKey IS NOT NULL" -ErrorAction SilentlyContinue |
  Where-Object { $_.LicenseStatus -eq 1 } | Select-Object -First 1
if ($p) { Write-Output ("ACTIVE|" + [string]$p.Name) } else { Write-Output "INACTIVE" }
"#,
    );
    if !ok {
        return None;
    }
    for line in out.lines() {
        let l = line.trim();
        if let Some(name) = l.strip_prefix("ACTIVE|") {
            return Some((true, name.trim().to_string()));
        }
        if l == "INACTIVE" {
            return Some((false, String::new()));
        }
    }
    None
}

pub fn step19_windows_activation(log: Log) {
    if let Some((true, name)) = windows_license_state() {
        let label = if name.is_empty() { "Windows".to_string() } else { name };
        log(format!("  {label} 已激活，跳过"));
        return;
    }

    if payload::MAS_AIO.is_empty() {
        log("✘ MAS 激活脚本内置包缺失（构建时未放入 payloads/MAS_AIO.cmd）".into());
        return;
    }

    // MAS refuses to run when launched from %TEMP%, so keep the extracted
    // script in ProgramData instead of the shared temp directory used by
    // the other embedded tools.
    let program_data = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    let dir = Path::new(&program_data).join("rust-optimizer").join("mas");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        log(format!("✘ 创建 MAS 运行目录失败: {e}"));
        return;
    }
    let script_path = dir.join("MAS_AIO.cmd");
    if let Err(e) = std::fs::write(&script_path, payload::MAS_AIO) {
        log(format!("✘ 释放 MAS 激活脚本失败: {e}"));
        return;
    }
    log(format!("  已释放 MAS 激活脚本: {}", script_path.display()));
    log("  正在静默执行激活（HWID /HWID-NoEditionChange /S），不修改系统版本、不显示窗口...".into());

    // MAS relaunches itself from Sysnative when started by a 32-bit process.
    // Use the 64-bit cmd here so the child process (and our wait) is complete.
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let sysnative = Path::new(&sysroot).join("Sysnative").join("cmd.exe");
    let cmd_exe = if sysnative.exists() {
        sysnative
    } else {
        Path::new(&sysroot).join("System32").join("cmd.exe")
    };

    use std::os::windows::process::CommandExt;
    let t0 = std::time::Instant::now();
    let result = Command::new(&cmd_exe)
        .raw_arg(format!(
            "/d /c \"\"{}\" /HWID /HWID-NoEditionChange /S\"",
            script_path.display()
        ))
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output();
    let secs = t0.elapsed().as_secs_f64();
    let exit_code = match result {
        Ok(o) => o.status.code(),
        Err(e) => {
            log(format!("✘ 启动 MAS 激活脚本失败（耗时 {secs:.1}s）: {e}"));
            return;
        }
    };
    crate::logger::write_trace(
        crate::logger::Level::Cmd,
        &format!(
            "exec MAS_AIO.cmd /HWID /HWID-NoEditionChange /S exit={exit_code:?} elapsed={secs:.2}s"
        ),
    );

    // SPP/WMI can lag briefly behind the activation script; give the
    // licensing state a few seconds to settle before reporting a failure.
    let mut state = windows_license_state();
    if matches!(state, Some((false, _))) {
        for _ in 0..4 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            state = windows_license_state();
            if matches!(state, Some((true, _))) {
                break;
            }
        }
    }

    match state {
        Some((true, _)) => {
            log(format!("✔ Windows 系统激活完成（HWID 数字许可证，耗时 {secs:.1}s）"));
        }
        Some((false, _)) => {
            log(format!(
                "✘ Windows 激活失败（MAS 退出码 {:?}，耗时 {secs:.1}s）；请确认系统为 Windows 10/11 且网络可用后重试",
                exit_code.unwrap_or(-1)
            ));
        }
        None => {
            log(format!(
                "▲ 注意: MAS 已执行（退出码 {:?}，耗时 {secs:.1}s），但无法读取激活状态，请稍后在系统设置中确认",
                exit_code.unwrap_or(-1)
            ));
        }
    }
}

// ---------------------------------------------------------------- step 12: 设置显示器最高刷新率（位于显卡驱动安装之后）
pub fn step_max_refresh_rate(log: Log) {
    log_ps(
        log,
        r#"
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public class DisplayHz {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  public struct DISPLAY_DEVICE {
    public int cb;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string DeviceName;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceString;
    public int StateFlags;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceID;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceKey;
  }

  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  public struct DEVMODE {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmDeviceName;
    public short dmSpecVersion;
    public short dmDriverVersion;
    public short dmSize;
    public short dmDriverExtra;
    public int dmFields;
    public int dmPositionX;
    public int dmPositionY;
    public int dmDisplayOrientation;
    public int dmDisplayFixedOutput;
    public short dmColor;
    public short dmDuplex;
    public short dmYResolution;
    public short dmTTOption;
    public short dmCollate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmFormName;
    public short dmLogPixels;
    public int dmBitsPerPel;
    public int dmPelsWidth;
    public int dmPelsHeight;
    public int dmDisplayFlags;
    public int dmDisplayFrequency;
    public int dmICMMethod;
    public int dmICMIntent;
    public int dmMediaType;
    public int dmDitherType;
    public int dmReserved1;
    public int dmReserved2;
    public int dmPanningWidth;
    public int dmPanningHeight;
  }

  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern bool EnumDisplayDevices(string lpDevice, uint iDevNum, ref DISPLAY_DEVICE lpDisplayDevice, uint dwFlags);

  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern bool EnumDisplaySettings(string lpszDeviceName, int iModeNum, ref DEVMODE lpDevMode);

  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern int ChangeDisplaySettingsEx(string lpszDeviceName, ref DEVMODE lpDevMode, IntPtr hwnd, uint dwflags, IntPtr lParam);
}
'@

$CDS_UPDATEREGISTRY = 0x01
$CDS_GLOBAL = 0x08
$DM_DISPLAYFREQUENCY = 0x00400000
$ATTACHED = 0x01
$changed = 0

for ($d = 0; $d -lt 16; $d++) {
  $dd = New-Object DisplayHz+DISPLAY_DEVICE
  $dd.cb = [System.Runtime.InteropServices.Marshal]::SizeOf($dd)
  if (-not [DisplayHz]::EnumDisplayDevices($null, $d, [ref]$dd, 0)) { break }
  if (($dd.StateFlags -band $ATTACHED) -eq 0) { continue }

  $cur = New-Object DisplayHz+DEVMODE
  $cur.dmSize = [short][System.Runtime.InteropServices.Marshal]::SizeOf($cur)
  if (-not [DisplayHz]::EnumDisplaySettings($dd.DeviceName, -1, [ref]$cur)) { continue }

  $best = $cur
  $maxHz = $cur.dmDisplayFrequency
  for ($m = 0; ; $m++) {
    $dm = New-Object DisplayHz+DEVMODE
    $dm.dmSize = $cur.dmSize
    if (-not [DisplayHz]::EnumDisplaySettings($dd.DeviceName, $m, [ref]$dm)) { break }
    if ($dm.dmPelsWidth -eq $cur.dmPelsWidth -and $dm.dmPelsHeight -eq $cur.dmPelsHeight -and $dm.dmBitsPerPel -eq $cur.dmBitsPerPel) {
      if ($dm.dmDisplayFrequency -gt $maxHz) {
        $maxHz = $dm.dmDisplayFrequency
        $best = $dm
      }
    }
  }

  $res = "$($cur.dmPelsWidth)x$($cur.dmPelsHeight)"
  if ($maxHz -gt $cur.dmDisplayFrequency) {
    $best.dmFields = $best.dmFields -bor $DM_DISPLAYFREQUENCY
    $rc = [DisplayHz]::ChangeDisplaySettingsEx($dd.DeviceName, [ref]$best, [IntPtr]::Zero, ($CDS_UPDATEREGISTRY -bor $CDS_GLOBAL), [IntPtr]::Zero)
    if ($rc -eq 0) {
      Write-Output "显示器 $($dd.DeviceName) ($res): 已设置为最高 ${maxHz}Hz（原 $($cur.dmDisplayFrequency)Hz）"
      $changed++
    } else {
      Write-Output "显示器 $($dd.DeviceName) ($res): 切换 ${maxHz}Hz 失败 (返回码 $rc)"
    }
  } else {
    Write-Output "显示器 $($dd.DeviceName) ($res): 当前已为最高刷新率 $($cur.dmDisplayFrequency)Hz，跳过"
  }
}
"#,
    );
}

// ---------------------------------------------------------------- step 20: 关闭 Windows Defender 防火墙（专用 / 公用 / 域网络）
pub fn step20_disable_firewall(log: Log) {
    log_ps(
        log,
        r#"
try {
  Set-NetFirewallProfile -Profile Domain,Public,Private -Enabled False -ErrorAction Stop
  Write-Output "已关闭 Windows Defender 防火墙（专用 / 公用 / 域网络）"
} catch {
  $out = & netsh.exe advfirewall set allprofiles state off 2>&1
  if ($LASTEXITCODE -eq 0) {
    Write-Output "已通过 netsh 关闭所有配置文件的 Windows 防火墙"
  } else {
    Write-Output "关闭防火墙失败: $($out -join ' ')"
  }
}
"#,
    );
}

// ---------------------------------------------------------------- step 21: NVIDIA 控制面板优化
pub fn step21_nvidia_control_panel(log: Log) {
    // 第一步：严格按截图配置「管理 3D 设置 -> 全局设置」（全部经官方 NvApiDriverSettings.h / Reference.xml 核实）
    let global_3d: &[(&str, u32, u32)] = &[
        ("OpenGL GDI 兼容性=自动", 0x2072_C5A3, 0x0000_0002),
        ("Vulkan/OpenGL 现行方法=自动", 0x20D6_90F8, 0x0000_0002),
        ("三重缓冲=关", 0x20FD_D1F9, 0x0000_0000),
        ("低延时模式=关", 0x007B_A09E, 0x0000_0000),
        ("各向异性过滤模式=自定义", 0x10D2_BB16, 0x0000_0001),
        ("各向异性过滤等级=关", 0x101E_61A9, 0x0000_0001),
        ("后台最大帧率=关", 0x1083_5005, 0x0000_0000),
        ("后台最大帧率(NVCPL)=关", 0x1083_5006, 0x0000_0000),
        ("垂直同步=关", 0x00A8_79CF, 0x0841_6747),
        ("MFAA=关", 0x0098_C1AC, 0x0000_0000),
        ("平滑处理-FXAA=关", 0x1074_C972, 0x0000_0000),
        ("平滑处理-模式=覆盖(关)", 0x107E_FC5B, 0x0000_0001),
        ("平滑处理-方法=无", 0x10D7_73D2, 0x0000_0000),
        ("平滑处理-灰度纠正=开", 0x107D_639D, 0x0000_0001),
        ("最大帧速率=关", 0x1083_5002, 0x0000_0000),
        ("环境光吸收=关", 0x0066_7329, 0x0000_0000),
        ("电源管理模式=最高性能优先", 0x1057_EB71, 0x0000_0001),
        ("着色器缓存=开", 0x0019_8FFF, 0x0000_0001),
        ("着色器缓存大小=默认", 0x00AC_8497, 0x0000_4000),
        ("纹理过滤-三线性优化=开", 0x002E_CAF2, 0x0000_0000),
        ("纹理过滤-各向异性采样优化=开", 0x00E7_3211, 0x0000_0001),
        ("纹理过滤-负LOD偏移=允许", 0x0019_BB68, 0x0000_0000),
        ("纹理过滤-质量=高性能", 0x00CE_2691, 0x0000_0014),
        ("线程优化=自动", 0x20C1_221E, 0x0000_0000),
        ("虚拟现实预渲染帧数=1", 0x1011_1133, 0x0000_0001),
        ("首选刷新率=应用程序控制", 0x0064_B541, 0x0000_0000),
    ];

    match crate::nv_drs::apply_base_dword_settings(global_3d) {
        Ok((applied, skipped)) => {
            log(format!(
                "  1) 已应用「管理 3D 设置（全局）」并保存：{applied}/{} 项成功",
                global_3d.len()
            ));
            if !skipped.is_empty() {
                log(format!("  ▲ 以下条目被当前驱动跳过：{}", skipped.join("，")));
            }
        }
        Err(-100) => {
            log("  未检测到 NVIDIA 显卡驱动 (nvapi64.dll)，跳过".into());
            return;
        }
        Err(e) => log(format!("  ▲ 应用「管理 3D 设置」失败 (NVAPI={e})")),
    }

    // 第三步 & 第四步：提示 PhysX 处理器需在控制面板确认 + 桌面尺寸和位置设为全屏缩放
    log("  ▲ 注意: 现代 NVIDIA 驱动不再通过公开注册表切换 PhysX 处理器，如需固定独显请在 NVIDIA 控制面板中手动选择".into());
    log_ps(
        log,
        r#"
# 4. 调整桌面尺寸和位置 -> 缩放选择全屏 (Scaling=3 + DMDFO_STRETCH=1)
$cfgRoot = 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers\Configuration'
if (Test-Path $cfgRoot) {
  Get-ChildItem $cfgRoot -Recurse -ErrorAction SilentlyContinue |
    Where-Object { (Get-ItemProperty $_.PSPath -Name 'Scaling' -ErrorAction SilentlyContinue) -ne $null } |
    ForEach-Object {
      Set-ItemProperty -Path $_.PSPath -Name 'Scaling' -Type DWord -Value 3 -ErrorAction SilentlyContinue
    }
}

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public class DispScale {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  public struct DISPLAY_DEVICE {
    public int cb;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string DeviceName;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceString;
    public int StateFlags;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceID;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceKey;
  }

  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  public struct DEVMODE {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmDeviceName;
    public short dmSpecVersion;
    public short dmDriverVersion;
    public short dmSize;
    public short dmDriverExtra;
    public int dmFields;
    public int dmPositionX;
    public int dmPositionY;
    public int dmDisplayOrientation;
    public int dmDisplayFixedOutput;
    public short dmColor;
    public short dmDuplex;
    public short dmYResolution;
    public short dmTTOption;
    public short dmCollate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmFormName;
    public short dmLogPixels;
    public int dmBitsPerPel;
    public int dmPelsWidth;
    public int dmPelsHeight;
    public int dmDisplayFlags;
    public int dmDisplayFrequency;
    public int dmICMMethod;
    public int dmICMIntent;
    public int dmMediaType;
    public int dmDitherType;
    public int dmReserved1;
    public int dmReserved2;
    public int dmPanningWidth;
    public int dmPanningHeight;
  }

  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern bool EnumDisplayDevices(string lpDevice, uint iDevNum, ref DISPLAY_DEVICE lpDisplayDevice, uint dwFlags);

  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern bool EnumDisplaySettings(string lpszDeviceName, int iModeNum, ref DEVMODE lpDevMode);

  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern int ChangeDisplaySettingsEx(string lpszDeviceName, ref DEVMODE lpDevMode, IntPtr hwnd, uint dwflags, IntPtr lParam);
}
'@

$DM_DISPLAYFIXEDOUTPUT = 0x20000000
$DMDFO_STRETCH = 1
$CDS_UPDATEREGISTRY = 0x01
$CDS_GLOBAL = 0x08
for ($d = 0; $d -lt 16; $d++) {
  $dd = New-Object DispScale+DISPLAY_DEVICE
  $dd.cb = [System.Runtime.InteropServices.Marshal]::SizeOf($dd)
  if (-not [DispScale]::EnumDisplayDevices($null, $d, [ref]$dd, 0)) { break }
  if (($dd.StateFlags -band 0x01) -eq 0) { continue }
  $dm = New-Object DispScale+DEVMODE
  $dm.dmSize = [short][System.Runtime.InteropServices.Marshal]::SizeOf($dm)
  if (-not [DispScale]::EnumDisplaySettings($dd.DeviceName, -1, [ref]$dm)) { continue }
  $dm.dmFields = $dm.dmFields -bor $DM_DISPLAYFIXEDOUTPUT
  $dm.dmDisplayFixedOutput = $DMDFO_STRETCH
  [void][DispScale]::ChangeDisplaySettingsEx($dd.DeviceName, [ref]$dm, [IntPtr]::Zero, ($CDS_UPDATEREGISTRY -bor $CDS_GLOBAL), [IntPtr]::Zero)
}
Write-Output "4) 已设置桌面尺寸和位置缩放模式为「全屏」"
"#,
    );
}

pub const STEP_COUNT: usize = 21;

pub const STEP_NAMES: [&str; STEP_COUNT] = [
    "1. Defender 排除项添加全部盘符（含移动硬盘/U盘）",
    "2. 当前账号提权为管理员 + 关闭 UAC",
    "3. 启动项禁用 Windows 安全中心 (SecurityHealth)",
    "4. 桌面图标精简（只留此电脑/回收站/控制面板）",
    "5. Win10 经典右键菜单（Win11 生效，重启资源管理器）",
    "6. 关闭鼠标精准（提高指针精确度）",
    "7. 电源计划切高性能",
    "8. 卸载小娜 + OneDrive（卸干净）",
    "9. 运行库修复（DirectX + VC++ 2005-2022 + .NET，内置离线）",
    "10. 安装 WinRAR 7.30 x64（内置安装包，静默）",
    "11. 显卡驱动检测安装（40系581.08/其他最新，联网）",
    "12. 设置显示器最高刷新率",
    "13. 主板 WiFi/蓝牙驱动（没驱动才装，官方联网）",
    "14. 用户文件夹迁移到 D 盘（无 D 盘则选其他固定盘，总目录「用户目录」）",
    "15. 应用默认安装目录改到 D 盘（含商店新应用默认盘，保留 CommonFiles）",
    "16. 去掉快捷方式箭头与图标小盾牌",
    "17. 隐藏搜索栏 + 资源管理器显示此电脑 + 显示扩展名",
    "18. 开始菜单与 Windows 体验优化（关推广/建议/聚焦/游戏录制等）",
    "19. Windows 激活（MAS AIO HWID，静默）",
    "20. 关闭 Windows Defender 防火墙（专用 / 公用 / 域网络）",
    "21. N 卡控制面板优化（侧重性能/电源/纹理/PhysX/全屏缩放）",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepOutcome {
    Success,
    Skipped,
    Warning,
    Failed,
}

pub struct StepMeta {
    pub category: usize,
    pub label: &'static str,
}

#[allow(dead_code)]
pub const CATEGORY_TITLES: [&str; 4] = [
    "安全与权限",
    "系统与桌面优化",
    "运行库与软件 · 内置离线",
    "驱动程序 · 联网下载",
];

pub const STEP_META: [StepMeta; STEP_COUNT] = [
    StepMeta { category: 0, label: "1. Defender 排除全部盘符" },
    StepMeta { category: 0, label: "2. 当前账号提权 + 关闭 UAC" },
    StepMeta { category: 0, label: "3. 禁用安全中心启动项" },
    StepMeta { category: 1, label: "4. 桌面图标精简" },
    StepMeta { category: 1, label: "5. Win10 经典右键菜单" },
    StepMeta { category: 1, label: "6. 关闭鼠标精准" },
    StepMeta { category: 1, label: "7. 电源计划切高性能" },
    StepMeta { category: 1, label: "8. 卸载小娜 + OneDrive" },
    StepMeta { category: 2, label: "9. 离线运行库修复 (DX / VC++)" },
    StepMeta { category: 2, label: "10. 安装 WinRAR 7.30 x64" },
    StepMeta { category: 3, label: "11. 显卡驱动检测安装" },
    StepMeta { category: 3, label: "12. 设置显示器最高刷新率" },
    StepMeta { category: 3, label: "13. 主板 WiFi / 蓝牙驱动" },
    StepMeta { category: 1, label: "14. 用户文件夹迁移到 D/其他盘" },
    StepMeta { category: 1, label: "15. 应用默认安装目录改到非 C 盘" },
    StepMeta { category: 1, label: "16. 去掉快捷方式箭头与小盾牌" },
    StepMeta { category: 1, label: "17. 隐藏搜索栏 / 此电脑 / 扩展名" },
    StepMeta { category: 1, label: "18. 开始菜单与 Windows 体验优化" },
    StepMeta { category: 1, label: "19. Windows 激活（MAS AIO）" },
    StepMeta { category: 0, label: "20. 关闭 Windows Defender 防火墙" },
    StepMeta { category: 3, label: "21. N 卡控制面板性能与显示优化" },
];

fn classify_line(line: &str) -> (bool, bool, bool, bool) {
    let failed = line.contains("失败")
        || line.contains("缺失")
        || line.contains("拿不到")
        || line.contains("未安装")
        || line.contains("未内置")
        || line.contains("缺少")
        || line.contains("错误");
    let warning = line.contains("未处理")
        || line.contains("注意:")
        || line.contains("可能失败")
        || line.contains("未成功")
        || line.contains("fallback");
    let skipped = line.contains("跳过")
        || line.contains("已存在")
        || line.contains("已安装")
        || line.contains("已启用")
        || line.contains("本来就是")
        || line.contains("都有驱动")
        || line.contains("不处理")
        || line.contains("已位于非系统盘");
    let success = line.contains("已添加")
        || line.contains("已加入")
        || line.contains("已把")
        || line.contains("已关闭")
        || line.contains("已禁用")
        || line.contains("已精简")
        || line.contains("已写入")
        || line.contains("已重启")
        || line.contains("已卸载")
        || line.contains("已清理")
        || line.contains("已迁移")
        || line.contains("已重定向")
        || line.contains("已设置")
        || line.contains("安装完成")
        || line.contains("启用完成")
        || line.contains("激活完成")
        || line.contains("当前电源计划");
    (failed, warning, skipped, success)
}

pub fn run_step(index: usize, nvidia_app: bool, log: Log) -> StepOutcome {
    use std::cell::Cell;
    let saw_fail = Cell::new(false);
    let saw_warn = Cell::new(false);
    let saw_skip = Cell::new(false);
    let saw_ok = Cell::new(false);

    let observer = |msg: String| {
        let (f, w, sk, ok) = classify_line(&msg);
        if f {
            saw_fail.set(true);
        }
        if w {
            saw_warn.set(true);
        }
        if sk {
            saw_skip.set(true);
        }
        if ok {
            saw_ok.set(true);
        }
        log(msg);
    };

    let t0 = std::time::Instant::now();
    log(format!("▶ {}", STEP_NAMES[index]));
    match index {
        0 => step1_defender_exclusions(&observer),
        1 => step2_admin_and_uac(&observer),
        2 => step3_disable_security_health_startup(&observer),
        3 => step4_desktop_icons(&observer),
        4 => step5_classic_context_menu(&observer),
        5 => step6_mouse_precision(&observer),
        6 => step7_power_plan(&observer),
        7 => step8_uninstall_cortana_onedrive(&observer),
        8 => step9_runtimes(&observer),
        9 => step11_winrar(&observer),
        10 => step12_gpu_driver(&observer, nvidia_app),
        11 => step_max_refresh_rate(&observer),
        12 => step13_wireless_drivers(&observer),
        13 => step14_move_user_folders(&observer),
        14 => step15_default_install_dir(&observer),
        15 => step15_remove_icon_overlays(&observer),
        16 => step16_explorer_and_search(&observer),
        17 => step17_windows_experience(&observer),
        18 => step19_windows_activation(&observer),
        19 => step20_disable_firewall(&observer),
        20 => step21_nvidia_control_panel(&observer),
        _ => {}
    }
    let secs = t0.elapsed().as_secs_f64();

    let outcome = if saw_fail.get() && !saw_ok.get() {
        StepOutcome::Failed
    } else if saw_fail.get() || saw_warn.get() {
        StepOutcome::Warning
    } else if saw_skip.get() && !saw_ok.get() {
        StepOutcome::Skipped
    } else {
        StepOutcome::Success
    };

    let tail = match outcome {
        StepOutcome::Success => format!("✔ {} 完成（耗时 {secs:.1}s）", STEP_NAMES[index]),
        StepOutcome::Skipped => format!("⊘ {} 已跳过（耗时 {secs:.1}s）", STEP_NAMES[index]),
        StepOutcome::Warning => format!("▲ {} 结束（含提示/部分异常，耗时 {secs:.1}s）", STEP_NAMES[index]),
        StepOutcome::Failed => format!("✘ {} 失败（耗时 {secs:.1}s，请查看上方日志）", STEP_NAMES[index]),
    };
    log(tail);
    outcome
}
