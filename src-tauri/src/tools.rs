//! Utility tools: BSOD analyzer, NVIDIA App recording path migration,
//! and per-application NVIDIA Overlay toggle via nvidiaProfileInspector.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::tasks::{download_url, payload, ps, run_capture, temp_dir, write_tree, Log, CREATE_NO_WINDOW};

// ---------------------------------------------------------------- BSOD Analyzer

fn bugcheck_info(code: u32) -> (&'static str, &'static str) {
    match code {
        0x0000000A => (
            "IRQL_NOT_LESS_OR_EQUAL",
            "驱动或内存访问异常：常见于超频/内存不稳定、网卡或显卡驱动冲突。",
        ),
        0x0000001A => (
            "MEMORY_MANAGEMENT",
            "内存管理错误：建议关闭 XMP/EXPO 或用 MemTest86/Windows 内存诊断测试内存条。",
        ),
        0x0000001E => (
            "KMODE_EXCEPTION_NOT_HANDLED",
            "内核模式未处理异常：通常由损坏/不兼容的第三方驱动或系统文件损坏引起。",
        ),
        0x00000024 => (
            "NTFS_FILE_SYSTEM",
            "NTFS 文件系统异常：请检查硬盘健康状态（SMART）并运行 chkdsk /f。",
        ),
        0x0000003B => (
            "SYSTEM_SERVICE_EXCEPTION",
            "系统服务异常：多见于显卡驱动、杀毒软件、反作弊驱动或超频不稳定。",
        ),
        0x0000004E => (
            "PFN_LIST_CORRUPT",
            "页帧号列表损坏：强烈怀疑内存硬件故障、XMP 不稳或驱动越界写入。",
        ),
        0x00000050 => (
            "PAGE_FAULT_IN_NONPAGED_AREA",
            "非分页内存错误：常见于内存条故障、杀毒软件/反作弊驱动或硬盘坏道。",
        ),
        0x0000007A => (
            "KERNEL_DATA_INPAGE_ERROR",
            "内核数据读入失败：排查 SSD/HDD 接触不良、掉盘、SATA/NVMe 线缆或坏道。",
        ),
        0x0000007B => (
            "INACCESSIBLE_BOOT_DEVICE",
            "无法访问启动设备：排查 BIOS SATA/RAID/VMD 模式、NVMe 驱动或系统引导。",
        ),
        0x0000007E => (
            "SYSTEM_THREAD_EXCEPTION_NOT_HANDLED",
            "内核线程未处理异常：通常由过时或不兼容的显卡/声卡/网卡驱动引发。",
        ),
        0x0000009F => (
            "DRIVER_POWER_STATE_FAILURE",
            "驱动电源状态切换失败：休眠/唤醒时驱动未响应，常见于显卡、WiFi 或 USB 驱动。",
        ),
        0x000000BE => (
            "ATTEMPTED_WRITE_TO_READONLY_MEMORY",
            "驱动尝试写入只读内存：通常是损坏的内核驱动或安全软件冲突。",
        ),
        0x000000C2 => (
            "BAD_POOL_CALLER",
            "内核池调用错误：多为第三方驱动（外设/音频/反作弊）内存释放 bug。",
        ),
        0x000000C4 => (
            "DRIVER_VERIFIER_DETECTED_VIOLATION",
            "驱动程序验证程序捕获违规：请查看触发模块并更新或卸载对应驱动。",
        ),
        0x000000D1 => (
            "DRIVER_IRQL_NOT_LESS_OR_EQUAL",
            "驱动高 IRQL 非法访问：高频指向网卡、显卡、声卡或反作弊 `.sys` 驱动。",
        ),
        0x000000EF => (
            "CRITICAL_PROCESS_DIED",
            "关键系统进程意外终止：排查 SSD 掉盘、系统文件损坏（sfc /scannow）或内存报错。",
        ),
        0x000000F4 => (
            "CRITICAL_OBJECT_TERMINATION",
            "关键系统对象终止：多与系统盘掉线、供电不稳或病毒/损坏文件有关。",
        ),
        0x00000101 => (
            "CLOCK_WATCHDOG_TIMEOUT",
            "CPU 核心时钟超时：典型 CPU 超频/降压不稳、散热过热或 BIOS 微码问题。",
        ),
        0x00000116 => (
            "VIDEO_TDR_FAILURE",
            "显卡驱动重置失败（常见于 nvlddmkm.sys/amdkmdag.sys）：建议 DDU 全新装显卡驱动或检查显卡供电/超频。",
        ),
        0x00000117 => (
            "VIDEO_TDR_TIMEOUT_DETECTED",
            "显卡响应超时：排查显卡温度、驱动版本或 PCIe 延长线稳定性。",
        ),
        0x00000119 => (
            "VIDEO_SCHEDULER_INTERNAL_ERROR",
            "图形调度程序内部错误：更新/回退显卡驱动，关闭超频软件测试。",
        ),
        0x00000124 => (
            "WHEA_UNCORRECTABLE_ERROR",
            "硬件严重错误：强烈指向 CPU 降压/超频不稳、主板供电、PCIe 设备或 SSD 故障。",
        ),
        0x00000133 => (
            "DPC_WATCHDOG_VIOLATION",
            "DPC 超时：常见于旧版 SSD 固件、显卡/网卡驱动或主板节能/C-State 冲突。",
        ),
        0x00000139 => (
            "KERNEL_SECURITY_CHECK_FAILURE",
            "内核安全校验失败：多见于内存错误、不兼容的老旧驱动或反作弊组件。",
        ),
        0x0000013A => (
            "KERNEL_MODE_HEAP_CORRUPTION",
            "内核堆损坏：检查内存稳定性及外设/RGB/监控类驱动。",
        ),
        0x00000154 => (
            "UNEXPECTED_STORE_EXCEPTION",
            "异常存储异常：高频指向系统盘/SSD 掉盘、控制器驱动或坏块。",
        ),
        0x00000192 => (
            "KERNEL_AUTO_BOOST_LOCK_ACQUISITION_WITH_RAISED_IRQL",
            "内核锁 IRQL 异常：通常为第三方驱动 bug。",
        ),
        0xC000021A => (
            "WINLOGON_FATAL_ERROR",
            "系统登录关键组件损坏：尝试系统还原、sfc /scannow 或 DISM 修复。",
        ),
        _ => (
            "未知/非常见蓝屏代码",
            "建议安装 WinDbg 打开 .dmp 执行 `!analyze -v` 定位具体故障 `.sys` 模块。",
        ),
    }
}

/// Read basic BugCheck info directly from a 64-bit Windows full/kernel dump header (`PAGEDU64`).
/// Minidump (`MDMP`) files don't store the raw header at offset 0, so Event Log & WinDbg handle those.
fn parse_dump_header(path: &Path) -> Option<(u32, u64, u64, u64, u64)> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = [0u8; 0x80];
    let n = f.read(&mut buf).ok()?;
    if n < 0x60 {
        return None;
    }
    if &buf[0..8] == b"PAGEDU64" {
        let code = u32::from_le_bytes(buf[0x38..0x3C].try_into().ok()?);
        let p1 = u64::from_le_bytes(buf[0x40..0x48].try_into().ok()?);
        let p2 = u64::from_le_bytes(buf[0x48..0x50].try_into().ok()?);
        let p3 = u64::from_le_bytes(buf[0x50..0x58].try_into().ok()?);
        let p4 = u64::from_le_bytes(buf[0x58..0x60].try_into().ok()?);
        return Some((code, p1, p2, p3, p4));
    }
    None
}

/// Quick summary for the UI card (count of dump files + latest code).
pub fn bsod_quick_status() -> String {
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let mini_dir = Path::new(&sysroot).join("Minidump");
    let count = std::fs::read_dir(&mini_dir)
        .map(|it| {
            it.flatten()
                .filter(|e| {
                    e.path()
                        .extension()
                        .map(|x| x.eq_ignore_ascii_case("dmp"))
                        .unwrap_or(false)
                })
                .count()
        })
        .unwrap_or(0);
    let has_mem = Path::new(&sysroot).join("MEMORY.DMP").exists();
    if count == 0 && !has_mem {
        "未发现 .dmp 转储文件（点击分析也会检查系统事件日志）".to_string()
    } else if has_mem {
        format!("发现 {count} 个 Minidump + MEMORY.DMP")
    } else {
        format!("发现 {count} 个 Minidump 转储文件")
    }
}

pub fn open_minidump_folder(log: Log) {
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let mini = Path::new(&sysroot).join("Minidump");
    let target = if mini.exists() { mini } else { PathBuf::from(&sysroot) };
    let _ = Command::new("explorer.exe").arg(&target).spawn();
    log(format!("已打开目录: {}", target.display()));
}

pub fn run_bsod_analysis(log: Log) -> String {
    log("▶ 开始蓝屏日志与转储分析...".into());
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let mini_dir = Path::new(&sysroot).join("Minidump");
    let mut dumps: Vec<(std::time::SystemTime, PathBuf, u64)> = Vec::new();

    if let Ok(entries) = std::fs::read_dir(&mini_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().map(|x| x.eq_ignore_ascii_case("dmp")).unwrap_or(false) {
                let meta = std::fs::metadata(&p).ok();
                let mtime = meta.as_ref().and_then(|m| m.modified().ok()).unwrap_or(std::time::UNIX_EPOCH);
                let size = meta.map(|m| m.len()).unwrap_or(0);
                dumps.push((mtime, p, size));
            }
        }
    }
    dumps.sort_by_key(|a| std::cmp::Reverse(a.0));

    let mem_dmp = Path::new(&sysroot).join("MEMORY.DMP");
    if mem_dmp.exists() {
        let size_mb = std::fs::metadata(&mem_dmp).map(|m| m.len() as f64 / 1_048_576.0).unwrap_or(0.0);
        log(format!("  发现完整转储: MEMORY.DMP ({size_mb:.1} MB)"));
        if let Some((code, p1, p2, p3, p4)) = parse_dump_header(&mem_dmp) {
            let (name, advice) = bugcheck_info(code);
            log(format!("  MEMORY.DMP 停止代码: 0x{code:08X} ({name})"));
            log(format!("    参数: 0x{p1:X}, 0x{p2:X}, 0x{p3:X}, 0x{p4:X}"));
            log(format!("    排查建议: {advice}"));
        }
    }

    if dumps.is_empty() {
        log("  Minidump 目录下未发现 .dmp 文件。".into());
    } else {
        log(format!("  共发现 {} 个 Minidump 文件（展示最近 5 个）:", dumps.len()));
        for (_, p, size) in dumps.iter().take(5) {
            let kb = *size as f64 / 1024.0;
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            log(format!("    • {name}  ({kb:.0} KB)"));
        }
    }

    // Query Windows Event Log BugCheck (1001) + Kernel-Power (41)
    log("  正在读取 Windows 事件日志（BugCheck 1001 / Kernel-Power 41）...".into());
    let (_, ev_out) = ps(r#"
$events = Get-WinEvent -FilterHashtable @{LogName='System'; Id=1001} -MaxEvents 10 -ErrorAction SilentlyContinue |
  Where-Object { $_.ProviderName -like '*WER*' -or $_.ProviderName -like '*BugCheck*' -or $_.Message -match '0x[0-9a-fA-F]{8}' }
if ($events) {
  foreach ($e in $events) {
    $t = $e.TimeCreated.ToString('yyyy-MM-dd HH:mm:ss')
    $m = ($e.Message -replace "\r?\n"," ").Trim()
    if ($m -match '(0x[0-9a-fA-F]{6,8})') {
      Write-Output "BC|$t|$($matches[1])|$m"
    }
  }
} else {
  Write-Output "NONE_BC"
}
$kp = Get-WinEvent -FilterHashtable @{LogName='System'; ProviderName='Microsoft-Windows-Kernel-Power'; Id=41} -MaxEvents 5 -ErrorAction SilentlyContinue
if ($kp) {
  foreach ($k in $kp) {
    $t = $k.TimeCreated.ToString('yyyy-MM-dd HH:mm:ss')
    Write-Output "KP|$t"
  }
}
"#);

    let mut latest_summary = String::new();
    let mut bc_count = 0usize;
    let mut kp_count = 0usize;
    for line in ev_out.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("BC|") {
            let parts: Vec<&str> = rest.splitn(3, '|').collect();
            if parts.len() == 3 {
                bc_count += 1;
                let time = parts[0];
                let hex = parts[1];
                let code = u32::from_str_radix(hex.trim_start_matches("0x").trim_start_matches("0X"), 16)
                    .unwrap_or(0);
                let (name, advice) = bugcheck_info(code);
                log(format!("  [{time}] 蓝屏代码 0x{code:08X} ({name})"));
                if bc_count == 1 {
                    latest_summary = format!("最近一次: 0x{code:08X} {name} ({time})");
                    log(format!("    排查建议: {advice}"));
                }
                if let Some(pos) = parts[2].find("0x") {
                    let tail = &parts[2][pos..];
                    let snippet: String = tail.chars().take(120).collect();
                    log(format!("    详情: {snippet}"));
                }
            }
        } else if let Some(time) = l.strip_prefix("KP|") {
            kp_count += 1;
            if kp_count <= 3 {
                log(format!("  [{time}] 异常关机/断电 (Kernel-Power ID 41)"));
            }
        }
    }

    if bc_count == 0 {
        log("  系统事件日志中未找到最近的 BugCheck 1001 蓝屏记录。".into());
    }

    // Optional WinDbg/cdb deeper analysis of the newest dump
    if let Some((_, newest, _)) = dumps.first() {
        let (_, kd_path) = ps(r#"
$cands = @(
  (Get-Command cdb.exe -ErrorAction SilentlyContinue).Source,
  (Get-Command kd.exe -ErrorAction SilentlyContinue).Source,
  "$env:ProgramFiles(x86)\Windows Kits\10\Debuggers\x64\cdb.exe",
  "$env:LOCALAPPDATA\Microsoft\WindowsApps\cdb.exe"
)
foreach ($c in $cands) { if ($c -and (Test-Path $c)) { Write-Output $c; break } }
"#);
        let kd = kd_path.trim();
        if !kd.is_empty() && Path::new(kd).exists() {
            log(format!("  检测到调试器 {kd}，正在分析最新转储文件..."));
            let dmp_s = newest.to_string_lossy().into_owned();
            let (_, out) = run_capture(
                kd,
                &[
                    "-z",
                    &dmp_s,
                    "-c",
                    "!analyze -v; q",
                ],
            );
            for line in out.lines() {
                let u = line.trim();
                if u.starts_with("BUGCHECK_CODE:")
                    || u.starts_with("BUGCHECK_STR:")
                    || u.starts_with("MODULE_NAME:")
                    || u.starts_with("IMAGE_NAME:")
                    || u.starts_with("FAILURE_BUCKET_ID:")
                    || u.starts_with("PROCESS_NAME:")
                {
                    log(format!("    {u}"));
                }
            }
        } else {
            log("  未检测到 WinDbg/cdb（如需定位具体故障 .sys 模块，可在 Microsoft Store 安装 WinDbg 后重试）。".into());
        }
    }

    // Suggest enabling Small Memory Dump if disabled
    let (_, crash_cfg) = ps("(Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\CrashControl' -ErrorAction SilentlyContinue).CrashDumpEnabled");
    let mode = crash_cfg.trim();
    if mode == "0" {
        log("  ▲ 注意：当前系统已关闭蓝屏转储 (CrashDumpEnabled=0)，建议改为小内存转储 (3) 以便下次定位。".into());
    }

    if latest_summary.is_empty() {
        if !dumps.is_empty() {
            latest_summary = format!("发现 {} 个 Minidump（事件日志无 BugCheck 1001）", dumps.len());
        } else if kp_count > 0 {
            latest_summary = format!("未见蓝屏代码，但有 {kp_count} 次 Kernel-Power 41 异常重启");
        } else {
            latest_summary = "未检测到近期蓝屏或异常断电记录".to_string();
        }
    }
    log("✔ 蓝屏分析完成".into());
    latest_summary
}

