//! Official software download & install catalog (22 popular Windows apps).
//! Every URL points directly to the vendor's official CDN or official page.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::tasks::{download_url, open_url, ps, run_capture, temp_dir, Log, CREATE_NO_WINDOW};

pub const APP_COUNT: usize = 22;

pub struct AppEntry {
    pub name: &'static str,
    pub filename: &'static str,
    pub urls: &'static [&'static str],
    /// Optional page to scrape a live `.exe` URL matching `scrape_needle` when
    /// the vendor rotates versioned installer URLs.
    pub scrape_page: Option<(&'static str, &'static str)>,
    /// Optional official winget / Microsoft Store package: `(id, source)`.
    pub winget: Option<(&'static str, &'static str)>,
    pub official_page: &'static str,
    pub silent_args: &'static [&'static str],
    pub detect_subpaths: &'static [&'static str],
    /// 是否为聊天软件（true -> `<非C固定盘>\聊天\<install_folder>` + `\聊天缓存`；false -> `<非C固定盘>\<install_folder>`）
    pub is_chat: bool,
    pub install_folder: &'static str,
}

pub const APPS: [AppEntry; APP_COUNT] = [
    AppEntry {
        name: "微信",
        filename: "WeChatWin.exe",
        urls: &[
            "https://dldir1v6.qq.com/weixin/Universal/Windows/WeChatWin.exe",
            "https://dldir1v6.qq.com/weixin/Universal/Windows/WeChatWin_4.2.2.exe",
            "https://dldir1.qq.com/weixin/Windows/WeChatSetup.exe",
        ],
        scrape_page: None,
        winget: Some(("Tencent.WeChat.Universal", "winget")),
        official_page: "https://pc.weixin.qq.com/",
        silent_args: &["/S"],
        detect_subpaths: &[r"Tencent\Weixin\Weixin.exe", r"Tencent\WeChat\WeChat.exe"],
        is_chat: true,
        install_folder: "Weixin",
    },
    AppEntry {
        name: "QQ",
        filename: "QQ_x64.exe",
        urls: &[
            "https://qqdl.gtimg.cn/qqfile/QQNT/9.9.38/beta/8742bdc3/QQ9.9.38.55173_x64.exe",
        ],
        scrape_page: None,
        winget: Some(("Tencent.QQ.NT", "winget")),
        official_page: "https://im.qq.com/pcqq/index.shtml",
        silent_args: &["/S"],
        detect_subpaths: &[r"Tencent\QQNT\QQ.exe", r"Tencent\QQ\Bin\QQ.exe"],
        is_chat: true,
        install_folder: "QQ",
    },
    AppEntry {
        name: "YY",
        filename: "YYSetup.exe",
        urls: &[
            "https://dl-limit.yystatic.com/4/setup/YYSetup-9.56.0.0-zh-CN.exe",
        ],
        scrape_page: None,
        winget: None,
        official_page: "https://www.yy.com/",
        silent_args: &["/S"],
        detect_subpaths: &[r"duowan\yy-9\YY.exe", r"duowan\yy-8\YY.exe"],
        is_chat: true,
        install_folder: "YY",
    },
    AppEntry {
        name: "KOOK",
        filename: "KOOK_Setup.exe",
        urls: &[],
        scrape_page: None,
        winget: Some(("XP8M8FCMH4424Z", "msstore")),
        official_page: "https://www.kookapp.cn/",
        silent_args: &["/S"],
        detect_subpaths: &[r"KOOK\KOOK.exe"],
        is_chat: true,
        install_folder: "KOOK",
    },
    AppEntry {
        name: "Steam",
        filename: "SteamSetup.exe",
        urls: &["https://cdn.akamai.steamstatic.com/client/installer/SteamSetup.exe"],
        scrape_page: None,
        winget: Some(("Valve.Steam", "winget")),
        official_page: "https://store.steampowered.com/about/",
        silent_args: &["/S"],
        detect_subpaths: &[r"Steam\steam.exe"],
        is_chat: false,
        install_folder: "Steam",
    },
    AppEntry {
        name: "WeGame",
        filename: "WeGameSetup.exe",
        urls: &[],
        scrape_page: None,
        winget: Some(("XP8LZ3XFW0JQLZ", "msstore")),
        official_page: "https://www.wegame.com.cn/",
        silent_args: &["/S"],
        detect_subpaths: &[r"WeGame\wegame.exe", r"Tencent\WeGame\wegame.exe"],
        is_chat: false,
        install_folder: "WeGame",
    },
    AppEntry {
        name: "UU加速器",
        filename: "UU_Setup.exe",
        urls: &["https://adl.netease.com/d/g/uu/c/gw"],
        scrape_page: None,
        winget: Some(("XPFPJJ05D0GJ8S", "msstore")),
        official_page: "https://uu.163.com/",
        silent_args: &["/S"],
        detect_subpaths: &[r"Netease\UU\uu.exe"],
        is_chat: false,
        install_folder: "UU加速器",
    },
    AppEntry {
        name: "雷神加速器",
        filename: "LeiGodSetup.exe",
        urls: &["https://update.leigod.com/soft/channel/LeiGodSetup_guanwang_hd2.exe"],
        scrape_page: None,
        winget: Some(("LeiGod.LeiGodAcc", "winget")),
        official_page: "https://www.leigod.com/",
        silent_args: &["/S"],
        detect_subpaths: &[r"LeiGod_Acc\leigod_launcher.exe"],
        is_chat: false,
        install_folder: "雷神加速器",
    },
    AppEntry {
        name: "奇游加速器",
        filename: "QiYouInstaller.exe",
        urls: &[
            "https://pan.qiyou.cn/6.4.24/QiYouInstaller__20230116_222324_channel1166.exe",
        ],
        scrape_page: Some(("https://www.qiyou.cn/main.js", "qiyou.cn")),
        winget: Some(("XP9M0N7VXN81FZ", "msstore")),
        official_page: "https://www.qiyou.cn/download",
        silent_args: &["/S"],
        detect_subpaths: &[r"Qiyou\Qiyou.exe"],
        is_chat: false,
        install_folder: "奇游加速器",
    },
    AppEntry {
        name: "罗技 G HUB",
        filename: "lghub_installer.exe",
        urls: &["https://download01.logi.com/web/ftp/pub/techsupport/gaming/lghub_installer.exe"],
        scrape_page: None,
        winget: Some(("Logitech.GHUB", "winget")),
        official_page: "https://www.logitechg.com/zh-cn/innovation/g-hub.html",
        silent_args: &["--silent"],
        detect_subpaths: &[r"LGHUB\lghub.exe", r"LGHUB\system_tray\lghub_system_tray.exe"],
        is_chat: false,
        install_folder: "罗技 G HUB",
    },
    AppEntry {
        name: "ToDesk",
        filename: "ToDesk_Setup.exe",
        urls: &["https://dl.todesk.com/windows/ToDesk_Setup.exe"],
        scrape_page: None,
        winget: Some(("Youqu.ToDesk", "winget")),
        official_page: "https://www.todesk.com/download.html",
        silent_args: &["/S"],
        detect_subpaths: &[r"ToDesk\ToDesk.exe"],
        is_chat: false,
        install_folder: "ToDesk",
    },
    AppEntry {
        name: "向日葵",
        filename: "SunloginClient_x64.exe",
        urls: &["https://dw.oray.com/sunlogin/windows/SunloginClient_x64.exe"],
        scrape_page: None,
        winget: None,
        official_page: "https://sunlogin.oray.com/download",
        silent_args: &["/S"],
        detect_subpaths: &[r"Oray\SunLogin\SunloginClient\SunloginClient.exe"],
        is_chat: false,
        install_folder: "向日葵",
    },
    AppEntry {
        name: "Discord",
        filename: "DiscordSetup.exe",
        urls: &[
            "https://discord.com/api/downloads/distributions/app/installers/latest?channel=stable&platform=win&arch=x64",
        ],
        scrape_page: None,
        winget: Some(("Discord.Discord", "winget")),
        official_page: "https://discord.com/download",
        silent_args: &["-s"],
        detect_subpaths: &[r"Discord\Update.exe"],
        is_chat: true,
        install_folder: "Discord",
    },
    AppEntry {
        name: "TeamSpeak",
        filename: "TeamSpeak3-Client-win64-3.6.2.exe",
        urls: &[
            "https://files.teamspeak-services.com/releases/client/3.6.2/TeamSpeak3-Client-win64-3.6.2.exe",
        ],
        scrape_page: None,
        winget: Some(("TeamSpeakSystems.TeamSpeakClient", "winget")),
        official_page: "https://www.teamspeak.com/en/downloads/",
        silent_args: &["/S"],
        detect_subpaths: &[r"TeamSpeak 3 Client\ts3client_win64.exe"],
        is_chat: true,
        install_folder: "TeamSpeak",
    },
    AppEntry {
        name: "微信输入法",
        filename: "WeTypeSetup.exe",
        urls: &[
            "https://download.z.weixin.qq.com/app/win/WeTypeSetup_3.0.4.51_3.exe",
        ],
        scrape_page: Some(("https://z.weixin.qq.com/", "WeTypeSetup")),
        winget: None,
        official_page: "https://z.weixin.qq.com/",
        silent_args: &["/S"],
        detect_subpaths: &[r"Tencent\WeType\WeType.exe", r"WeType\WeType.exe"],
        is_chat: false,
        install_folder: "微信输入法",
    },
    AppEntry {
        name: "搜狗输入法",
        filename: "SogouPinyin.exe",
        urls: &[
            "https://ime-sec.gtimg.com/pc/pinyin_guanwang_16.12.0.7354.exe",
        ],
        scrape_page: Some(("https://shurufa.sogou.com/", "pinyin_guanwang")),
        winget: None,
        official_page: "https://shurufa.sogou.com/",
        silent_args: &["/S"],
        detect_subpaths: &[r"SogouInput\SogouExe.exe"],
        is_chat: false,
        install_folder: "搜狗输入法",
    },
    AppEntry {
        name: "腾讯视频",
        filename: "TencentVideo.exe",
        urls: &[
            "https://dldir1.qq.com/qqtv/TencentVideo11.98.6108.0.exe",
        ],
        scrape_page: None,
        winget: Some(("Tencent.TencentVideo", "winget")),
        official_page: "https://v.qq.com/download.html",
        silent_args: &["/S"],
        detect_subpaths: &[r"Tencent\QQLive\QQLive.exe"],
        is_chat: false,
        install_folder: "腾讯视频",
    },
    AppEntry {
        name: "爱奇艺视频",
        filename: "IQIYIsetup.exe",
        urls: &[
            "https://dl-static.iqiyi.com/hz/IQIYIsetup_w05f.exe",
        ],
        scrape_page: Some(("https://app.iqiyi.com/pc/player/index.html", "IQIYIsetup")),
        winget: None,
        official_page: "https://app.iqiyi.com/pc/player/index.html",
        silent_args: &["/S"],
        detect_subpaths: &[r"IQIYI Video\GeePlayer\QyClient.exe", r"IQIYI Video\LStyle\QyClient.exe"],
        is_chat: false,
        install_folder: "爱奇艺视频",
    },
    AppEntry {
        name: "抖音 PC 版",
        filename: "DouyinSetup.exe",
        urls: &[],
        scrape_page: None,
        winget: Some(("ByteDance.Douyin", "winget")),
        official_page: "https://www.douyin.com/download",
        silent_args: &["/S"],
        detect_subpaths: &[r"ByteDance\Douyin\douyin.exe", r"Douyin\douyin.exe"],
        is_chat: false,
        install_folder: "抖音",
    },
    AppEntry {
        name: "抖音直播伴侣",
        filename: "DouyinLiveCompanion.exe",
        urls: &[],
        scrape_page: None,
        winget: None,
        official_page: "https://streamingtool.douyin.com/",
        silent_args: &["/S"],
        detect_subpaths: &[r"ByteDance\StreamingTool\StreamingTool.exe", r"StreamingTool\StreamingTool.exe"],
        is_chat: false,
        install_folder: "抖音直播伴侣",
    },
    AppEntry {
        name: "虎牙直播",
        filename: "HuyaSetup.exe",
        urls: &[
            "https://download.huya.com/huyapc/install/HuyaAnchorInstall.exe",
        ],
        scrape_page: None,
        winget: Some(("9WZDNCRDFW3V", "msstore")),
        official_page: "https://www.huya.com/download/",
        silent_args: &["/S"],
        detect_subpaths: &[r"HuyaClient\HuyaClient.exe", r"Huya\HuyaClient.exe"],
        is_chat: false,
        install_folder: "虎牙直播",
    },
    AppEntry {
        name: "斗鱼直播",
        filename: "DouyuLiveSetup.exe",
        urls: &[
            "https://sta-op.douyucdn.cn/dypc-client/pkg/Douyu_Live_PC_Client/20261229154957353/DouyuLive_9.2.9.0_Server_1.1.1.4.exe",
        ],
        scrape_page: Some(("https://www.douyu.com/client", "DouyuLive_")),
        winget: None,
        official_page: "https://www.douyu.com/client",
        silent_args: &["/S"],
        detect_subpaths: &[r"DouyuLive\DouyuLive.exe"],
        is_chat: false,
        install_folder: "斗鱼直播",
    },
];

