//! Official software download & install catalog (14 popular Windows apps).
//! Every URL points directly to the vendor's official CDN or official page.

use std::path::Path;
use std::process::Command;

use crate::tasks::{download_url, ps, run_capture, temp_dir, Log};

pub const APP_COUNT: usize = 14;

pub struct AppEntry {
    pub name: &'static str,
    pub tag: &'static str,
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
}

pub const APPS: [AppEntry; APP_COUNT] = [
    AppEntry {
        name: "微信",
        tag: "社交办公",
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
    },
    AppEntry {
        name: "QQ",
        tag: "社交语音",
        filename: "QQ_x64.exe",
        urls: &[
            "https://qqdl.gtimg.cn/qqfile/QQNT/9.9.38/beta/8742bdc3/QQ9.9.38.55173_x64.exe",
        ],
        scrape_page: None,
        winget: Some(("Tencent.QQ.NT", "winget")),
        official_page: "https://im.qq.com/pcqq/index.shtml",
        silent_args: &["/s"],
        detect_subpaths: &[r"Tencent\QQNT\QQ.exe", r"Tencent\QQ\Bin\QQ.exe"],
    },
    AppEntry {
        name: "YY",
        tag: "开黑语音",
        filename: "YYSetup.exe",
        urls: &[
            "https://dl-limit.yystatic.com/4/setup/YYSetup-9.56.0.0-zh-CN.exe",
        ],
        scrape_page: None,
        winget: None,
        official_page: "https://www.yy.com/",
        silent_args: &[],
        detect_subpaths: &[r"duowan\yy-9\YY.exe", r"duowan\yy-8\YY.exe"],
    },
    AppEntry {
        name: "KOOK",
        tag: "游戏语音",
        filename: "KOOK_Setup.exe",
        urls: &[],
        scrape_page: None,
        winget: Some(("XP8M8FCMH4424Z", "msstore")),
        official_page: "https://www.kookapp.cn/",
        silent_args: &[],
        detect_subpaths: &[r"KOOK\KOOK.exe"],
    },
    AppEntry {
        name: "Steam",
        tag: "游戏平台",
        filename: "SteamSetup.exe",
        urls: &["https://cdn.akamai.steamstatic.com/client/installer/SteamSetup.exe"],
        scrape_page: None,
        winget: Some(("Valve.Steam", "winget")),
        official_page: "https://store.steampowered.com/about/",
        silent_args: &["/S"],
        detect_subpaths: &[r"Steam\steam.exe"],
    },
    AppEntry {
        name: "WeGame",
        tag: "游戏平台",
        filename: "WeGameSetup.exe",
        urls: &[],
        scrape_page: None,
        winget: Some(("XP8LZ3XFW0JQLZ", "msstore")),
        official_page: "https://www.wegame.com.cn/",
        silent_args: &[],
        detect_subpaths: &[r"WeGame\wegame.exe", r"Tencent\WeGame\wegame.exe"],
    },
    AppEntry {
        name: "UU加速器",
        tag: "网络加速",
        filename: "UU_Setup.exe",
        urls: &["https://adl.netease.com/d/g/uu/c/gw"],
        scrape_page: None,
        winget: Some(("XPFPJJ05D0GJ8S", "msstore")),
        official_page: "https://uu.163.com/",
        silent_args: &[],
        detect_subpaths: &[r"Netease\UU\uu.exe"],
    },
    AppEntry {
        name: "雷神加速器",
        tag: "网络加速",
        filename: "LeiGodSetup.exe",
        urls: &["https://update.leigod.com/soft/channel/LeiGodSetup_guanwang_hd2.exe"],
        scrape_page: None,
        winget: Some(("LeiGod.LeiGodAcc", "winget")),
        official_page: "https://www.leigod.com/",
        silent_args: &[],
        detect_subpaths: &[r"LeiGod_Acc\leigod_launcher.exe"],
    },
    AppEntry {
        name: "奇游加速器",
        tag: "网络加速",
        filename: "QiYouInstaller.exe",
        urls: &[
            "https://pan.qiyou.cn/6.4.24/QiYouInstaller__20230116_222324_channel1166.exe",
        ],
        scrape_page: Some(("https://www.qiyou.cn/main.js", "qiyou.cn")),
        winget: Some(("XP9M0N7VXN81FZ", "msstore")),
        official_page: "https://www.qiyou.cn/download",
        silent_args: &[],
        detect_subpaths: &[r"Qiyou\Qiyou.exe"],
    },
    AppEntry {
        name: "罗技 G HUB",
        tag: "外设驱动",
        filename: "lghub_installer.exe",
        urls: &["https://download01.logi.com/web/ftp/pub/techsupport/gaming/lghub_installer.exe"],
        scrape_page: None,
        winget: Some(("Logitech.GHUB", "winget")),
        official_page: "https://www.logitechg.com/zh-cn/innovation/g-hub.html",
        silent_args: &[],
        detect_subpaths: &[r"LGHUB\lghub.exe", r"LGHUB\system_tray\lghub_system_tray.exe"],
    },
    AppEntry {
        name: "ToDesk",
        tag: "远程控制",
        filename: "ToDesk_Setup.exe",
        urls: &["https://dl.todesk.com/windows/ToDesk_Setup.exe"],
        scrape_page: None,
        winget: Some(("Youqu.ToDesk", "winget")),
        official_page: "https://www.todesk.com/download.html",
        silent_args: &[],
        detect_subpaths: &[r"ToDesk\ToDesk.exe"],
    },
    AppEntry {
        name: "向日葵",
        tag: "远程控制",
        filename: "SunloginClient_x64.exe",
        urls: &["https://dw.oray.com/sunlogin/windows/SunloginClient_x64.exe"],
        scrape_page: None,
        winget: None,
        official_page: "https://sunlogin.oray.com/download",
        silent_args: &[],
        detect_subpaths: &[r"Oray\SunLogin\SunloginClient\SunloginClient.exe"],
    },
    AppEntry {
        name: "Discord",
        tag: "国际语音",
        filename: "DiscordSetup.exe",
        urls: &[
            "https://discord.com/api/downloads/distributions/app/installers/latest?channel=stable&platform=win&arch=x64",
        ],
        scrape_page: None,
        winget: Some(("Discord.Discord", "winget")),
        official_page: "https://discord.com/download",
        silent_args: &[],
        detect_subpaths: &[r"Discord\Update.exe"],
    },
    AppEntry {
        name: "TeamSpeak",
        tag: "低延语音",
        filename: "TeamSpeak3-Client-win64-3.6.2.exe",
        urls: &[
            "https://files.teamspeak-services.com/releases/client/3.6.2/TeamSpeak3-Client-win64-3.6.2.exe",
        ],
        scrape_page: None,
        winget: Some(("TeamSpeakSystems.TeamSpeakClient", "winget")),
        official_page: "https://www.teamspeak.com/en/downloads/",
        silent_args: &[],
        detect_subpaths: &[r"TeamSpeak 3 Client\ts3client_win64.exe"],
    },
];