// ---------------------------------------------------------------- NVIDIA Recording Path Migration

pub fn get_nvidia_recording_path() -> String {
    let (_, out) = ps(r#"
$key = 'HKCU:\SOFTWARE\NVIDIA Corporation\Global\ShadowPlay\NVSPCAPS'
$val = $null
try {
  $bytes = (Get-ItemProperty -Path $key -Name 'DefaultPathW' -ErrorAction Stop).DefaultPathW
  if ($bytes -is [byte[]] -and $bytes.Length -ge 2) {
    $val = [Text.Encoding]::Unicode.GetString($bytes).TrimEnd([char]0)
  }
} catch {}
if (-not $val) {
  $jsonPath = "$env:LOCALAPPDATA\NVIDIA Corporation\NVIDIA Overlay\GallerySettings.json"
  if (Test-Path $jsonPath) {
    try {
      $j = Get-Content $jsonPath -Raw | ConvertFrom-Json
      if ($j.settings.galleryPath) { $val = $j.settings.galleryPath }
      elseif ($j.galleryPath) { $val = $j.galleryPath }
    } catch {}
  }
}
if (-not $val) { $val = "$env:USERPROFILE\Videos\NVIDIA" }
Write-Output $val
"#);
    let s = out.trim();
    if s.is_empty() {
        r"C:\Users\...\Videos\NVIDIA".to_string()
    } else {
        s.to_string()
    }
}

pub fn migrate_nvidia_recording_path(
    target_dir: &str,
    move_existing: bool,
    sync_temp: bool,
    log: Log,
) -> bool {
    let target = target_dir.trim().trim_matches('"');
    if target.is_empty() {
        log("✘ 请先选择目标录制文件夹路径。".into());
        return false;
    }
    let target_path = Path::new(target);
    if !target_path.is_absolute() {
        log("✘ 目标路径必须是绝对路径（例如 D:\\NVIDIA Videos）。".into());
        return false;
    }

    let old_path = get_nvidia_recording_path();
    log(format!("▶ 开始迁移 NVIDIA App 视频录制路径: {old_path} -> {target}"));

    if let Err(e) = std::fs::create_dir_all(target_path) {
        log(format!("✘ 创建目标目录失败: {e}"));
        return false;
    }
    let temp_sub = target_path.join("Temp");
    if sync_temp {
        let _ = std::fs::create_dir_all(&temp_sub);
    }

    // Stop overlay processes so registry/JSON writes aren't overwritten in memory
    log("  正在临时停止 NVIDIA Overlay 相关进程（避免配置被内存覆盖）...".into());
    let _ = ps(r#"
Get-Process -Name 'NVIDIA Overlay','nvsphelper64','NVIDIA Share' -ErrorAction SilentlyContinue |
  Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 600
"#);

    // Optional file migration using robocopy (safe for large multi-GB mp4 files)
    if move_existing
        && !old_path.is_empty()
        && Path::new(&old_path).exists()
        && !old_path.eq_ignore_ascii_case(target)
    {
        let src_has_files = std::fs::read_dir(&old_path)
            .map(|mut d| d.next().is_some())
            .unwrap_or(false);
        if src_has_files {
            log(format!("  正在迁移已有录制文件（robocopy /E /MOV）: {old_path} -> {target}"));
            let (_, rc_out) = run_capture(
                "robocopy.exe",
                &[
                    &old_path,
                    target,
                    "/E",
                    "/MOV",
                    "/COPY:DAT",
                    "/R:2",
                    "/W:1",
                    "/NP",
                    "/NDL",
                ],
            );
            for line in rc_out.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev() {
                if !line.trim().is_empty() {
                    log(format!("    {}", line.trim()));
                }
            }
            // Note: robocopy exit codes 0..7 are success/partial-ok
            log("  已有文件迁移阶段完成（如个别文件被占用会保留在原目录）。".into());
        } else {
            log("  原目录为空，无需搬运文件。".into());
        }
    }

    // Update ShadowPlay NVSPCAPS registry keys (UTF-16LE null-terminated REG_BINARY)
    let escaped_target = target.replace('\'', "''");
    let escaped_temp = temp_sub.to_string_lossy().replace('\'', "''");
    let sync_temp_ps = if sync_temp { "$true" } else { "$false" };
    let script = format!(
        r#"
$key = 'HKCU:\SOFTWARE\NVIDIA Corporation\Global\ShadowPlay\NVSPCAPS'
if (-not (Test-Path $key)) {{ New-Item -Path $key -Force | Out-Null }}
$pathStr = '{escaped_target}' + [char]0
$bytes = [Text.Encoding]::Unicode.GetBytes($pathStr)
Set-ItemProperty -Path $key -Name 'DefaultPathW' -Value $bytes -Type Binary -ErrorAction Stop
Write-Output "已更新注册表 DefaultPathW -> {escaped_target}"
if ({sync_temp_ps}) {{
  $tStr = '{escaped_temp}' + [char]0
  $tBytes = [Text.Encoding]::Unicode.GetBytes($tStr)
  Set-ItemProperty -Path $key -Name 'TempFilePath' -Value $tBytes -Type Binary -ErrorAction Stop
  Write-Output "已更新注册表 TempFilePath -> {escaped_temp}"
}}

# Also update NVIDIA Overlay GallerySettings.json when present
$jsonCandidates = @(
  "$env:LOCALAPPDATA\NVIDIA Corporation\NVIDIA Overlay\GallerySettings.json",
  "$env:LOCALAPPDATA\NVIDIA Corporation\NVIDIA App\GallerySettings.json"
)
foreach ($jp in $jsonCandidates) {{
  if (Test-Path $jp) {{
    try {{
      $obj = Get-Content $jp -Raw | ConvertFrom-Json
      if ($null -ne $obj.settings -and $null -ne $obj.settings.galleryPath) {{
        $obj.settings.galleryPath = '{escaped_target}'
      }} elseif ($null -ne $obj.galleryPath) {{
        $obj.galleryPath = '{escaped_target}'
      }}
      if ({sync_temp_ps}) {{
        if ($null -ne $obj.settings -and $null -ne $obj.settings.tempFilePath) {{
          $obj.settings.tempFilePath = '{escaped_temp}'
        }} elseif ($null -ne $obj.tempFilePath) {{
          $obj.tempFilePath = '{escaped_temp}'
        }}
      }}
      $obj | ConvertTo-Json -Depth 10 | Set-Content -Path $jp -Encoding UTF8
      Write-Output "已同步更新配置文件: $jp"
    }} catch {{
      Write-Output "更新 $jp 失败: $($_.Exception.Message)"
    }}
  }}
}}
"#
    );

    let (ok, out) = ps(&script);
    for line in out.lines() {
        if !line.trim().is_empty() {
            log(format!("  {}", line.trim()));
        }
    }
    if ok {
        log("✔ NVIDIA App 视频录制路径迁移完成。请重新打开 NVIDIA App / 按 Alt+Z 验证录制与临时路径。".into());
    } else {
        log("✘ 写入注册表时出现错误，请检查上方日志。".into());
    }
    ok
}

// ---------------------------------------------------------------- NVIDIA Overlay per-app toggle (nvidiaProfileInspector)

/// Exact setting verified from Orbmu2k/nvidiaProfileInspector CustomSettingNames.xml:
/// `NVIDIA App Overlay - Flags` = 0x809D5F60 (decimal 2157797216)
const NV_OVERLAY_SETTING_ID: u32 = 0x809D_5F60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayMode {
    Disable,   // 0x10000000 - Disable NVIDIA App statistics / Overlay / ShadowPlay
    Whitelist, // 0x00000001 - Whitelist app for desktop capture / Overlay
    Default,   // 0x00000000 - Off / Follow driver default
}

impl OverlayMode {
    pub fn value(self) -> u32 {
        match self {
            Self::Disable => 0x1000_0000,
            Self::Whitelist => 0x0000_0001,
            Self::Default => 0x0000_0000,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Disable => "已禁用覆盖层",
            Self::Whitelist => "白名单开启",
            Self::Default => "默认/跟随全局",
        }
    }
}

pub fn npi_dir() -> PathBuf {
    temp_dir().join("npi")
}

pub fn find_npi_exe() -> Option<PathBuf> {
    let mut cands = Vec::new();
    if let Ok(cur) = std::env::current_exe() {
        if let Some(dir) = cur.parent() {
            cands.push(dir.join("nvidiaProfileInspector.exe"));
            cands.push(dir.join("tools").join("nvidiaProfileInspector.exe"));
        }
    }
    cands.push(npi_dir().join("nvidiaProfileInspector.exe"));
    cands.into_iter().find(|p| p.exists())
}

pub fn has_embedded_npi() -> bool {
    !payload::NPI_TREE.is_empty()
}

pub fn ensure_npi_downloaded(log: Log) -> Option<PathBuf> {
    if let Some(p) = find_npi_exe() {
        return Some(p);
    }
    // Prefer built-in zstd-22 compressed payload (offline, instant)
    if has_embedded_npi() {
        log("▶ 正在解压内置 nvidiaProfileInspector (v3.0.2.1)...".into());
        if let Some(dir) = write_tree("npi", payload::NPI_TREE) {
            let exe = dir.join("nvidiaProfileInspector.exe");
            if exe.exists() {
                log(format!("✔ 内置 nvidiaProfileInspector 已就绪: {}", exe.display()));
                return Some(exe);
            }
        }
        log("▲ 内置 nvidiaProfileInspector 解压失败，尝试联网下载...".into());
    } else {
        log("▶ 未在本地找到 nvidiaProfileInspector，正在从官方 GitHub Releases 获取最新版本...".into());
    }
    let dir = npi_dir();
    let _ = std::fs::create_dir_all(&dir);
    let api_json = dir.join("latest.json");
    let api_url = "https://api.github.com/repos/Orbmu2k/nvidiaProfileInspector/releases/latest";
    let mut zip_url: Option<String> = None;

    if download_url(log, api_url, &api_json, None) {
        let text = std::fs::read_to_string(&api_json).unwrap_or_default();
        // Simple extraction of browser_download_url for nvidiaProfileInspector.zip
        for chunk in text.split("\"browser_download_url\"") {
            if let Some(start) = chunk.find("https://") {
                let rest = &chunk[start..];
                if let Some(end) = rest.find('"') {
                    let u = &rest[..end];
                    if u.to_ascii_lowercase().contains("nvidiaprofileinspector")
                        && u.to_ascii_lowercase().ends_with(".zip")
                    {
                        zip_url = Some(u.to_string());
                        break;
                    }
                }
            }
        }
    }

    let url = zip_url.unwrap_or_else(|| {
        "https://github.com/Orbmu2k/nvidiaProfileInspector/releases/download/v3.0.2.1/nvidiaProfileInspector.zip"
            .to_string()
    });
    let zip_path = dir.join("nvidiaProfileInspector.zip");
    if !download_url(log, &url, &zip_path, None) {
        log("✘ 下载 nvidiaProfileInspector 失败，可手动下载并放在本程序同目录。".into());
        return None;
    }

    let zip_s = zip_path.to_string_lossy().replace('\'', "''");
    let dir_s = dir.to_string_lossy().replace('\'', "''");
    let (ok, out) = ps(&format!(
        "Expand-Archive -Path '{zip_s}' -DestinationPath '{dir_s}' -Force"
    ));
    if !ok {
        log(format!("✘ 解压 nvidiaProfileInspector 失败: {out}"));
        return None;
    }

    // Locate exe (may be nested in a subfolder inside zip)
    if let Some(p) = find_npi_exe() {
        log(format!("✔ nvidiaProfileInspector 已就绪: {}", p.display()));
        return Some(p);
    }
    let (_, found) = ps(&format!(
        "Get-ChildItem '{dir_s}' -Recurse -Filter 'nvidiaProfileInspector.exe' | Select-Object -First 1 -ExpandProperty FullName"
    ));
    let f = found.trim();
    if !f.is_empty() && Path::new(f).exists() {
        let p = PathBuf::from(f);
        log(format!("✔ nvidiaProfileInspector 已就绪: {}", p.display()));
        return Some(p);
    }
    log("✘ 解压后未找到 nvidiaProfileInspector.exe。".into());
    None
}

pub fn launch_npi_gui(log: Log) {
    let exe = match ensure_npi_downloaded(log) {
        Some(p) => p,
        None => {
            log("▲ 未能准备 nvidiaProfileInspector.exe。".into());
            return;
        }
    };
    let _ = Command::new(&exe).spawn();
    log(format!("已启动 nvidiaProfileInspector: {}", exe.display()));
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn rules_file_path() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| temp_dir());
    let dir = base.join("rust-optimizer");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("overlay-rules.txt")
}

pub fn load_overlay_rules() -> Vec<(String, OverlayMode)> {
    let Ok(text) = std::fs::read_to_string(rules_file_path()) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|l| {
            let (exe, mode_s) = l.split_once('|')?;
            let mode = match mode_s.trim() {
                "disable" => OverlayMode::Disable,
                "whitelist" => OverlayMode::Whitelist,
                _ => OverlayMode::Default,
            };
            let e = exe.trim();
            if e.is_empty() {
                None
            } else {
                Some((e.to_string(), mode))
            }
        })
        .collect()
}

