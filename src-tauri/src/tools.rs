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
    dumps.sort_by(|a, b| b.0.cmp(&a.0));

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
    for p in cands {
        if p.exists() {
            return Some(p);
        }
    }
    None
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

pub fn apply_overlay_rule(exe_input: &str, mode: OverlayMode, log: Log) -> bool {
    let raw = exe_input.trim().trim_matches('"');
    if raw.is_empty() {
        log("✘ 请先选择或输入目标程序（例如 game.exe）。".into());
        return false;
    }
    let exe_name = Path::new(raw)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| raw.to_string());
    if !exe_name.to_ascii_lowercase().ends_with(".exe") {
        log("✘ 程序名应以 .exe 结尾（例如 cs2.exe）。".into());
        return false;
    }

    let Some(npi) = ensure_npi_downloaded(log) else {
        return false;
    };

    let stem = exe_name
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE");
    let profile_name = format!("OverlayRule_{stem}");
    let val = mode.value();

    // Exact .nip XML format verified against Orbmu2k/nvidiaProfileInspector source:
    // note the intentional spelling `<Executeables>` required by NPI XmlSerializer.
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n\
<ArrayOfProfile xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\r\n\
  <Profile>\r\n\
    <ProfileName>{}</ProfileName>\r\n\
    <Executeables>\r\n\
      <string>{}</string>\r\n\
    </Executeables>\r\n\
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
        xml_escape(&exe_name),
    );

    let nip_path = npi_dir().join(format!("{profile_name}.nip"));
    if let Err(e) = std::fs::write(&nip_path, xml.as_bytes()) {
        log(format!("✘ 写入配置文件失败: {e}"));
        return false;
    }

    log(format!(
        "▶ 通过 nvidiaProfileInspector 设置 {exe_name} -> {} (0x809D5F60 = 0x{val:08X})...",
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
            save_overlay_rule(&exe_name, mode);
            log(format!(
                "✔ 已导入合并配置（-silentImport -mergeImport，耗时 {secs:.1}s）：{exe_name} -> {}。若程序正在运行，请重启该程序生效。",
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

/// Scan running GUI processes and installed programs so user can quickly pick an exe name.
pub fn scan_running_apps() -> Vec<String> {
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