pub fn is_app_installed(idx: usize) -> bool {
    let Some(app) = APPS.get(idx) else {
        return false;
    };
    let roots = [
        std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into()),
        std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into()),
        std::env::var("LOCALAPPDATA").unwrap_or_default(),
    ];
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
    let tmp = temp_dir().join("app-scrape.tmp");
    if !download_url(log, page, &tmp, None) {
        return None;
    }
    let text = std::fs::read_to_string(&tmp).unwrap_or_default();
    let lower_needle = needle.to_ascii_lowercase();
    let mut pos = 0usize;
    while let Some(rel) = text[pos..].find("https://") {
        let start = pos + rel;
        let rest = &text[start..];
        let end = rest
            .find(|c: char| matches!(c, '"' | '\'' | '<' | '>' | ' ' | ')' | '\\' | '\n' | '\r'))
            .unwrap_or(rest.len());
        let candidate = &rest[..end];
        let lc = candidate.to_ascii_lowercase();
        if lc.ends_with(".exe") && lc.contains(&lower_needle) {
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
    let _ = ps(&format!("Start-Process '{url}'"));
    log(format!("已打开 {} 官网: {url}", app.name));
}

fn try_winget_install(name: &str, id: &str, source: &str, silent: bool, log: Log) -> bool {
    let (has_wg, _) = run_capture("where.exe", &["winget.exe"]);
    if !has_wg {
        log("  ▲ 未检测到 winget（Microsoft App Installer），跳过商店源回退".into());
        return false;
    }
    log(format!("  尝试通过官方 winget ({source}) 安装 {name} [{id}]..."));
    let mode_flag = if silent { "--silent" } else { "--interactive" };
    let (ok, out) = run_capture(
        "winget.exe",
        &[
            "install",
            "--id",
            id,
            "--source",
            source,
            "--exact",
            "--accept-source-agreements",
            "--accept-package-agreements",
            mode_flag,
        ],
    );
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
            if try_winget_install(app.name, id, source, silent_when_supported, log) {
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
        cmd.args(app.silent_args);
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