fn save_overlay_rule(exe_name: &str, mode: OverlayMode) {
    let mut rules = load_overlay_rules();
    let mode_key = match mode {
        OverlayMode::Disable => "disable",
        OverlayMode::Whitelist => "whitelist",
        OverlayMode::Default => "default",
    };
    if let Some(pos) = rules.iter().position(|(e, _)| e.eq_ignore_ascii_case(exe_name)) {
        rules[pos] = (exe_name.to_string(), mode);
    } else {
        rules.insert(0, (exe_name.to_string(), mode));
    }
    let mut out = String::new();
    for (e, m) in rules.into_iter().take(40) {
        let mk = match m {
            OverlayMode::Disable => "disable",
            OverlayMode::Whitelist => "whitelist",
            OverlayMode::Default => "default",
        };
        out.push_str(&format!("{e}|{mk}\n"));
    }
    let _ = mode_key;
    let _ = std::fs::write(rules_file_path(), out);
}

/// Query NVIDIA DRS via nvapi64.dll to find the existing profile name that owns `exe_name`.
fn find_existing_npi_profile(exe_name: &str) -> Option<String> {
    use std::ffi::c_void;
    use std::mem::{size_of, transmute, zeroed};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::FreeLibrary;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    #[repr(C)]
    struct NvDrsApplicationV1 {
        version: u32,
        is_predefined: u32,
        app_name: [u16; 2048],
        user_friendly_name: [u16; 2048],
        launcher: [u16; 2048],
    }

    #[repr(C)]
    struct NvDrsProfile {
        version: u32,
        profile_name: [u16; 2048],
        gpu_support: u32,
        is_predefined: u32,
        num_of_apps: u32,
        num_of_settings: u32,
    }

    unsafe {
        let dll_w: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
        let Ok(hmod) = LoadLibraryW(PCWSTR(dll_w.as_ptr())) else {
            return None;
        };
        let res = (|| -> Option<String> {
            let qi_addr = GetProcAddress(hmod, windows::core::s!("nvapi_QueryInterface"))?;
            let qi: extern "C" fn(u32) -> *const c_void = transmute(qi_addr);
            macro_rules! nv_fn {
                ($id:expr, $ty:ty) => {{
                    let p = qi($id);
                    if p.is_null() {
                        return None;
                    }
                    transmute::<*const c_void, $ty>(p)
                }};
            }

            let init = nv_fn!(0x0150E828, extern "C" fn() -> i32);
            let create_sess = nv_fn!(0x0694D52E, extern "C" fn(*mut *mut c_void) -> i32);
            let load_set = nv_fn!(0x375DBD6B, extern "C" fn(*mut c_void) -> i32);
            let find_app = nv_fn!(
                0xEEE566B2,
                extern "C" fn(*mut c_void, *const u16, *mut *mut c_void, *mut NvDrsApplicationV1) -> i32
            );
            let get_prof = nv_fn!(
                0x61CD6FD6,
                extern "C" fn(*mut c_void, *mut c_void, *mut NvDrsProfile) -> i32
            );
            let dest_sess = nv_fn!(0xDAD9CFF8, extern "C" fn(*mut c_void) -> i32);

            if init() != 0 {
                return None;
            }
            let mut sess: *mut c_void = std::ptr::null_mut();
            if create_sess(&mut sess) != 0 || sess.is_null() {
                return None;
            }
            let found = if load_set(sess) == 0 {
                let exe_w: Vec<u16> = exe_name.encode_utf16().chain(std::iter::once(0)).collect();
                let mut h_prof: *mut c_void = std::ptr::null_mut();
                let mut app: NvDrsApplicationV1 = zeroed();
                app.version = (1 << 16) | (size_of::<NvDrsApplicationV1>() as u32);
                if find_app(sess, exe_w.as_ptr(), &mut h_prof, &mut app) == 0 && !h_prof.is_null() {
                    let mut prof: NvDrsProfile = zeroed();
                    prof.version = (1 << 16) | (size_of::<NvDrsProfile>() as u32);
                    if get_prof(sess, h_prof, &mut prof) == 0 {
                        let end = prof.profile_name.iter().position(|&c| c == 0).unwrap_or(prof.profile_name.len());
                        let name = String::from_utf16_lossy(&prof.profile_name[..end]).trim().to_string();
                        if name.is_empty() { None } else { Some(name) }
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };
            let _ = dest_sess(sess);
            found
        })();
        let _ = FreeLibrary(hmod);
        res
    }
}

/// Enumerate all Profile names from NVIDIA DRS (identical to nvidiaProfileInspector's Profiles list).
pub fn enum_npi_profiles() -> Vec<String> {
    use std::ffi::c_void;
    use std::mem::{size_of, transmute, zeroed};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::FreeLibrary;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    #[repr(C)]
    struct NvDrsProfile {
        version: u32,
        profile_name: [u16; 2048],
        gpu_support: u32,
        is_predefined: u32,
        num_of_apps: u32,
        num_of_settings: u32,
    }

    unsafe {
        let dll_w: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
        let Ok(hmod) = LoadLibraryW(PCWSTR(dll_w.as_ptr())) else {
            return Vec::new();
        };
        let list = (|| -> Vec<String> {
            let Some(qi_addr) = GetProcAddress(hmod, windows::core::s!("nvapi_QueryInterface")) else {
                return Vec::new();
            };
            let qi: extern "C" fn(u32) -> *const c_void = transmute(qi_addr);
            macro_rules! nv_fn {
                ($id:expr, $ty:ty) => {{
                    let p = qi($id);
                    if p.is_null() {
                        return Vec::new();
                    }
                    transmute::<*const c_void, $ty>(p)
                }};
            }

            let init = nv_fn!(0x0150E828, extern "C" fn() -> i32);
            let create_sess = nv_fn!(0x0694D52E, extern "C" fn(*mut *mut c_void) -> i32);
            let load_set = nv_fn!(0x375DBD6B, extern "C" fn(*mut c_void) -> i32);
            let enum_prof = nv_fn!(0xBC371EE0, extern "C" fn(*mut c_void, u32, *mut *mut c_void) -> i32);
            let get_prof = nv_fn!(0x61CD6FD6, extern "C" fn(*mut c_void, *mut c_void, *mut NvDrsProfile) -> i32);
            let dest_sess = nv_fn!(0xDAD9CFF8, extern "C" fn(*mut c_void) -> i32);

            if init() != 0 {
                return Vec::new();
            }
            let mut sess: *mut c_void = std::ptr::null_mut();
            if create_sess(&mut sess) != 0 || sess.is_null() {
                return Vec::new();
            }
            let mut out = Vec::new();
            if load_set(sess) == 0 {
                let mut idx: u32 = 0;
                loop {
                    let mut h_prof: *mut c_void = std::ptr::null_mut();
                    if enum_prof(sess, idx, &mut h_prof) != 0 || h_prof.is_null() {
                        break;
                    }
                    let mut prof: NvDrsProfile = zeroed();
                    prof.version = (1 << 16) | (size_of::<NvDrsProfile>() as u32);
                    if get_prof(sess, h_prof, &mut prof) == 0 {
                        let end = prof.profile_name.iter().position(|&c| c == 0).unwrap_or(prof.profile_name.len());
                        let name = String::from_utf16_lossy(&prof.profile_name[..end]).trim().to_string();
                        if !name.is_empty() {
                            out.push(name);
                        }
                    }
                    idx += 1;
                }
            }
            let _ = dest_sess(sess);
            out.sort_by_key(|a| a.to_ascii_lowercase());
            out.dedup();
            out
        })();
        let _ = FreeLibrary(hmod);
        list
    }
}

/// Find the first executable name inside an existing NVIDIA DRS profile, if any.
fn find_first_exe_in_profile(profile_name: &str) -> Option<String> {
    use std::ffi::c_void;
    use std::mem::{size_of, transmute, zeroed};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::FreeLibrary;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    #[repr(C)]
    struct NvDrsApplicationV1 {
        version: u32,
        is_predefined: u32,
        app_name: [u16; 2048],
        user_friendly_name: [u16; 2048],
        launcher: [u16; 2048],
    }

    unsafe {
        let dll_w: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
        let Ok(hmod) = LoadLibraryW(PCWSTR(dll_w.as_ptr())) else {
            return None;
        };
        let found = (|| -> Option<String> {
            let qi_addr = GetProcAddress(hmod, windows::core::s!("nvapi_QueryInterface"))?;
            let qi: extern "C" fn(u32) -> *const c_void = transmute(qi_addr);
            macro_rules! nv_fn {
                ($id:expr, $ty:ty) => {{
                    let p = qi($id);
                    if p.is_null() {
                        return None;
                    }
                    transmute::<*const c_void, $ty>(p)
                }};
            }

            let init = nv_fn!(0x0150E828, extern "C" fn() -> i32);
            let create_sess = nv_fn!(0x0694D52E, extern "C" fn(*mut *mut c_void) -> i32);
            let load_set = nv_fn!(0x375DBD6B, extern "C" fn(*mut c_void) -> i32);
            let find_prof = nv_fn!(0x7E4A9A0B, extern "C" fn(*mut c_void, *const u16, *mut *mut c_void) -> i32);
            let enum_apps = nv_fn!(
                0x7FA2173A,
                extern "C" fn(*mut c_void, *mut c_void, u32, *mut u32, *mut NvDrsApplicationV1) -> i32
            );
            let dest_sess = nv_fn!(0xDAD9CFF8, extern "C" fn(*mut c_void) -> i32);

            if init() != 0 {
                return None;
            }
            let mut sess: *mut c_void = std::ptr::null_mut();
            if create_sess(&mut sess) != 0 || sess.is_null() {
                return None;
            }
            let mut out = None;
            if load_set(sess) == 0 {
                let prof_w: Vec<u16> = profile_name.encode_utf16().chain(std::iter::once(0)).collect();
                let mut h_prof: *mut c_void = std::ptr::null_mut();
                if find_prof(sess, prof_w.as_ptr(), &mut h_prof) == 0 && !h_prof.is_null() {
                    let mut count: u32 = 1;
                    let mut app: NvDrsApplicationV1 = zeroed();
                    app.version = (1 << 16) | (size_of::<NvDrsApplicationV1>() as u32);
                    if enum_apps(sess, h_prof, 0, &mut count, &mut app) == 0 && count > 0 {
                        let end = app.app_name.iter().position(|&c| c == 0).unwrap_or(app.app_name.len());
                        let s = String::from_utf16_lossy(&app.app_name[..end]).trim().to_string();
                        if !s.is_empty() {
                            out = Some(s);
                        }
                    }
                }
            }
            let _ = dest_sess(sess);
            out
        })();
        let _ = FreeLibrary(hmod);
        found
    }
}

pub fn query_overlay_status(name_input: &str) -> String {
    let q = name_input.trim().to_ascii_lowercase();
    if q.is_empty() {
        return "当前状态：未选择程序".into();
    }
    let rules = load_overlay_rules();
    let match_rule = |needle: &str| -> Option<(String, OverlayMode)> {
        let nl = needle.to_ascii_lowercase();
        let n_stem = nl.strip_suffix(".exe").unwrap_or(&nl);
        rules.iter().find_map(|(exe, mode)| {
            let el = exe.to_ascii_lowercase();
            let e_stem = el.strip_suffix(".exe").unwrap_or(&el);
            if el == nl || e_stem == n_stem {
                Some((exe.clone(), *mode))
            } else {
                None
            }
        })
    };
    let matched = match_rule(&q).or_else(|| {
        find_first_exe_in_profile(name_input.trim()).and_then(|exe| match_rule(&exe))
    });
    if let Some((exe, mode)) = matched {
        return match mode {
            OverlayMode::Disable => format!("当前状态：已关闭/禁用覆盖层 ({exe})"),
            OverlayMode::Whitelist => format!("当前状态：已开启/允许覆盖层 ({exe})"),
            OverlayMode::Default => format!("当前状态：默认（跟随全局设置）({exe})"),
        };
    }
    format!("当前状态：未单独设置（跟随全局设置）({name_input})")
}

pub fn apply_overlay_rule(exe_input: &str, mode: OverlayMode, log: Log) -> bool {
    let raw = exe_input.trim().trim_matches('"');
    if raw.is_empty() {
        log("✘ 请先选择或输入目标程序或配置名（例如 LeagueClientUx.exe 或 League of Legends Client）。".into());
        return false;
    }

    let Some(npi) = ensure_npi_downloaded(log) else {
        return false;
    };

    let (profile_name, exe_for_xml, rule_key) = if raw.to_ascii_lowercase().ends_with(".exe") {
        let exe_name = Path::new(raw)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| raw.to_string());
        let stem = exe_name
            .trim_end_matches(".exe")
            .trim_end_matches(".EXE");
        let pname = if let Some(existing) = find_existing_npi_profile(&exe_name) {
            log(format!("▶ 检测到 {exe_name} 已归属官方/现有配置 [{existing}]，将直接写入该配置"));
            existing
        } else {
            format!("OverlayRule_{stem}")
        };
        (pname, Some(exe_name.clone()), exe_name)
    } else {
        let pname = raw.to_string();
        let first_exe = find_first_exe_in_profile(&pname);
        (pname.clone(), first_exe, pname)
    };

    let safe_file_stem: String = profile_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let val = mode.value();

    let exec_block = match exe_for_xml {
        Some(ref ex) => format!(
            "    <Executeables>\r\n      <string>{}</string>\r\n    </Executeables>\r\n",
            xml_escape(ex)
        ),
        None => "    <Executeables />\r\n".to_string(),
    };

    // Exact .nip XML format verified against Orbmu2k/nvidiaProfileInspector source:
    // note the intentional spelling `<Executeables>` required by NPI XmlSerializer.
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n\
<ArrayOfProfile xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\r\n\
  <Profile>\r\n\
    <ProfileName>{}</ProfileName>\r\n\
{exec_block}\
    <Settings>\r\n\
      <ProfileSetting>\r\n\
        <SettingNameInfo>NVIDIA App Overlay - Flags</SettingNameInfo>\r\n\
        <SettingID>{NV_OVERLAY_SETTING_ID}</SettingID>\r\n\
        <SettingValue>{val}</SettingValue>\r\n\
        <ValueType>Dword</ValueType>\r\n\
      </ProfileSetting>\r\n\
    </Settings>\r\n\
  </Profile>\r\n\
</ArrayOfProfile>\r\n",
        xml_escape(&profile_name),
    );

    let nip_path = npi_dir().join(format!("{safe_file_stem}.nip"));
    if let Err(e) = std::fs::write(&nip_path, xml.as_bytes()) {
        log(format!("✘ 写入配置文件失败: {e}"));
        return false;
    }

    log(format!(
        "▶ 通过 nvidiaProfileInspector 设置 {rule_key} -> {} (0x809D5F60 = 0x{val:08X})...",
        mode.label()
    ));

    let t0 = std::time::Instant::now();
    use std::os::windows::process::CommandExt;
    let status = Command::new(&npi)
        .args([
            "-silentImport",
            "-mergeImport",
            &nip_path.to_string_lossy(),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .status();
    let secs = t0.elapsed().as_secs_f64();
    crate::logger::write_trace(
        crate::logger::Level::Cmd,
        &format!("npi {} -silentImport -mergeImport {} elapsed={secs:.2}s", npi.display(), nip_path.display()),
    );

    match status {
        Ok(s) if s.success() => {
            save_overlay_rule(&rule_key, mode);
            log(format!(
                "✔ 已导入合并配置（-silentImport -mergeImport，耗时 {secs:.1}s）：{rule_key} -> {}。若程序正在运行，请重启该程序生效。",
                mode.label()
            ));
            true
        }
        Ok(s) => {
            log(format!(
                "✘ nvidiaProfileInspector 返回退出码 {:?}，请确认已安装 NVIDIA 驱动或点击「打开 NPI」手动导入 {}",
                s.code(),
                nip_path.display()
            ));
            false
        }
        Err(e) => {
            log(format!("✘ 启动 nvidiaProfileInspector 失败: {e}"));
            false
        }
    }
}

/// Scan NVIDIA Profile Inspector profiles directly via nvapi64.dll (fallback to running apps if unavailable).
pub fn scan_running_apps() -> Vec<String> {
    let profiles = enum_npi_profiles();
    if !profiles.is_empty() {
        return profiles;
    }
    let (_, out) = ps(r#"
$set = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
# 1. 运行中的带窗口程序
Get-Process -ErrorAction SilentlyContinue |
  Where-Object { $_.MainWindowTitle -and $_.ProcessName -notin @('explorer','ApplicationFrameHost','TextInputHost','win-optimizer') } |
  ForEach-Object { [void]$set.Add("$($_.ProcessName).exe") }

# 2. 系统中已安装的程序 / 游戏（从卸载项 DisplayIcon 提取主程序 exe）
$roots = @(
  'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
  'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
  'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
)
foreach ($r in $roots) {
  Get-ItemProperty $r -ErrorAction SilentlyContinue | ForEach-Object {
    $icon = [string]$_.DisplayIcon
    if ($icon -match '([^\\/:*?"<>|]+\.exe)') {
      $exe = $Matches[1].Trim()
      if ($exe -notmatch '^(unins|uninstall|setup|install|msiexec|update|updater|crash|helper).*\.exe$') {
        [void]$set.Add($exe)
      }
    }
  }
}
$set | Sort-Object | Select-Object -First 40
"#);
    out.lines()
        .map(|s| s.trim().to_string())
        .filter(|s| s.to_ascii_lowercase().ends_with(".exe") && s.len() > 4)
        .collect()
}

// ---------------------------------------------------------------- 软件 / 文件夹迁移（NTFS 目录连接）

#[derive(Clone, serde::Serialize)]
pub struct MigrateItem {
    pub name: String,
    pub src: String,
    pub size_mb: u64,
    pub is_junction: bool,
    pub target: String,
}

fn is_reparse_point(p: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    std::fs::symlink_metadata(p)
        .map(|m| (m.file_attributes() & 0x0400) != 0)
        .unwrap_or(false)
}

fn dir_size_bytes(dir: &Path, depth: usize) -> u64 {
    use std::os::windows::fs::MetadataExt;
    if depth > 8 || is_reparse_point(dir) {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for e in entries.flatten() {
        let Ok(ft) = e.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_file() {
            if let Ok(meta) = e.metadata() {
                total = total.saturating_add(meta.len());
            }
        } else if ft.is_dir() {
            let p = e.path();
            if let Ok(meta) = std::fs::symlink_metadata(&p) {
                if (meta.file_attributes() & 0x0400) == 0 {
                    total = total.saturating_add(dir_size_bytes(&p, depth + 1));
                }
            }
        }
    }
    total
}

/// 并行计算多个候选目录的大小（显著加速 C 盘多目录扫描）
fn parallel_measure_dirs(cands: Vec<(String, PathBuf, u64)>) -> Vec<MigrateItem> {
    if cands.is_empty() {
        return Vec::new();
    }
    let workers = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 8))
        .unwrap_or(4);
    let idx = std::sync::atomic::AtomicUsize::new(0);
    let out = std::sync::Mutex::new(Vec::new());

    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = idx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= cands.len() {
                    break;
                }
                let (ref label, ref p, min_mb) = cands[i];
                let junc = is_reparse_point(p);
                let target = if junc {
                    std::fs::read_link(p)
                        .map(|t| t.to_string_lossy().trim_start_matches(r"\\?\").to_string())
                        .unwrap_or_else(|_| "已连接".into())
                } else {
                    String::new()
                };
                let size_mb = if junc {
                    0
                } else {
                    dir_size_bytes(p, 0) / (1024 * 1024)
                };
                if !junc && size_mb < min_mb {
                    continue;
                }
                let name = if !junc && min_mb >= 200 {
                    if size_mb >= 5120 {
                        format!("[异常偏大] {label}")
                    } else if size_mb >= 1024 {
                        format!("[偏大] {label}")
                    } else {
                        label.clone()
                    }
                } else {
                    label.clone()
                };
                if let Ok(mut guard) = out.lock() {
                    guard.push(MigrateItem {
                        name,
                        src: p.to_string_lossy().into_owned(),
                        size_mb,
                        is_junction: junc,
                        target,
                    });
                }
            });
        }
    });

    out.into_inner().unwrap_or_default()
}

