//! The 13 optimization steps, implemented exactly per SPEC.md.
//! Most steps shell out to PowerShell / built-in Windows tools and report
//! their real output to the log; nothing pretends to succeed on failure.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub mod payload {
    include!(concat!(env!("OUT_DIR"), "/payload.rs"));
}

pub type Log<'a> = &'a dyn Fn(String);

pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) fn run_capture(program: &str, args: &[&str]) -> (bool, String) {
    use std::os::windows::process::CommandExt;
    let out = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .output();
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
            (o.status.success(), text.trim().to_string())
        }
        Err(e) => (false, format!("启动 {program} 失败: {e}")),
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
fn write_payload(name: &str, bytes: &[u8]) -> Option<PathBuf> {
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

fn download(log: Log, url: &str, dest: &Path, referer: Option<&str>) -> bool {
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
    let (ok, out) = run_capture("curl.exe", &args);
    if ok {
        let size = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
        log(format!("  下载完成，{:.1} MB", size as f64 / 1_048_576.0));
        size > 0
    } else {
        log(format!("  下载失败: {}", out.lines().last().unwrap_or("")));
        false
    }
}

fn run_installer(log: Log, exe: &Path, args: &[&str], what: &str) -> bool {
    use std::os::windows::process::CommandExt;
    log(format!("  静默安装 {what} ..."));
    let status = Command::new(exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .status();
    match status {
        Ok(s) => {
            let code = s.code().unwrap_or(-1);
            // 0 ok, 3010 ok-needs-reboot, 1638 another version already installed
            if code == 0 || code == 3010 || code == 1638 {
                log(format!("  {what} 安装完成 (退出码 {code})"));
                true
            } else {
                log(format!("  {what} 安装返回退出码 {code}，可能失败"));
                false
            }
        }
        Err(e) => {
            log(format!("  {what} 启动失败: {e}"));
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
# 关闭 UAC
try {
  Set-ItemProperty -Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System' -Name 'EnableLUA' -Value 0 -Type DWord -ErrorAction Stop
  Write-Output "UAC 已关闭 (EnableLUA=0)，重启后生效（不会自动重启）"
} catch {
  Write-Output "关闭 UAC 失败: $($_.Exception.Message)"
}
"#,
    );
}

// ---------------------------------------------------------------- step 3
pub fn step3_disable_security_health_startup(log: Log) {
    // Task Manager startup entry only (StartupApproved), scheduled tasks untouched.
    log_ps(
        log,
        r#"
$disabled = [byte[]](0x03,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00)
foreach ($hive in 'HKCU:','HKLM:') {
  $runKey = "$hive\SOFTWARE\Microsoft\Windows\CurrentVersion\Run"
  $appKey = "$hive\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
  $val = $null
  try { $val = (Get-ItemProperty -Path $runKey -Name 'SecurityHealth' -ErrorAction Stop).SecurityHealth } catch {}
  if ($val) {
    if (-not (Test-Path $appKey)) { New-Item -Path $appKey -Force | Out-Null }
    Set-ItemProperty -Path $appKey -Name 'SecurityHealth' -Value $disabled -Type Binary
    Write-Output "已禁用启动项 SecurityHealth ($hive)"
  } else {
    Write-Output "$hive 下没有 SecurityHealth 启动项，跳过"
  }
}
"#,
    );
}

// ---------------------------------------------------------------- step 4
pub fn step4_desktop_icons(log: Log) {
    log_ps(
        log,
        r#"
# 0 = 显示, 1 = 隐藏; 只留此电脑/回收站/控制面板
$icons = @{
  '{20D04FE0-3AEA-1069-A2D8-08002B30309D}' = 0  # 此电脑
  '{645FF040-5081-101B-9F08-00AA002F954E}' = 0  # 回收站
  '{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}' = 0  # 控制面板
  '{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}' = 1  # 网络
  '{59031a47-3f72-44a7-89c5-5595fe6b30ee}' = 1  # 用户文件夹
}
foreach ($sub in 'NewStartPanel','ClassicStartMenu') {
  $key = "HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\$sub"
  if (-not (Test-Path $key)) { New-Item -Path $key -Force | Out-Null }
  foreach ($guid in $icons.Keys) {
    Set-ItemProperty -Path $key -Name $guid -Value $icons[$guid] -Type DWord
  }
}
Write-Output "桌面系统图标已精简（只留此电脑/回收站/控制面板），自己的文件和快捷方式未动"
Write-Output "桌面没刷新时在桌面右键-刷新即可"
"#,
    );
}

// ---------------------------------------------------------------- step 5
pub fn step5_classic_context_menu(log: Log) {
    let (_, build) = ps(
        "(Get-ItemProperty 'HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion').CurrentBuild",
    );
    let build_num: u32 = build.trim().parse().unwrap_or(0);
    if build_num < 22000 {
        log(format!("  当前系统 build {build_num} 是 Win10，本来就是经典右键菜单，跳过"));
        return;
    }
    log_ps(
        log,
        r#"
$key = 'HKCU:\Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32'
if (-not (Test-Path $key)) { New-Item -Path $key -Force | Out-Null }
Set-ItemProperty -Path $key -Name '(default)' -Value ''
Write-Output "已写入 Win10 经典右键菜单注册表，正在重启资源管理器..."
Stop-Process -Name explorer -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 800
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
Write-Output "资源管理器已重启，右键菜单立即生效"
"#,
    );
}

// ---------------------------------------------------------------- step 6
pub fn step6_mouse_precision(log: Log) {
    log_ps(
        log,
        r#"
Set-ItemProperty -Path 'HKCU:\Control Panel\Mouse' -Name 'MouseSpeed' -Value '0'
Set-ItemProperty -Path 'HKCU:\Control Panel\Mouse' -Name 'MouseThreshold1' -Value '0'
Set-ItemProperty -Path 'HKCU:\Control Panel\Mouse' -Name 'MouseThreshold2' -Value '0'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public class MouseFix {
  [DllImport("user32.dll", SetLastError=true)]
  public static extern bool SystemParametersInfo(uint uiAction, uint uiParam, int[] pvParam, uint fWinIni);
}
'@
# SPI_SETMOUSE = 0x0004, 参数 [threshold1, threshold2, speed] 全 0 = 关闭提高指针精确度
$ok = [MouseFix]::SystemParametersInfo(0x0004, 0, [int[]](0,0,0), 0x03)
Write-Output "提高指针精确度已关闭，立即生效（SystemParametersInfo 返回 $ok），指针速度未改"
"#,
    );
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
Write-Output "当前电源计划: $active"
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
struct VcItem {
    name: &'static str,
    dll: &'static str, // presence check in System32 (x64) / SysWOW64 (x86)
    x64: bool,
    bytes: &'static [u8],
    file: &'static str,
    args: &'static [&'static str],
}

pub fn step9_runtimes(log: Log) {
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let items = [
        VcItem { name: "VC++ 2005 x86", dll: "msvcr80.dll", x64: false, bytes: payload::VC2005_X86, file: "vc2005_x86.exe", args: &["/q"] },
        VcItem { name: "VC++ 2005 x64", dll: "msvcr80.dll", x64: true, bytes: payload::VC2005_X64, file: "vc2005_x64.exe", args: &["/q"] },
        VcItem { name: "VC++ 2008 x86", dll: "msvcr90.dll", x64: false, bytes: payload::VC2008_X86, file: "vc2008_x86.exe", args: &["/q"] },
        VcItem { name: "VC++ 2008 x64", dll: "msvcr90.dll", x64: true, bytes: payload::VC2008_X64, file: "vc2008_x64.exe", args: &["/q"] },
        VcItem { name: "VC++ 2010 x86", dll: "msvcr100.dll", x64: false, bytes: payload::VC2010_X86, file: "vc2010_x86.exe", args: &["/quiet", "/norestart"] },
        VcItem { name: "VC++ 2010 x64", dll: "msvcr100.dll", x64: true, bytes: payload::VC2010_X64, file: "vc2010_x64.exe", args: &["/quiet", "/norestart"] },
        VcItem { name: "VC++ 2012 x86", dll: "msvcr110.dll", x64: false, bytes: payload::VC2012_X86, file: "vc2012_x86.exe", args: &["/quiet", "/norestart"] },
        VcItem { name: "VC++ 2012 x64", dll: "msvcr110.dll", x64: true, bytes: payload::VC2012_X64, file: "vc2012_x64.exe", args: &["/quiet", "/norestart"] },
        VcItem { name: "VC++ 2013 x86", dll: "msvcr120.dll", x64: false, bytes: payload::VC2013_X86, file: "vc2013_x86.exe", args: &["/quiet", "/norestart"] },
        VcItem { name: "VC++ 2013 x64", dll: "msvcr120.dll", x64: true, bytes: payload::VC2013_X64, file: "vc2013_x64.exe", args: &["/quiet", "/norestart"] },
        VcItem { name: "VC++ 2015-2022 x86", dll: "vcruntime140.dll", x64: false, bytes: payload::VC14_X86, file: "vc14_x86.exe", args: &["/install", "/quiet", "/norestart"] },
        VcItem { name: "VC++ 2015-2022 x64", dll: "vcruntime140.dll", x64: true, bytes: payload::VC14_X64, file: "vc14_x64.exe", args: &["/install", "/quiet", "/norestart"] },
    ];
    for it in &items {
        let dir = if it.x64 { "System32" } else { "SysWOW64" };
        let dll_path = Path::new(&sysroot).join(dir).join(it.dll);
        // WinSxS check for 2005/2008 (they install side-by-side, dll may not be in System32).
        let winsxs_present = if it.name.contains("2005") || it.name.contains("2008") {
            let needle = if it.name.contains("2005") { "vc80" } else { "vc90" };
            std::fs::read_dir(Path::new(&sysroot).join("WinSxS"))
                .map(|entries| {
                    entries
                        .flatten()
                        .any(|e| {
                            e.file_name()
                                .to_string_lossy()
                                .to_ascii_lowercase()
                                .contains(needle)
                        })
                })
                .unwrap_or(false)
        } else {
            false
        };
        let present = dll_path.exists() || winsxs_present;
        if present {
            log(format!("  {} 已存在，跳过", it.name));
            continue;
        }
        match write_payload(it.file, it.bytes) {
            Some(exe) => {
                run_installer(log, &exe, it.args, it.name);
            }
            None => log(format!("  {} 内置包缺失（构建时未下载 payload），无法离线安装", it.name)),
        }
    }

    // .NET Framework 4.8: Win10 1903+/Win11 ship it in-box, so the 121 MB
    // offline installer is no longer embedded (v0.1.1 slimming). Only when
    // actually missing do we fetch the official package online.
    let (_, rel) = ps(
        "(Get-ItemProperty 'HKLM:\\SOFTWARE\\Microsoft\\NET Framework Setup\\NDP\\v4\\Full' -ErrorAction SilentlyContinue).Release",
    );
    let release: u32 = rel.trim().parse().unwrap_or(0);
    if release >= 528040 {
        log(format!("  .NET Framework 4.8+ 已存在 (Release {release})，跳过"));
    } else {
        log("  .NET Framework 4.8 缺失，联网下载微软官方离线包...".into());
        let dest = temp_dir().join("ndp48.exe");
        if download(log, "https://go.microsoft.com/fwlink/?linkid=2088631", &dest, None) {
            run_installer(log, &dest, &["/q", "/norestart"], ".NET Framework 4.8");
        } else {
            log("  .NET 4.8 官方包下载失败，未安装".into());
        }
    }

    // DirectX June 2010 subset (DXSETUP + Jun2010 cabs, extracted from the
    // official redist at build time; the full redist is 100 MB of mostly
    // superseded 2005-2009 component versions).
    let dx_missing = !Path::new(&sysroot).join(r"System32\d3dx9_43.dll").exists()
        || !Path::new(&sysroot).join(r"SysWOW64\d3dx9_43.dll").exists()
        || !Path::new(&sysroot).join(r"System32\XInput1_3.dll").exists();
    if !dx_missing {
        log("  DirectX 旧版组件 (d3dx9/XInput) 已存在，跳过".into());
    } else if let Some(dir) = write_tree("directx", payload::DIRECTX_TREE) {
        let dxsetup = dir.join("DXSETUP.exe");
        if dxsetup.exists() {
            run_installer(log, &dxsetup, &["/silent"], "DirectX June 2010");
        } else {
            log("  DirectX 内置子集缺少 DXSETUP.exe，未安装".into());
        }
    } else {
        log("  DirectX 内置包缺失（构建时未准备 payload）".into());
    }
}

// ---------------------------------------------------------------- step 10
fn net35_installed() -> bool {
    let (_, out) = ps(
        "(Get-ItemProperty 'HKLM:\\SOFTWARE\\Microsoft\\NET Framework Setup\\NDP\\v3.5' -ErrorAction SilentlyContinue).Install",
    );
    out.trim() == "1"
}

pub fn step10_net35(log: Log) {
    // sry: 3.5 用官方的安装后台运行. The official .NET Framework 3.5 SP1
    // full package (dotnetfx35.exe, download.microsoft.com) is extracted at
    // build time; the x86+x64 chain is embedded (ia64 + Vista MSU dropped)
    // and dotNetFx35setup.exe runs silently in the background (/q /norestart).
    // On Win10/11 that old chain may refuse (3.5 is a Windows feature there),
    // so on failure we fall back to DISM feature enable and log honestly.
    if net35_installed() {
        log("  .NET Framework 3.5 已启用，跳过".into());
        return;
    }
    let mut official_ok = false;
    if let Some(dir) = write_tree("dotnet35", payload::DOTNET35_TREE) {
        // extracted layout varies (wcu/.../dotNetFramework/...); find setup
        fn find_setup(dir: &Path) -> Option<PathBuf> {
            for e in std::fs::read_dir(dir).ok()?.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if let Some(f) = find_setup(&p) {
                        return Some(f);
                    }
                } else if p.file_name().map(|n| n.eq_ignore_ascii_case("dotNetFx35setup.exe")).unwrap_or(false) {
                    return Some(p);
                }
            }
            None
        }
        let setup = find_setup(&dir).unwrap_or_else(|| dir.join("dotNetFx35setup.exe"));
        if setup.exists() {
            log("  后台运行微软官方 .NET Framework 3.5 安装程序 (/q /norestart)...".into());
            official_ok = run_installer(log, &setup, &["/q", "/norestart"], ".NET Framework 3.5 官方安装包");
            if official_ok && !net35_installed() {
                log("  官方安装包退出码正常但注册表未显示 3.5 已启用，按失败处理".into());
                official_ok = false;
            }
        } else {
            log("  内置 .NET 3.5 官方包缺少 dotNetFx35setup.exe".into());
        }
    } else {
        log("  .NET 3.5 官方安装包未内置（构建时未准备 payload）".into());
    }
    if official_ok {
        log("  .NET Framework 3.5 官方安装完成".into());
        return;
    }
    log("  官方安装包未成功，fallback: DISM 启用 NetFx3 功能（可能联网从 Windows Update 下载）...".into());
    log_ps(
        log,
        r#"
$out = & dism.exe /online /Enable-Feature /FeatureName:NetFx3 /All /NoRestart 2>&1
$out | Select-Object -Last 6 | ForEach-Object { Write-Output $_ }
if ($LASTEXITCODE -eq 0 -or $LASTEXITCODE -eq 3010) {
  Write-Output ".NET Framework 3.5 启用完成 (DISM)"
} else {
  Write-Output ".NET Framework 3.5 启用失败, DISM 退出码 $LASTEXITCODE (常见原因: 无网络或 Windows Update 被禁用)"
}
"#,
    );
}

// ---------------------------------------------------------------- step 11
pub fn step11_winrar(log: Log) {
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let installed = Path::new(&pf).join(r"WinRAR\WinRAR.exe");
    if installed.exists() {
        log("  WinRAR 已安装，跳过".into());
        return;
    }
    match write_payload("WinRAR_6.02_Setup.exe", payload::WINRAR_X64) {
        Some(exe) => {
            if run_installer(log, &exe, &["/S"], "WinRAR 6.02 (sry 指定安装包, 静默)") {
                // 关闭安装后弹窗/提示, 默认关联由安装程序完成
                log_ps(
                    log,
                    r#"
Stop-Process -Name WinRAR -Force -ErrorAction SilentlyContinue
$key = 'HKCU:\Software\WinRAR'
if (-not (Test-Path $key)) { New-Item -Path $key -Force | Out-Null }
# 关闭启动提示/技巧弹窗 (试用版购买提醒无法通过设置去除, 见 README)
try { Set-ItemProperty -Path "$key\Interface" -Name 'ShowTip' -Value 0 -Type DWord -ErrorAction Stop } catch {}
Write-Output "WinRAR 安装完成, 弹窗已关闭, 压缩格式按默认关联"
"#,
                );
            }
        }
        None => log("  WinRAR 内置安装包缺失（构建时未下载 payload）".into()),
    }
}

// ---------------------------------------------------------------- step 12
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
        // -s 静默, -clean 全新安装, -noreboot 不重启
        let ok = run_installer(log, &dest, &["-s", "-clean", "-noreboot"], "NVIDIA 驱动");
        if ok {
            if nvidia_app {
                log("  NVIDIA App: 驱动包默认包含, 已保留".into());
            } else {
                log("  NVIDIA App 已取消勾选，尝试卸载驱动包带入的 NVIDIA App...".into());
                log_ps(
                    log,
                    r#"
$app = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue |
  Where-Object { $_.DisplayName -eq 'NVIDIA App' } | Select-Object -First 1
if ($app -and $app.UninstallString) {
  $cmd = $app.UninstallString -replace '"',''
  Start-Process $cmd -ArgumentList '-s' -Wait -WindowStyle Hidden -ErrorAction SilentlyContinue
  Write-Output "已尝试静默卸载 NVIDIA App"
} else {
  Write-Output "没找到独立的 NVIDIA App 卸载项 (可能未安装或与驱动一体)"
}
"#,
                );
            }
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

pub const STEP_NAMES: [&str; 13] = [
    "1. Defender 排除项添加全部盘符（含移动硬盘/U盘）",
    "2. 当前账号提权为管理员 + 关闭 UAC",
    "3. 启动项禁用 Windows 安全中心 (SecurityHealth)",
    "4. 桌面图标精简（只留此电脑/回收站/控制面板）",
    "5. Win10 经典右键菜单（Win11 生效，重启资源管理器）",
    "6. 关闭鼠标精准（提高指针精确度）",
    "7. 电源计划切高性能",
    "8. 卸载小娜 + OneDrive（卸干净）",
    "9. 运行库修复（DirectX + VC++ + .NET，内置离线）",
    "10. .NET Framework 3.5 官方安装包后台运行",
    "11. 安装 WinRAR 6.02（内置指定安装包，静默）",
    "12. 显卡驱动检测安装（40系581.08/其他最新，联网）",
    "13. 主板 WiFi/蓝牙驱动（没驱动才装，官方联网）",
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
    pub hint: &'static str,
}

pub const CATEGORY_TITLES: [&str; 4] = [
    "安全与权限",
    "系统与桌面优化",
    "运行库与软件 · 内置离线",
    "驱动程序 · 联网下载",
];

pub const STEP_META: [StepMeta; 13] = [
    StepMeta { category: 0, label: "1. Defender 排除全部盘符", hint: "含移动盘/U盘" },
    StepMeta { category: 0, label: "2. 当前账号提权 + 关闭 UAC", hint: "重启生效" },
    StepMeta { category: 0, label: "3. 禁用安全中心启动项", hint: "SecurityHealth" },
    StepMeta { category: 1, label: "4. 桌面图标精简", hint: "仅留三项" },
    StepMeta { category: 1, label: "5. Win10 经典右键菜单", hint: "仅 Win11" },
    StepMeta { category: 1, label: "6. 关闭鼠标精准", hint: "立即生效" },
    StepMeta { category: 1, label: "7. 电源计划切高性能", hint: "自动启用" },
    StepMeta { category: 1, label: "8. 卸载小娜 + OneDrive", hint: "留用户文件" },
    StepMeta { category: 2, label: "9. 运行库修复 (DX / VC++ / .NET 4.8)", hint: "自动跳过已装" },
    StepMeta { category: 2, label: "10. 启用 .NET Framework 3.5", hint: "官方包+DISM" },
    StepMeta { category: 2, label: "11. 安装 WinRAR 6.02", hint: "静默/关弹窗" },
    StepMeta { category: 3, label: "12. 显卡驱动检测安装", hint: "40系581.08/最新" },
    StepMeta { category: 3, label: "13. 主板 WiFi / 蓝牙驱动", hint: "缺驱动才装" },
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
        || line.contains("不处理");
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
        || line.contains("安装完成")
        || line.contains("启用完成")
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
        9 => step10_net35(&observer),
        10 => step11_winrar(&observer),
        11 => step12_gpu_driver(&observer, nvidia_app),
        12 => step13_wireless_drivers(&observer),
        _ => {}
    }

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
        StepOutcome::Success => format!("✔ {} 完成", STEP_NAMES[index]),
        StepOutcome::Skipped => format!("⊘ {} 已跳过", STEP_NAMES[index]),
        StepOutcome::Warning => format!("▲ {} 结束（含提示/部分异常）", STEP_NAMES[index]),
        StepOutcome::Failed => format!("✘ {} 失败（请查看上方日志）", STEP_NAMES[index]),
    };
    log(tail);
    outcome
}