/// Find the first fixed disk other than the system drive (prefers D:, skips C: and removable/USB drives).
/// Cached for the process lifetime so batch installs don't spawn PowerShell repeatedly.
pub(crate) fn find_non_c_fixed_drive() -> String {
    static DRIVE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DRIVE
        .get_or_init(|| {
            let (_, out) = ps(r#"
$sys = $env:SystemDrive.TrimEnd('\').ToUpper()
$fixed = [System.IO.DriveInfo]::GetDrives() | Where-Object {
  $_.IsReady -and $_.DriveType -eq 'Fixed' -and $_.Name.TrimEnd('\').ToUpper() -ne $sys
} | Sort-Object Name
$pick = $fixed | Where-Object { $_.Name.StartsWith('D', [System.StringComparison]::OrdinalIgnoreCase) } | Select-Object -First 1
if (-not $pick) { $pick = $fixed | Select-Object -First 1 }
if ($pick) { $pick.Name.TrimEnd('\') } else { $sys }
"#);
            let d = out.trim().to_string();
            if d.len() >= 2 && d.ends_with(':') {
                d
            } else {
                std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())
            }
        })
        .clone()
}

/// Prepare `<drive>\聊天\<folder>` and `<drive>\聊天缓存` + registry storage paths for chat apps.
fn prepare_chat_paths(app: &AppEntry, folder: &str, log: Log) -> (String, String) {
    let drive = find_non_c_fixed_drive();
    let install_dir = format!(r"{drive}\聊天\{folder}");
    let cache_dir = format!(r"{drive}\聊天缓存");
    let _ = std::fs::create_dir_all(&install_dir);
    let _ = std::fs::create_dir_all(&cache_dir);

    let cache_esc = cache_dir.replace('\'', "''");
    let install_esc = install_dir.replace('\'', "''");
    match app.name {
        "微信" => {
            let wx1 = format!(r"{cache_dir}\WeChat Files");
            let wx2 = format!(r"{cache_dir}\xwechat_files");
            let _ = std::fs::create_dir_all(&wx1);
            let _ = std::fs::create_dir_all(&wx2);
            let wx1_esc = wx1.replace('\'', "''");
            let wx2_esc = wx2.replace('\'', "''");
            let _ = ps(&format!(
                r#"
foreach ($p in 'HKCU:\Software\Tencent\WeChat','HKCU:\Software\Tencent\Weixin') {{
  New-Item -Path $p -Force | Out-Null
  Set-ItemProperty -Path $p -Name 'FileSavePath' -Value '{cache_esc}'
}}
$docs = [Environment]::GetFolderPath('MyDocuments')
$d1 = Join-Path $docs 'WeChat Files'
if (-not (Test-Path $d1)) {{ New-Item -ItemType Junction -Path $d1 -Target '{wx1_esc}' -ErrorAction SilentlyContinue | Out-Null }}
$d2 = Join-Path $docs 'xwechat_files'
if (-not (Test-Path $d2)) {{ New-Item -ItemType Junction -Path $d2 -Target '{wx2_esc}' -ErrorAction SilentlyContinue | Out-Null }}
"#
            ));
        }
        "QQ" => {
            let qq_cache = format!(r"{cache_dir}\Tencent Files");
            let _ = std::fs::create_dir_all(&qq_cache);
            let qq_cache_esc = qq_cache.replace('\'', "''");
            let _ = ps(&format!(
                r#"
foreach ($p in 'HKCU:\Software\Tencent\QQNT','HKCU:\Software\Tencent\QQ2009') {{
  New-Item -Path $p -Force | Out-Null
  Set-ItemProperty -Path $p -Name 'UserDataSavePathType' -Type DWord -Value 2
  Set-ItemProperty -Path $p -Name 'UserDataSavePath' -Value '{qq_cache_esc}'
  Set-ItemProperty -Path $p -Name 'UserDataPath' -Value '{qq_cache_esc}'
}}
$pubIniDir = Join-Path $env:PUBLIC 'Documents\Tencent\QQ'
New-Item -Path $pubIniDir -Force | Out-Null
$iniPath = Join-Path $pubIniDir 'UserDataInfo.ini'
"[UserDataSet]`r`nUserDataSavePathType=2`r`nUserDataSavePath={qq_cache_esc}" | Set-Content -Path $iniPath -Encoding Unicode

$docTf = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'Tencent Files'
if (-not (Test-Path $docTf)) {{
  New-Item -ItemType Junction -Path $docTf -Target '{qq_cache_esc}' -ErrorAction SilentlyContinue | Out-Null
}}
"#
            ));
        }
        "Discord" => {
            // Squirrel 固定装到 %LocalAppData%\Discord，提前建立目录联接指向 <drive>\聊天\Discord
            let _ = ps(&format!(
                r#"
$dst = Join-Path $env:LOCALAPPDATA 'Discord'
if (-not (Test-Path $dst)) {{
  New-Item -ItemType Junction -Path $dst -Target '{install_esc}' -ErrorAction SilentlyContinue | Out-Null
}}
"#
            ));
        }
        _ => {}
    }

    log(format!(
        "  聊天目录规划: 安装路径 -> {install_dir} | 聊天存储 -> {cache_dir}"
    ));
    (install_dir, cache_dir)
}

/// Prepare `<drive>\<folder>` for non-chat apps.
fn prepare_app_dir(folder: &str, log: Log) -> String {
    let drive = find_non_c_fixed_drive();
    let install_dir = format!(r"{drive}\{folder}");
    let _ = std::fs::create_dir_all(&install_dir);
    log(format!("  安装目录规划 -> {install_dir}"));
    install_dir
}

fn has_app_exe_in_dir(dir: &Path) -> bool {
    let is_app_exe = |p: &Path| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
        name.ends_with(".exe") && !name.starts_with("unins")
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_file() && is_app_exe(&p) {
            return true;
        }
        if p.is_dir() {
            if let Ok(sub) = std::fs::read_dir(&p) {
                if sub.flatten().any(|se| se.path().is_file() && is_app_exe(&se.path())) {
                    return true;
                }
            }
        }
    }
    false
}

pub fn is_app_installed(idx: usize) -> bool {
    let Some(app) = APPS.get(idx) else {
        return false;
    };
    let mut roots = vec![
        std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into()),
        std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into()),
        std::env::var("LOCALAPPDATA").unwrap_or_default(),
    ];
    for b in b'D'..=b'Z' {
        let candidate = if app.is_chat {
            format!("{}:\\聊天\\{}", b as char, app.install_folder)
        } else {
            format!("{}:\\{}", b as char, app.install_folder)
        };
        let p = Path::new(&candidate);
        if p.exists() {
            if has_app_exe_in_dir(p) {
                return true;
            }
            roots.push(candidate);
        }
    }
    for root in &roots {
        if root.is_empty() {
            continue;
        }
        for rel in app.detect_subpaths {
            if Path::new(root).join(rel).exists() {
                return true;
            }
        }
    }
    false
}

/// Verify downloaded file is an actual PE executable (> 100 KB and starts with `MZ`).
fn looks_like_exe(path: &Path) -> bool {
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

fn scrape_exe_url(log: Log, page: &str, needle: &str) -> Option<String> {
    let safe_tag: String = needle
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let tmp = temp_dir().join(format!("app-scrape-{safe_tag}.tmp"));
    if !download_url(log, page, &tmp, None) {
        return None;
    }
    let text = std::fs::read_to_string(&tmp).unwrap_or_default();
    let _ = std::fs::remove_file(&tmp);
    let lower_needle = needle.to_ascii_lowercase();
    let mut pos = 0usize;
    while let Some(rel) = text[pos..].find("https://") {
        let start = pos + rel;
        let rest = &text[start..];
        let end = rest
            .find(['"', '\'', '<', '>', ' ', ')', '\\', '\n', '\r'])
            .unwrap_or(rest.len());
        let candidate = &rest[..end];
        let lc = candidate.to_ascii_lowercase();
        let path_part = lc.split(['?', '#']).next().unwrap_or(&lc);
        if path_part.ends_with(".exe") && lc.contains(&lower_needle) {
            return Some(candidate.to_string());
        }
        pos = start + 8;
    }
    None
}

pub fn open_official_page(idx: usize, log: Log) {
    let Some(app) = APPS.get(idx) else {
        return;
    };
    let url = app.official_page;
    open_url(url);
    log(format!("已打开 {} 官网: {url}", app.name));
}

fn try_winget_install(
    name: &str,
    id: &str,
    source: &str,
    silent: bool,
    location: Option<&str>,
    log: Log,
) -> bool {
    let (has_wg, _) = run_capture("where.exe", &["winget.exe"]);
    if !has_wg {
        log("  ▲ 未检测到 winget（Microsoft App Installer），跳过商店源回退".into());
        return false;
    }
    log(format!("  尝试通过官方 winget ({source}) 安装 {name} [{id}]..."));
    let mode_flag = if silent { "--silent" } else { "--interactive" };
    let wg_args = vec![
        "install",
        "--id",
        id,
        "--source",
        source,
        "--exact",
        "--accept-source-agreements",
        "--accept-package-agreements",
        mode_flag,
    ];
    let (ok, out) = if let Some(loc) = location {
        let mut with_loc = wg_args.clone();
        with_loc.push("--location");
        with_loc.push(loc);
        let res = run_capture("winget.exe", &with_loc);
        if res.0 {
            res
        } else {
            log("  ▲ 该商店包不支持自定义 --location，正在回退默认路径安装...".into());
            run_capture("winget.exe", &wg_args)
        }
    } else {
        run_capture("winget.exe", &wg_args)
    };
    if ok {
        log(format!("✔ {} 已通过 winget 安装完成 ({id})", name));
        true
    } else {
        let tail = out
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim();
        if tail.is_empty() {
            log(format!("  ▲ winget 安装 {name} 未成功"));
        } else {
            log(format!("  ▲ winget 安装 {name} 未成功: {tail}"));
        }
        false
    }
}

pub fn download_and_install(idx: usize, silent_when_supported: bool, log: Log) -> bool {
    let Some(app) = APPS.get(idx) else {
        return false;
    };
    let dir = temp_dir().join("apps");
    let _ = std::fs::create_dir_all(&dir);
    let dest = dir.join(app.filename);

    log(format!("▶ {}：准备直接下载安装...", app.name));

    let target_install_dir = if app.is_chat {
        prepare_chat_paths(app, app.install_folder, log).0
    } else {
        prepare_app_dir(app.install_folder, log)
    };

    let mut fetched = false;

    // 1. Try direct official URLs
    for &url in app.urls {
        let _ = std::fs::remove_file(&dest);
        if download_url(log, url, &dest, Some(app.official_page)) {
            if looks_like_exe(&dest) {
                fetched = true;
                break;
            }
            let sz = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
            log(format!("  ▲ 下载结果校验未通过（大小 {sz} B 或非有效 PE 可执行文件），尝试下一地址"));
        }
    }

    // 2. Fallback: scrape live official page for the latest `.exe` URL
    if !fetched {
        if let Some((page, needle)) = app.scrape_page {
            log(format!("  正在从官方页面解析 {} 最新直链...", app.name));
            if let Some(live_url) = scrape_exe_url(log, page, needle) {
                log(format!("  解析到官方直链: {live_url}"));
                let _ = std::fs::remove_file(&dest);
                if download_url(log, &live_url, &dest, Some(app.official_page))
                    && looks_like_exe(&dest)
                {
                    fetched = true;
                } else {
                    log("  ▲ 解析直链下载或 PE 校验失败".into());
                }
            }
        }
    }

    // 3. Fallback: install via official winget / Microsoft Store source
    if !fetched {
        if let Some((id, source)) = app.winget {
            if try_winget_install(
                app.name,
                id,
                source,
                silent_when_supported,
                Some(&target_install_dir),
                log,
            ) {
                return true;
            }
        }
        log(format!(
            "✘ {} 安装失败：官方直链下载与商店源均未成功（如需手动下载，请点击右侧「官网」按钮）。",
            app.name
        ));
        return false;
    }

    // 3. Launch installer (silent only if requested and known supported)
    let use_silent = silent_when_supported && !app.silent_args.is_empty();
    let mut cmd = Command::new(&dest);
    if use_silent {
        use std::os::windows::process::CommandExt;
        cmd.args(app.silent_args)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null());
        // 仅对支持 /D= 的标准 NSIS 安装包追加自定义路径（微信/QQ/YY/ToDesk/向日葵等定制安装包不保证支持）
        let supports_nsis_d = matches!(
            app.name,
            "Steam" | "TeamSpeak" | "雷神加速器" | "奇游加速器" | "斗鱼直播" | "虎牙直播"
        );
        if supports_nsis_d && app.silent_args.contains(&"/S") {
            cmd.arg(format!("/D={target_install_dir}"));
        }
        log(format!("  正在静默安装 {} ...", app.name));
        match cmd.status() {
            Ok(s) => {
                let code = s.code().unwrap_or(-1);
                if code == 0 || code == 3010 {
                    log(format!("✔ {} 安装完成 (退出码 {code})", app.name));
                    true
                } else {
                    log(format!("▲ {} 退出码 {code}，可手动检查安装状态", app.name));
                    false
                }
            }
            Err(e) => {
                log(format!("✘ {} 启动失败: {e}", app.name));
                false
            }
        }
    } else {
        log(format!("  已启动 {} 官方安装程序（请在弹出窗口完成安装）", app.name));
        match cmd.spawn() {
            Ok(_) => {
                log(format!("✔ {} 安装程序已启动: {}", app.name, dest.display()));
                true
            }
            Err(e) => {
                log(format!("✘ {} 启动失败: {e}", app.name));
                false
            }
        }
    }
}