pub fn default_migrate_root() -> String {
    let drive = crate::apps::find_non_c_fixed_drive();
    format!(r"{drive}\软件迁移")
}

pub fn scan_migrate_candidates() -> Vec<MigrateItem> {
    let user_prof = std::env::var("USERPROFILE").unwrap_or_default();
    let local_app = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let roaming_app = std::env::var("APPDATA").unwrap_or_default();
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into());

    let mut known: Vec<(&str, PathBuf)> = Vec::new();
    if !user_prof.is_empty() {
        known.push(("微信聊天数据 (WeChat Files)", Path::new(&user_prof).join(r"Documents\WeChat Files")));
        known.push(("微信 4.x 数据 (xwechat_files)", Path::new(&user_prof).join(r"Documents\xwechat_files")));
        known.push(("QQ 聊天数据 (Tencent Files)", Path::new(&user_prof).join(r"Documents\Tencent Files")));
    }
    if !local_app.is_empty() {
        known.push(("Discord 程序", Path::new(&local_app).join("Discord")));
        known.push(("KOOK 程序", Path::new(&local_app).join("KOOK")));
        known.push(("罗技 G HUB 缓存", Path::new(&local_app).join("LGHUB")));
    }
    if !roaming_app.is_empty() {
        known.push(("微信配置与缓存 (xwechat)", Path::new(&roaming_app).join(r"Tencent\xwechat")));
        known.push(("QQNT 数据 (Tencent\\QQ)", Path::new(&roaming_app).join(r"Tencent\QQ")));
        known.push(("Discord 缓存", Path::new(&roaming_app).join("discord")));
        known.push(("TeamSpeak 配置", Path::new(&roaming_app).join("TS3Client")));
    }
    known.push(("Steam", Path::new(&pf86).join("Steam")));
    known.push(("WeGame", Path::new(&pf86).join("WeGame")));
    known.push(("WeGame (Tencent)", Path::new(&pf86).join(r"Tencent\WeGame")));
    known.push(("罗技 G HUB", Path::new(&pf).join("LGHUB")));

    let mut seen = std::collections::HashSet::<String>::new();
    let mut cands: Vec<(String, PathBuf, u64)> = Vec::new();

    let mut add_cand = |label: String, p: PathBuf, min_mb: u64| {
        if !p.exists() || !p.is_dir() || is_reparse_point(&p) {
            return;
        }
        let key = p.to_string_lossy().to_ascii_lowercase();
        if seen.insert(key) {
            cands.push((label, p, min_mb));
        }
    };

    for (label, p) in known {
        add_cand(label.to_string(), p, 0);
    }

    // 补充扫描 C 盘常见软件目录中占用 >= 80MB 的文件夹
    let skip_names = [
        "windows", "microsoft", "windowsapps", "common files", "internet explorer",
        "windows defender", "windows media player", "windows nt", "windows security",
        "windows powershell", "packages", "package cache", "temp", "usoshared",
        "rust-optimizer", "win-optimizer", "nvidia corporation", "intel", "amd",
        "realtek", "connecteddevicesplatform", "comms", "d3dscache", "nvidia",
        "application data", "history", "temporary internet files",
    ];
    for root in [pf, pf86, local_app, roaming_app] {
        if root.is_empty() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for e in entries.flatten() {
            let Ok(ft) = e.file_type() else {
                continue;
            };
            if !ft.is_dir() || ft.is_symlink() {
                continue;
            }
            let fname = e.file_name().to_string_lossy().into_owned();
            if fname.starts_with('.') || skip_names.iter().any(|s| fname.eq_ignore_ascii_case(s)) {
                continue;
            }
            add_cand(fname, e.path(), 80);
        }
    }

    let mut items = parallel_measure_dirs(cands);
    items.retain(|it| !it.is_junction);
    items.sort_by_key(|a| std::cmp::Reverse(a.size_mb));
    items.truncate(40);
    items
}

pub fn check_folder_junction_status(path_str: &str) -> String {
    let clean = path_str.trim().trim_end_matches(['\\', '/']);
    if clean.is_empty() {
        return "未选择文件夹".into();
    }
    let p = Path::new(clean);
    if !p.exists() {
        return "路径不存在".into();
    }
    if is_reparse_point(p) {
        let tgt = std::fs::read_link(p)
            .map(|t| t.to_string_lossy().trim_start_matches(r"\\?\").to_string())
            .unwrap_or_else(|_| "未知目标".into());
        format!("已建立目录连接 ➔ {tgt}")
    } else {
        let mb = dir_size_bytes(p, 0) / (1024 * 1024);
        let sz = if mb >= 1024 {
            format!("{:.1} GB", mb as f64 / 1024.0)
        } else {
            format!("{mb} MB")
        };
        format!("未连接（普通文件夹 · {sz}）")
    }
}

// ---------------------------------------------------------------- 系统垃圾与缓存清理
pub fn run_system_cleanup(deep: bool, log: Log) -> String {
    let mode_label = if deep { "深度清理（含旧系统/组件）" } else { "快速清理缓存" };
    log(format!("▶ 开始执行 {mode_label}..."));

    let script = format!(
        r#"
$deep = {deep_flag}
$before = (Get-PSDrive C).Free

function Clean-Dir($path, $label) {{
  if (Test-Path $path) {{
    $items = Get-ChildItem -Path $path -Force -ErrorAction SilentlyContinue
    if ($items) {{
      $items | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
      Write-Output "已清理 $label ($path)"
    }}
  }}
}}

# 1. 临时文件与系统诊断日志
Clean-Dir $env:TEMP '用户临时目录'
Clean-Dir "$env:SystemRoot\Temp" '系统临时目录'
foreach ($logDir in @("$env:SystemRoot\Logs\CBS", "$env:SystemRoot\Logs\DISM", "$env:SystemRoot\Logs\DPX")) {{
  if (Test-Path $logDir) {{
    Get-ChildItem "$logDir\*.log" -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
  }}
}}
Write-Output '已清理 CBS / DISM / DPX 诊断日志'

# 2. 显卡着色器与驱动安装包解压缓存
Clean-Dir (Join-Path $env:LOCALAPPDATA 'D3DSCache') 'DirectX 着色器缓存'
Clean-Dir (Join-Path $env:LOCALAPPDATA 'NVIDIA\DXCache') 'NVIDIA DX 缓存'
Clean-Dir (Join-Path $env:LOCALAPPDATA 'NVIDIA\GLCache') 'NVIDIA GL 缓存'
Clean-Dir "$env:ProgramData\NVIDIA Corporation\Downloader" 'NVIDIA 安装包下载缓存'
Clean-Dir "$env:SystemDrive\NVIDIA\DisplayDriver" 'NVIDIA 驱动解压缓存'

# 3. Windows 错误报告 (WER) 与崩溃转储 (CrashDumps / Minidump)
Clean-Dir "$env:ProgramData\Microsoft\Windows\WER\ReportArchive" '系统错误报告归档'
Clean-Dir "$env:ProgramData\Microsoft\Windows\WER\ReportQueue" '系统错误报告队列'
Clean-Dir (Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\WER\ReportArchive') '用户错误报告归档'
Clean-Dir (Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\WER\ReportQueue') '用户错误报告队列'
Clean-Dir (Join-Path $env:LOCALAPPDATA 'CrashDumps') '程序崩溃转储 (CrashDumps)'
if (Test-Path "$env:SystemRoot\Minidump") {{
  Get-ChildItem "$env:SystemRoot\Minidump\*.dmp" -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
  Write-Output '已清理 Minidump 崩溃转储'
}}
if (Test-Path "$env:SystemRoot\MEMORY.DMP") {{
  Remove-Item "$env:SystemRoot\MEMORY.DMP" -Force -ErrorAction SilentlyContinue
  Write-Output '已清理 MEMORY.DMP 内存转储'
}}

# 4. 网页 / 远程桌面 / Defender 扫描历史缓存
Clean-Dir (Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\INetCache') 'WinINet 网页缓存'
Clean-Dir (Join-Path $env:LOCALAPPDATA 'Microsoft\Terminal Server Client\Cache') '远程桌面缓存'
Clean-Dir "$env:ProgramData\Microsoft\Windows Defender\Scans\History\Results\Quick" 'Defender 扫描历史缓存'
Clean-Dir "$env:ProgramData\Microsoft\Windows Defender\Scans\History\Results\Resource" 'Defender 资源缓存'

# 5. Windows Update 下载缓存
$wuRunning = (Get-Service wuauserv -ErrorAction SilentlyContinue).Status -eq 'Running'
$bitsRunning = (Get-Service bits -ErrorAction SilentlyContinue).Status -eq 'Running'
if ($wuRunning) {{ Stop-Service wuauserv -Force -ErrorAction SilentlyContinue }}
if ($bitsRunning) {{ Stop-Service bits -Force -ErrorAction SilentlyContinue }}
Clean-Dir "$env:SystemRoot\SoftwareDistribution\Download" 'Windows Update 下载缓存'
if ($bitsRunning) {{ Start-Service bits -ErrorAction SilentlyContinue }}
if ($wuRunning) {{ Start-Service wuauserv -ErrorAction SilentlyContinue }}

# 6. 传递优化缓存
try {{
  Delete-DeliveryOptimizationCache -Force -ErrorAction Stop | Out-Null
  Write-Output '已清理 Windows 传递优化缓存'
}} catch {{}}

if ($deep) {{
  # 7. 清空回收站
  try {{
    Clear-RecycleBin -Force -ErrorAction Stop
    Write-Output '已清空回收站'
  }} catch {{}}

  # 8. 缩略图缓存与 Prefetch 预读取缓存
  $thumbDir = Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\Explorer'
  if (Test-Path $thumbDir) {{
    Get-ChildItem "$thumbDir\thumbcache_*.db" -Force -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
    Write-Output '已尝试清理缩略图缓存'
  }}
  if (Test-Path "$env:SystemRoot\Prefetch") {{
    Get-ChildItem "$env:SystemRoot\Prefetch\*.pf" -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
    Write-Output '已清理 Windows 预读取缓存 (Prefetch)'
  }}

  # 9. Chrome 老版本备份与零售演示离线内容
  Clean-Dir "$env:ProgramData\Microsoft\Windows\RetailDemo" '零售演示离线内容'
  foreach ($chromeApp in @(
    (Join-Path $env:LOCALAPPDATA 'Google\Chrome\Application'),
    (Join-Path $env:ProgramFiles 'Google\Chrome\Application'),
    (Join-Path ${{env:ProgramFiles(x86)}} 'Google\Chrome\Application')
  )) {{
    if (Test-Path $chromeApp) {{
      $verDirs = Get-ChildItem $chromeApp -Directory -ErrorAction SilentlyContinue | Where-Object {{ $_.Name -match '^\d+\.\d+\.\d+\.\d+$' }} | Sort-Object {{ [version]$_.Name }} -Descending
      if ($verDirs.Count -gt 1) {{
        $verDirs | Select-Object -Skip 1 | ForEach-Object {{
          Remove-Item $_.FullName -Recurse -Force -ErrorAction SilentlyContinue
          Write-Output "已清理 Chrome 旧版本备份: $($_.FullName)"
        }}
      }}
    }}
  }}

  # 10. 旧系统 Windows.old
  $winOld = "$env:SystemDrive\Windows.old"
  if (Test-Path $winOld) {{
    Write-Output "检测到旧系统目录 $winOld，正在获取权限并清理..."
    & takeown.exe /F $winOld /A /R /D Y 2>&1 | Out-Null
    & icacls.exe $winOld /grant Administrators:F /T /Q 2>&1 | Out-Null
    cmd /c rd /s /q "`"$winOld`"" 2>&1 | Out-Null
    if (-not (Test-Path $winOld)) {{
      Write-Output "已彻底清理旧系统文件 ($winOld)"
    }} else {{
      Write-Output "▲ $winOld 部分文件仍被占用，未能完全删除"
    }}
  }} else {{
    Write-Output '未检测到 Windows.old，跳过'
  }}

  # 11. WinSxS 冗余旧组件清理
  Write-Output '正在清理 WinSxS 冗余旧组件 (DISM /StartComponentCleanup /ResetBase)...'
  $dismOut = & dism.exe /online /Cleanup-Image /StartComponentCleanup /ResetBase 2>&1
  if ($LASTEXITCODE -eq 0) {{
    Write-Output 'WinSxS 旧组件清理完成'
  }} else {{
    $tail = ($dismOut | Select-Object -Last 2) -join ' '
    Write-Output "▲ WinSxS 清理退出码 $LASTEXITCODE : $tail"
  }}
}}

$after = (Get-PSDrive C).Free
$freedMb = [Math]::Max(0, [Math]::Round(($after - $before) / 1MB, 1))
$freedStr = if ($freedMb -ge 1024) {{ "$([Math]::Round($freedMb / 1024, 2)) GB" }} else {{ "$freedMb MB" }}
$freeGb = [Math]::Round($after / 1GB, 1)
Write-Output "CLEAN_SUMMARY:本次共释放约 $freedStr（C 盘当前可用 $freeGb GB）"
"#,
        deep_flag = if deep { "$true" } else { "$false" }
    );

    let (_, out) = ps(&script);
    let mut summary = "清理完成".to_string();
    for line in out.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(s) = t.strip_prefix("CLEAN_SUMMARY:") {
            summary = s.to_string();
            log(format!("✔ {summary}"));
        } else {
            log(format!("  {t}"));
        }
    }
    summary
}

pub fn list_fixed_drives() -> Vec<String> {
    let (_, out) = ps(
        r#"[System.IO.DriveInfo]::GetDrives() | Where-Object { $_.IsReady -and $_.DriveType -eq 'Fixed' } | ForEach-Object { $_.Name.TrimEnd('\').ToUpper() }"#,
    );
    let mut drives: Vec<String> = out
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| s.len() == 2 && s.ends_with(':'))
        .collect();
    if drives.is_empty() {
        let sys = std::env::var("SystemDrive")
            .unwrap_or_else(|_| "C:".into())
            .to_ascii_uppercase();
        drives.push(sys);
    }
    drives
}

/// 按勾选盘符排查非系统必需的大体积文件夹（按真实目录总大小降序）
pub fn scan_drives_bloated_folders(drives: &[String], log: Log) -> Vec<MigrateItem> {
    let sys_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".into())
        .trim_end_matches('\\')
        .to_ascii_uppercase();
    let target_drives: Vec<String> = if drives.is_empty() {
        vec![sys_drive.clone()]
    } else {
        drives
            .iter()
            .map(|d| d.trim().trim_end_matches('\\').to_ascii_uppercase())
            .filter(|d| !d.is_empty())
            .collect()
    };
    log(format!(
        "▶ 正在排查以下盘符的大体积文件夹：{} ...",
        target_drives.join(" ")
    ));
    let user_prof = std::env::var("USERPROFILE").unwrap_or_default();
    let local_app = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let roaming_app = std::env::var("APPDATA").unwrap_or_default();
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| format!(r"{sys_drive}\Program Files"));
    let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| format!(r"{sys_drive}\Program Files (x86)"));
    let prog_data = std::env::var("ProgramData").unwrap_or_else(|_| format!(r"{sys_drive}\ProgramData"));

    let skip_root = [
        "windows", "users", "program files", "program files (x86)", "programdata",
        "recovery", "$recycle.bin", "system volume information", "perflogs",
        "config.msi", "msocache", "onedrivetemp", "documents and settings",
    ];
    let skip_other_root = [
        "windows", "recovery", "$recycle.bin", "system volume information", "perflogs",
        "config.msi", "msocache", "onedrivetemp", "软件迁移", "用户目录",
    ];
    let skip_sub = [
        "windows", "microsoft", "windowsapps", "common files", "internet explorer",
        "windows defender", "windows media player", "windows nt", "windows security",
        "windows powershell", "packages", "package cache", "temp", "usoshared",
        "nvidia corporation", "intel", "amd", "realtek", "connecteddevicesplatform",
        "comms", "d3dscache", "nvidia", "rust-optimizer", "win-optimizer",
        "application data", "history", "temporary internet files", "appdata",
    ];

    let mut seen = std::collections::HashSet::<String>::new();
    let mut cands: Vec<(String, PathBuf, u64)> = Vec::new();

    let scan_dir = |parent: &str, excludes: &[&str], min_mb: u64, seen: &mut std::collections::HashSet<String>, cands: &mut Vec<(String, PathBuf, u64)>| {
        if parent.is_empty() {
            return;
        }
        let Ok(entries) = std::fs::read_dir(parent) else {
            return;
        };
        for e in entries.flatten() {
            let Ok(ft) = e.file_type() else {
                continue;
            };
            if !ft.is_dir() || ft.is_symlink() {
                continue;
            }
            let p = e.path();
            if is_reparse_point(&p) {
                continue;
            }
            let fname = e.file_name().to_string_lossy().into_owned();
            if fname.starts_with('.') || excludes.iter().any(|x| fname.eq_ignore_ascii_case(x)) {
                continue;
            }
            let key = p.to_string_lossy().to_ascii_lowercase();
            if seen.insert(key) {
                cands.push((fname, p, min_mb));
            }
        }
    };

    for drv in &target_drives {
        let root = format!(r"{drv}\");
        if drv == &sys_drive {
            scan_dir(&root, &skip_root, 200, &mut seen, &mut cands);
            scan_dir(&pf, &skip_sub, 300, &mut seen, &mut cands);
            scan_dir(&pf86, &skip_sub, 300, &mut seen, &mut cands);
            scan_dir(&prog_data, &skip_sub, 300, &mut seen, &mut cands);
            scan_dir(&user_prof, &skip_sub, 300, &mut seen, &mut cands);
            scan_dir(&local_app, &skip_sub, 300, &mut seen, &mut cands);
            scan_dir(&roaming_app, &skip_sub, 300, &mut seen, &mut cands);
        } else {
            scan_dir(&root, &skip_other_root, 200, &mut seen, &mut cands);
        }
    }

    let mut items = parallel_measure_dirs(cands);
    items.sort_by_key(|a| std::cmp::Reverse(a.size_mb));
    items.truncate(40);

    if items.is_empty() {
        log("  未发现超过 200 MB 的可排查大文件夹。".into());
    } else {
        log(format!("✔ 共发现 {} 个较大文件夹（已同步到列表）：", items.len()));
        for it in items.iter().take(12) {
            let sz = if it.size_mb >= 1024 {
                format!("{:.1} GB", it.size_mb as f64 / 1024.0)
            } else {
                format!("{} MB", it.size_mb)
            };
            log(format!("  {sz:>8}  {}  ({})", it.name, it.src));
        }
    }
    items
}

fn is_protected_system_path(p: &Path) -> bool {
    let norm = p
        .to_string_lossy()
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    if norm.len() <= 2 && norm.ends_with(':') {
        return true;
    }
    let sys_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".into())
        .to_ascii_lowercase();
    let user_prof = std::env::var("USERPROFILE").unwrap_or_default().to_ascii_lowercase();
    let local_app = std::env::var("LOCALAPPDATA").unwrap_or_default().to_ascii_lowercase();
    let roaming_app = std::env::var("APPDATA").unwrap_or_default().to_ascii_lowercase();
    let protected = [
        format!("{sys_drive}\\windows"),
        format!("{sys_drive}\\users"),
        format!("{sys_drive}\\program files"),
        format!("{sys_drive}\\program files (x86)"),
        format!("{sys_drive}\\programdata"),
        user_prof,
        local_app,
        roaming_app,
        format!("{sys_drive}\\users\\public"),
    ];
    protected.iter().any(|x| !x.is_empty() && norm == *x)
}

pub fn migrate_folder_with_junction(src_str: &str, dest_parent_str: &str, log: Log) -> bool {
    let src_clean = src_str.trim().trim_end_matches(['\\', '/']);
    let dest_parent_clean = dest_parent_str.trim().trim_end_matches(['\\', '/']);
    if src_clean.is_empty() || dest_parent_clean.is_empty() {
        log("✘ 请先选择源文件夹和目标目录。".into());
        return false;
    }
    let src = Path::new(src_clean);
    if !src.exists() || !src.is_dir() {
        log(format!("✘ 源文件夹不存在: {src_clean}"));
        return false;
    }
    if is_protected_system_path(src) {
        log(format!("✘ 安全拦截：禁止迁移系统关键目录 ({src_clean})"));
        return false;
    }
    if is_reparse_point(src) {
        log(format!("⊘ {src_clean} 已经是目录连接，无需重复迁移。"));
        return true;
    }
    let Some(folder_name) = src.file_name().and_then(|n| n.to_str()) else {
        log("✘ 无法解析源文件夹名称。".into());
        return false;
    };
    let dest = Path::new(dest_parent_clean).join(folder_name);
    let dest_str = dest.to_string_lossy().into_owned();
    if dest_str.eq_ignore_ascii_case(src_clean) {
        log("✘ 目标路径与源路径相同，已取消。".into());
        return false;
    }
    if dest_str
        .to_ascii_lowercase()
        .starts_with(&format!("{}\\", src_clean.to_ascii_lowercase()))
    {
        log("✘ 目标路径不能位于源文件夹内部。".into());
        return false;
    }
    if dest.exists() {
        if dest.is_dir() {
            log(format!("▶ 目标目录已存在同名文件夹，将直接覆盖写入: {dest_str}"));
        } else {
            let _ = std::fs::remove_file(&dest);
        }
    }
    if let Err(e) = std::fs::create_dir_all(&dest) {
        log(format!("✘ 创建目标目录失败: {e}"));
        return false;
    }

    log(format!("▶ 开始迁移：{src_clean} ➔ {dest_str}"));
    use std::os::windows::process::CommandExt;
    let status = Command::new("robocopy.exe")
        .args([
            src_clean,
            &dest_str,
            "/E",
            "/MOVE",
            "/IS",
            "/IT",
            "/MT:16",
            "/COPY:DAT",
            "/R:1",
            "/W:1",
            "/NFL",
            "/NDL",
            "/NJH",
            "/NJS",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status();

    let code = status.as_ref().ok().and_then(|s| s.code()).unwrap_or(16);
    if code >= 8 {
        log(format!(
            "✘ robocopy 迁移未完全成功 (退出码 {code})：部分文件可能正被对应软件占用，请先完全退出该软件后再试。"
        ));
        return false;
    }

    if src.exists() {
        if let Err(e) = std::fs::remove_dir(src) {
            log(format!(
                "✘ 原目录仍有残留文件无法移除 ({e})，请先关闭占用程序后重试，暂未建立目录连接。"
            ));
            return false;
        }
    }

    let mk = Command::new("cmd.exe")
        .args(["/c", "mklink", "/J", src_clean, &dest_str])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match mk {
        Ok(o) if o.status.success() => {
            log(format!("✔ 迁移并建立目录连接完成: {src_clean} ➔ {dest_str}"));
            true
        }
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            log(format!("✘ 创建目录连接失败: {err}（文件已安全迁移至 {dest_str}）"));
            false
        }
        Err(e) => {
            log(format!("✘ 启动 mklink 失败: {e}"));
            false
        }
    }
}

fn read_pe_machine(path: &Path) -> Result<u16, &'static str> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).map_err(|_| "unreadable")?;
    let mut dos = [0u8; 64];
    if f.read_exact(&mut dos).is_err() || &dos[0..2] != b"MZ" {
        return Err("无效 MZ 文件头");
    }
    let lfanew = u32::from_le_bytes([dos[60], dos[61], dos[62], dos[63]]) as u64;
    if !(64..=1024 * 1024).contains(&lfanew) {
        return Err("无效 PE 偏移");
    }
    f.seek(SeekFrom::Start(lfanew)).map_err(|_| "PE 偏移越界")?;
    let mut pe = [0u8; 6];
    if f.read_exact(&mut pe).is_err() || &pe[0..4] != b"PE\0\0" {
        return Err("无效 PE 签名");
    }
    Ok(u16::from_le_bytes([pe[4], pe[5]]))
}

fn is_target_runtime_dll(lower_name: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "d3dx9_",
        "d3dx10_",
        "d3dx11_",
        "d3dcompiler_",
        "d3dcsx_",
        "xinput1_",
        "xaudio2_",
        "xapofx1_",
        "x3daudio1_",
        "xactengine",
    ];
    const EXACT: &[&str] = &[
        "xinput9_1_0.dll",
        "msvcr80.dll",
        "msvcp80.dll",
        "msvcr90.dll",
        "msvcp90.dll",
        "msvcr100.dll",
        "msvcp100.dll",
        "msvcr110.dll",
        "msvcp110.dll",
        "msvcr120.dll",
        "msvcp120.dll",
        "vcruntime140.dll",
        "vcruntime140_1.dll",
        "msvcp140.dll",
        "concrt140.dll",
        "vcomp140.dll",
    ];
    if !lower_name.ends_with(".dll") {
        return false;
    }
    PREFIXES.iter().any(|p| lower_name.starts_with(p)) || EXACT.contains(&lower_name)
}

fn verify_and_clean_bad_runtime_dlls(log: Log) -> usize {
    let t0 = std::time::Instant::now();
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let targets = [
        (Path::new(&sysroot).join("System32"), 0x8664u16, "64位 (System32)"),
        (Path::new(&sysroot).join("SysWOW64"), 0x014Cu16, "32位 (SysWOW64)"),
    ];
    let mut checked = 0usize;
    let mut cleaned = 0usize;

    for (dir, expected_machine, label) in targets {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            if !is_target_runtime_dll(&name) {
                continue;
            }
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            checked += 1;
            match read_pe_machine(&p) {
                Ok(m) if m == expected_machine => {}
                Ok(m) => {
                    let actual = match m {
                        0x8664 => "64位",
                        0x014C => "32位",
                        _ => "未知架构",
                    };
                    log(format!(
                        "  ⚠ 发现位数错位 DLL（应为{label}，实际为{actual}）：{}",
                        p.display()
                    ));
                    if std::fs::remove_file(&p).is_ok() {
                        cleaned += 1;
                        log(format!("    已移除错位文件，准备重装修复：{}", p.display()));
                    }
                }
                Err("unreadable") => {}
                Err(reason) => {
                    log(format!("  ⚠ 发现损坏 DLL（{reason}）：{}", p.display()));
                    if std::fs::remove_file(&p).is_ok() {
                        cleaned += 1;
                        log(format!("    已移除损坏文件，准备重装修复：{}", p.display()));
                    }
                }
            }
        }
    }

    let ms = t0.elapsed().as_millis();
    if cleaned == 0 {
        log(format!("✔ Rust PE 校验完成：共检测 {checked} 个 DX/VC++ DLL，未发现错位或损坏（耗时 {ms} ms）"));
    } else {
        log(format!("✔ Rust PE 校验完成：共检测 {checked} 个 DLL，已清理 {cleaned} 个异常文件（耗时 {ms} ms）"));
    }
    cleaned
}

// ---------------------------------------------------------------- 运行库 / 全套 DirectX + SFC 强制修复
/// Exact DirectX DLL list aligned with DirectXRepairEnhanced's DirectXCatalog.
fn standard_dx_dll_names() -> Vec<String> {
    let mut files = Vec::with_capacity(64);
    for i in 24..=43 {
        files.push(format!("d3dx9_{i}.dll"));
    }
    for i in 33..=43 {
        files.push(format!("d3dx10_{i}.dll"));
    }
    files.push("d3dx11_42.dll".into());
    files.push("d3dx11_43.dll".into());
    for i in 33..=43 {
        files.push(format!("D3DCompiler_{i}.dll"));
    }
    files.push("D3DCompiler_47.dll".into());
    files.push("d3dcsx_42.dll".into());
    files.push("d3dcsx_43.dll".into());
    for i in 1..=4 {
        files.push(format!("xinput1_{i}.dll"));
    }
    files.push("xinput9_1_0.dll".into());
    for i in 0..=7 {
        files.push(format!("XAudio2_{i}.dll"));
    }
    for i in 1..=5 {
        files.push(format!("XAPOFX1_{i}.dll"));
    }
    for i in 0..=7 {
        files.push(format!("xactengine3_{i}.dll"));
    }
    files
}

fn find_missing_dx_dlls() -> Vec<(String, PathBuf, u16)> {
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let targets = [
        (Path::new(&sysroot).join("System32"), 0x8664u16),
        (Path::new(&sysroot).join("SysWOW64"), 0x014Cu16),
    ];
    let names = standard_dx_dll_names();
    let mut missing = Vec::new();
    for (dir, expected_arch) in targets {
        if !dir.exists() {
            continue;
        }
        for name in &names {
            let p = dir.join(name);
            let ok = p.exists() && matches!(read_pe_machine(&p), Ok(m) if m == expected_arch);
            if !ok {
                missing.push((name.clone(), dir.clone(), expected_arch));
            }
        }
    }
    missing
}

fn cab_priority(cab_name: &str, base_token: &str, short_token: &str) -> u8 {
    let cn = cab_name.to_ascii_lowercase();
    if cn.contains(&base_token.to_ascii_lowercase()) {
        3
    } else if cn.contains(&short_token.to_ascii_lowercase()) {
        2
    } else {
        1
    }
}

fn fallback_extract_dx_dlls(extract_dir: &Path, log: Log) {
    let missing = find_missing_dx_dlls();
    if missing.is_empty() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(extract_dir) else {
        return;
    };
    let all_cabs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x.eq_ignore_ascii_case("cab")).unwrap_or(false))
        .collect();
    if all_cabs.is_empty() {
        return;
    }

    let tmp_cab = extract_dir.join("_cab_fallback");
    let _ = std::fs::create_dir_all(&tmp_cab);
    use std::os::windows::process::CommandExt;

    for (dll_name, target_dir, expected_arch) in missing {
        let suffix = if expected_arch == 0x8664 { "_x64.cab" } else { "_x86.cab" };
        let base_token = dll_name.trim_end_matches(".dll");
        let short_token = base_token.split('_').next().unwrap_or(base_token);
        let mut cabs: Vec<&PathBuf> = all_cabs
            .iter()
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| s.to_ascii_lowercase().ends_with(suffix))
                    .unwrap_or(false)
            })
            .collect();
        cabs.sort_by_key(|p| {
            let nm = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            std::cmp::Reverse(cab_priority(nm, base_token, short_token))
        });

        let extracted = tmp_cab.join(&dll_name);
        for cab in cabs {
            let _ = std::fs::remove_file(&extracted);
            let f_arg = format!("-F:{dll_name}");
            let _ = Command::new("expand.exe")
                .args([
                    cab.to_string_lossy().as_ref(),
                    &f_arg,
                    tmp_cab.to_string_lossy().as_ref(),
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            if !extracted.exists() {
                continue;
            }
            if !matches!(read_pe_machine(&extracted), Ok(m) if m == expected_arch) {
                continue;
            }
            let dest = target_dir.join(&dll_name);
            if std::fs::copy(&extracted, &dest).is_ok() {
                let arch_label = if expected_arch == 0x8664 { "x64" } else { "x86" };
                let cab_name = cab.file_name().unwrap_or_default().to_string_lossy();
                log(format!("  [CAB兜底] 已从 {cab_name} 提取并覆盖修复 {dll_name} ({arch_label})"));
                break;
            }
        }
    }
    let _ = std::fs::remove_dir_all(&tmp_cab);
}

fn check_and_repair_dx_registry(log: Log) {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY, KEY_WRITE,
        REG_BINARY, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
    };

    let subkey_w: Vec<u16> = r"SOFTWARE\Microsoft\DirectX"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let ver_name: Vec<u16> = "Version".encode_utf16().chain(std::iter::once(0)).collect();
    let inst_name: Vec<u16> = "InstalledVersion"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let fallback_ver: Vec<u16> = "4.09.00.0904"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let fallback_installed: [u8; 8] = [0x00, 0x00, 0x00, 0x09, 0x00, 0x00, 0x00, 0x00];

    for (label, flag) in [("64-bit", KEY_WOW64_64KEY), ("32-bit", KEY_WOW64_32KEY)] {
        let mut hkey = HKEY::default();
        let res = unsafe {
            RegCreateKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(subkey_w.as_ptr()),
                0,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_READ | KEY_WRITE | flag,
                None,
                &mut hkey,
                None,
            )
        };
        if res.is_err() {
            log(format!("  [DX注册表] 无法打开/创建 ({label}) SOFTWARE\\Microsoft\\DirectX"));
            continue;
        }

        let mut buf = [0u16; 128];
        let mut bytes = (buf.len() * 2) as u32;
        let mut ty = REG_VALUE_TYPE::default();
        let ver_ok = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(ver_name.as_ptr()),
                None,
                Some(&mut ty),
                Some(buf.as_mut_ptr() as *mut _),
                Some(&mut bytes),
            )
        }
        .is_ok()
            && ty == REG_SZ
            && {
                let chars = (bytes as usize / 2).saturating_sub(1);
                String::from_utf16_lossy(&buf[..chars]).starts_with("4.09.")
            };

        if !ver_ok {
            let data = unsafe {
                std::slice::from_raw_parts(
                    fallback_ver.as_ptr() as *const u8,
                    fallback_ver.len() * 2,
                )
            };
            if unsafe { RegSetValueExW(hkey, PCWSTR(ver_name.as_ptr()), 0, REG_SZ, Some(data)) }.is_ok() {
                log(format!("  [DX注册表] 已修复 ({label}) Version -> 4.09.00.0904"));
            }
        }

        let mut ibuf = [0u8; 32];
        let mut ibytes = ibuf.len() as u32;
        let mut ity = REG_VALUE_TYPE::default();
        let inst_ok = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(inst_name.as_ptr()),
                None,
                Some(&mut ity),
                Some(ibuf.as_mut_ptr()),
                Some(&mut ibytes),
            )
        }
        .is_ok()
            && ity == REG_BINARY
            && ibytes >= 8;

        if !inst_ok {
            if unsafe {
                RegSetValueExW(
                    hkey,
                    PCWSTR(inst_name.as_ptr()),
                    0,
                    REG_BINARY,
                    Some(&fallback_installed),
                )
            }
            .is_ok()
            {
                log(format!("  [DX注册表] 已修复 ({label}) InstalledVersion"));
            }
        }

        unsafe {
            let _ = RegCloseKey(hkey);
        }
    }
}

pub(crate) fn download_and_run_full_dx(log: Log) -> bool {
    let dx_url = "https://download.microsoft.com/download/8/4/A/84A35BF1-DAFE-4AE8-82AF-AD2AE20B6B14/directx_Jun2010_redist.exe";
    let tmp = crate::tasks::temp_dir().join("dx_full_repair");
    let _ = std::fs::create_dir_all(&tmp);
    let redist_exe = tmp.join("directx_Jun2010_redist.exe");
    let extract_dir = tmp.join("extracted");
    let _ = std::fs::create_dir_all(&extract_dir);

    log("▶ 正在后台下载微软官方完整 DirectX 安装包（约 95 MB，含 2005-2010 全版本 DLL）…".into());
    let dx_ok = if crate::tasks::download(log, dx_url, &redist_exe, None) {
        log("▶ 正在静默解压 DirectX 安装包…".into());
        use std::os::windows::process::CommandExt;
        let t_arg = format!("/T:{}", extract_dir.to_string_lossy());
        let ex_status = Command::new(&redist_exe)
            .args(["/Q", &t_arg])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        let dxsetup = extract_dir.join("DXSETUP.exe");
        if ex_status.map(|s| s.success()).unwrap_or(false) && dxsetup.exists() {
            log("▶ 正在运行完整版 DXSETUP.exe /silent 覆盖修复全部 DirectX DLL…".into());
            let ok = crate::tasks::run_installer(log, &dxsetup, &["/silent"], "完整版 DirectX June 2010");
            fallback_extract_dx_dlls(&extract_dir, log);
            ok
        } else {
            log("✘ 解压 DirectX 安装包失败。".into());
            false
        }
    } else {
        log("✘ 下载完整 DirectX 官方包失败，请检查网络连接。".into());
        false
    };
    check_and_repair_dx_registry(log);
    let _ = std::fs::remove_dir_all(&tmp);
    dx_ok
}

pub fn smart_repair_dx_and_vc(log: Log) -> String {
    log("▶ 开始执行智能校验修复（联网下载，对齐 运行库修复.zip：仅修复缺失/错位/损坏项）…".into());
    let cleaned = verify_and_clean_bad_runtime_dlls(log);
    crate::tasks::repair_vc_runtimes_online(true, log);

    let missing_dx = find_missing_dx_dlls();
    let dx_ok = if !missing_dx.is_empty() {
        log(format!(
            "  检测到 {} 个 DirectX DLL 缺失/异常，自动下载官方完整版 DirectX 补全（含 CAB 兜底）…",
            missing_dx.len()
        ));
        download_and_run_full_dx(log)
    } else {
        check_and_repair_dx_registry(log);
        log("✔ DirectX 完整清单 DLL 均完好，无需重复下载安装".into());
        true
    };

    if dx_ok {
        if cleaned > 0 {
            format!("✔ 智能修复完成：已清理并重装 {cleaned} 个异常 DLL，运行库均已就绪")
        } else {
            "✔ 智能校验完成：所有 DX 与 VC++ 运行库均已就绪".into()
        }
    } else {
        "▲ VC++ 缺失项已处理，但 DirectX 修复未完全成功（请查看日志）".into()
    }
}

pub fn force_repair_full_dx_and_vc(log: Log) -> String {
    log("▶ 开始执行完整全量修复（DLL 校验 + 联网 VC++ 2005-2022 + 完整 DirectX）…".into());
    verify_and_clean_bad_runtime_dlls(log);
    crate::tasks::repair_vc_runtimes_online(false, log);
    let dx_ok = download_and_run_full_dx(log);
    if dx_ok {
        let msg = "✔ 完整全量修复完成：已重装修复全部 VC++ 与完整 DirectX（2005-2010）组件";
        log(msg.into());
        msg.into()
    } else {
        let msg = "▲ VC++ 已修复，但完整 DirectX 下载或安装未完成（请查看日志）";
        log(msg.into());
        msg.into()
    }
}

pub fn run_sfc_scan(log: Log) -> String {
    log("▶ 正在运行 Windows 系统文件检查与修复 (sfc /scannow)，可能需要几分钟…".into());
    let (ok, out) = run_capture("sfc.exe", &["/scannow"]);
    let cleaned: String = out
        .chars()
        .filter(|&c| c != '\0')
        .collect();
    for line in cleaned.lines().map(str::trim).filter(|l| !l.is_empty()) {
        log(format!("  {line}"));
    }
    if ok {
        "✔ 系统文件扫描与修复 (SFC) 完成，详情见日志".into()
    } else {
        "▲ SFC 扫描完成或需要重启后生效，详情见日志".into()
    }
}

// ---------------------------------------------------------------- 内置透明任务栏工具
pub fn transparent_taskbar_dir() -> PathBuf {
    let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    let dir = Path::new(&base).join("rust-optimizer").join("tools");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn launch_transparent_taskbar(log: Log) -> String {
    if payload::TRANSPARENT_TASKBAR.is_empty() {
        let msg = "✘ 内置透明任务栏程序缺失（构建时未放入 payloads/TransparentTaskbar.exe）";
        log(msg.into());
        return msg.into();
    }
    let dir = transparent_taskbar_dir();
    let exe = dir.join("TransparentTaskbar.exe");
    if !exe.exists() {
        let Ok(raw) = zstd::bulk::decompress(payload::TRANSPARENT_TASKBAR, 64_000_000) else {
            let msg = "✘ 解压内置 TransparentTaskbar.exe 失败";
            log(msg.into());
            return msg.into();
        };
        if let Err(e) = std::fs::write(&exe, raw) {
            let msg = format!("✘ 写入 TransparentTaskbar.exe 失败: {e}");
            log(msg.clone());
            return msg;
        }
    }
    match Command::new(&exe).current_dir(&dir).spawn() {
        Ok(_) => {
            let msg = format!("✔ 已启动透明任务栏：{}", exe.display());
            log(msg.clone());
            msg
        }
        Err(e) => {
            let msg = format!("✘ 启动透明任务栏失败: {e}");
            log(msg.clone());
            msg
        }
    }
}

pub fn stop_transparent_taskbar(log: Log) -> String {
    use std::os::windows::process::CommandExt;
    let _ = Command::new("taskkill.exe")
        .args(["/F", "/IM", "TransparentTaskbar.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let msg = "✔ 已尝试结束 TransparentTaskbar.exe 进程";
    log(msg.into());
    msg.into()
}

pub fn open_transparent_taskbar_folder(log: Log) {
    let dir = transparent_taskbar_dir();
    let _ = Command::new("explorer.exe").arg(&dir).spawn();
    log(format!("已打开透明任务栏目录: {}", dir.display()));
}

// ---------------------------------------------------------------- 内置 DDU 驱动卸载工具
pub fn launch_ddu(log: Log) -> String {
    if payload::DDU_EXE.is_empty() {
        let msg = "✘ 内置 DDU 安装包缺失（构建时未放入 payloads/DDU_v18.1.6.4.exe）";
        log(msg.into());
        return msg.into();
    }
    let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    let dir = Path::new(&base).join("rust-optimizer").join("ddu");
    let _ = std::fs::create_dir_all(&dir);
    let exe = dir.join("DDU v18.1.6.4.exe");
    if !exe.exists() {
        let Ok(raw) = zstd::bulk::decompress(payload::DDU_EXE, 128_000_000) else {
            let msg = "✘ 解压内置 DDU 失败";
            log(msg.into());
            return msg.into();
        };
        if let Err(e) = std::fs::write(&exe, raw) {
            let msg = format!("✘ 写入 DDU 失败: {e}");
            log(msg.clone());
            return msg;
        }
    }
    match Command::new(&exe).current_dir(&dir).spawn() {
        Ok(_) => {
            let msg = format!(
                "✔ 已启动 DDU v18.1.6.4（{}）。提示：彻底卸载显卡驱动建议进入 Windows 安全模式运行。",
                exe.display()
            );
            log(msg.clone());
            msg
        }
        Err(e) => {
            let msg = format!("✘ 启动 DDU 失败: {e}");
            log(msg.clone());
            msg
        }
    }
}

// ---------------------------------------------------------------- 桌面右键不显示 NVIDIA 控制面板静默修复
pub fn repair_nvidia_control_panel(log: Log) -> String {
    log("▶ 开始静默修复桌面右键 NVIDIA 控制面板…".into());

    // 1. 确保 NVIDIA Display Container 服务设为自动并启动
    let (_, svc_out) = ps(r#"
$svc = Get-Service -Name 'NVDisplay.ContainerLocalSystem' -ErrorAction SilentlyContinue
if ($svc) {
  Set-Service -Name 'NVDisplay.ContainerLocalSystem' -StartupType Automatic -ErrorAction SilentlyContinue
  if ($svc.Status -ne 'Running') {
    Start-Service -Name 'NVDisplay.ContainerLocalSystem' -ErrorAction SilentlyContinue
    Write-Output "已启动 NVDisplay.ContainerLocalSystem 服务"
  } else {
    Write-Output "NVDisplay.ContainerLocalSystem 服务运行正常"
  }
} else {
  Write-Output "▲ 未检测到 NVDisplay.ContainerLocalSystem 服务（可能未安装 NVIDIA 驱动）"
}
"#);
    for line in svc_out.lines().map(str::trim).filter(|l| !l.is_empty()) {
        log(format!("  {line}"));
    }

    // 2. 检测微软商店版 NVIDIA Control Panel 是否已安装
    let (_, pkg_out) = ps(r#"
$p = Get-AppxPackage -AllUsers -Name '*NVIDIAControlPanel*' -ErrorAction SilentlyContinue | Select-Object -First 1
if ($p) {
  Write-Output "INSTALLED|$($p.Version)|$($p.InstallLocation)"
} else {
  Write-Output "MISSING"
}
"#);
    let trimmed = pkg_out.trim();
    if let Some(rest) = trimmed.strip_prefix("INSTALLED|") {
        let mut parts = rest.splitn(2, '|');
        let ver = parts.next().unwrap_or("");
        let loc = parts.next().unwrap_or("");
        log(format!("  检测到已安装 NVIDIA Control Panel (v{ver})，正在静默重新注册外壳扩展…"));
        let loc_esc = loc.replace('\'', "''");
        let _ = ps(&format!(
            r#"
$mf = Join-Path '{loc_esc}' 'AppxManifest.xml'
if (Test-Path $mf) {{
  Add-AppxPackage -DisableDevelopmentMode -Register $mf -ErrorAction SilentlyContinue
}}
Restart-Service -Name 'NVDisplay.ContainerLocalSystem' -Force -ErrorAction SilentlyContinue
"#
        ));
        let msg = format!("✔ NVIDIA Control Panel (v{ver}) 已重新注册并重启显示容器服务");
        log(msg.clone());
        return msg;
    }

    // 3. 未安装 -> 通过 winget 从微软商店静默安装官方包 (9NF8H0H7WMLT)
    log("  未检测到 NVIDIA Control Panel，正在通过 winget 从微软商店静默下载安装…".into());
    let (has_wg, _) = run_capture("where.exe", &["winget.exe"]);
    if has_wg {
        let (ok, out) = run_capture(
            "winget.exe",
            &[
                "install",
                "--id",
                "9NF8H0H7WMLT",
                "--source",
                "msstore",
                "--exact",
                "--accept-source-agreements",
                "--accept-package-agreements",
                "--silent",
            ],
        );
        for line in out.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev() {
            if !line.trim().is_empty() {
                log(format!("  {}", line.trim()));
            }
        }
        if ok {
            let _ = ps("Restart-Service -Name 'NVDisplay.ContainerLocalSystem' -Force -ErrorAction SilentlyContinue");
            let msg = "✔ 已通过微软商店静默安装 NVIDIA Control Panel，右键桌面即可查看";
            log(msg.into());
            return msg.into();
        }
    } else {
        log("  ▲ 未检测到 winget，无法静默从微软商店安装".into());
    }

    // 4. 兜底：拉起微软商店对应页面
    let _ = ps("Start-Process 'ms-windows-store://pdp/?ProductId=9NF8H0H7WMLT'");
    let msg = "▲ 静默安装未完成，已为你打开微软商店 NVIDIA Control Panel 页面，请手动点击获取";
    log(msg.into());
    msg.into()
}

// ---------------------------------------------------------------- 内置 HiBit Uninstaller 软件强行卸载
fn find_hibit_exe() -> Option<PathBuf> {
    let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into());
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let mut cands = vec![
        PathBuf::from(&pf86).join(r"HiBit Uninstaller\HiBitUninstaller.exe"),
        PathBuf::from(&pf).join(r"HiBit Uninstaller\HiBitUninstaller.exe"),
    ];
    for b in b'D'..=b'Z' {
        cands.push(PathBuf::from(format!("{}:\\HiBit Uninstaller\\HiBitUninstaller.exe", b as char)));
    }
    cands.into_iter().find(|p| p.exists())
}

pub fn launch_hibit_uninstaller(log: Log) -> String {
    if let Some(exe) = find_hibit_exe() {
        return match Command::new(&exe).spawn() {
            Ok(_) => {
                let msg = format!("✔ 已启动 HiBit Uninstaller：{}", exe.display());
                log(msg.clone());
                msg
            }
            Err(e) => {
                let msg = format!("✘ 启动 HiBit Uninstaller 失败: {e}");
                log(msg.clone());
                msg
            }
        };
    }

    if payload::HIBIT_SETUP.is_empty() {
        let msg = "✘ 内置 HiBit Uninstaller 安装包缺失（构建时未放入 payloads/HiBitUninstaller-setup-4.0.10.exe）";
        log(msg.into());
        return msg.into();
    }

    let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    let dir = Path::new(&base).join("rust-optimizer").join("hibit");
    let _ = std::fs::create_dir_all(&dir);
    let setup = dir.join("HiBitUninstaller-setup-4.0.10.exe");
    if !setup.exists() {
        let Ok(raw) = zstd::bulk::decompress(payload::HIBIT_SETUP, 64_000_000) else {
            let msg = "✘ 解压内置 HiBit Uninstaller 安装包失败";
            log(msg.into());
            return msg.into();
        };
        if let Err(e) = std::fs::write(&setup, raw) {
            let msg = format!("✘ 写入 HiBit Uninstaller 安装包失败: {e}");
            log(msg.clone());
            return msg;
        }
    }

    log("▶ 未检测到已安装的 HiBit Uninstaller，正在静默安装 v4.0.10…".into());
    use std::os::windows::process::CommandExt;
    let status = Command::new(&setup)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    if status.map(|s| s.success()).unwrap_or(false) {
        if let Some(exe) = find_hibit_exe() {
            let _ = Command::new(&exe).spawn();
            let msg = format!("✔ HiBit Uninstaller 安装完成并已启动：{}", exe.display());
            log(msg.clone());
            return msg;
        }
    }

    // Fallback: launch installer UI so user can complete setup manually
    match Command::new(&setup).spawn() {
        Ok(_) => {
            let msg = format!("▲ 静默安装未完成，已启动安装向导：{}", setup.display());
            log(msg.clone());
            msg
        }
        Err(e) => {
            let msg = format!("✘ 启动 HiBit Uninstaller 安装包失败: {e}");
            log(msg.clone());
            msg
        }
    }
}
