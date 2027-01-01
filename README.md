# 一键优化 (Rust 版)

sry 逐条口述定版的 13 项 Windows 优化工具，Rust + 原生 Win32 界面，单 exe，
以管理员权限运行（requireAdministrator）。规格原文见 [SPEC.md](SPEC.md)。

**未真机测试**：只在 GitHub Actions (windows-latest) 上编译通过，没有在真实
Windows 上跑过。重要数据先备份，建议逐项单独执行看日志。

## 用法

打开 exe，13 项默认全选；点「一键优化」按 1→13 顺序跑勾选项，
或点每项右侧「单独执行」。下方日志区显示每步结果和跳过原因。
第 12 项显卡驱动下有「带 NVIDIA App」勾选，默认带。

## 13 项功能

1. **Defender 排除项添加全部盘符**：含移动硬盘/U盘，只加排除项，
   不关实时保护，点一下直接加无确认。
2. **当前账号提权 + 关闭 UAC**：已是管理员/内置 Administrator 跳过提权；
   UAC 关闭（EnableLUA=0，重启后生效，不自动重启）。
3. **启动项禁用 Windows 安全中心**：只禁 SecurityHealth 启动项，
   不动计划任务。
4. **桌面图标精简**：只留此电脑/回收站/控制面板，自己的文件和快捷方式不动。
5. **Win10 经典右键菜单**：Win11 生效，Win10 跳过，改完自动重启资源管理器。
6. **关闭鼠标精准**：关「提高指针精确度」，立即生效，指针速度不变。
7. **电源计划切高性能**：没有计划时自动启用。
8. **卸载小娜 + OneDrive**：卸干净含残留启动项，无确认；
   OneDrive 用户文件不删除。
9. **运行库修复（强制修复）**：不跳过已装，损坏/旧版 DLL 也覆盖修复。
   DirectX June 2010（只内置 Jun2010 组件子集，约 9MB，不带 2005–2009
   旧版本组件）每次都跑 DXSETUP；VC++ 2005/2008/2010/2012/2013/
   2015-2022（x86+x64）内置离线，逐个用官方安装包修复模式
   （2010 起 `/repair`，失败回退静默安装；2005/2008 静默重装）；
   .NET Framework 4.8 已装也联网下微软官方包（约 121MB）跑 `/repair`，
   缺失则直接安装，下载失败只记日志不中断。
10. **.NET Framework 3.5 官方安装包后台运行**：CI 下微软官方
    dotnetfx35.exe 完整包（242MB），提取 x86+x64 安装链内置（去掉 ia64
    和 Vista 时代 MSU 更新），运行时后台静默执行
    `dotNetFx35setup.exe /q /norestart`；已启用跳过。Win10/11 上旧安装链
    可能拒绝（3.5 在新系统是 Windows 功能），失败自动 fallback 到
    DISM 启用（可能联网），日志如实报错。
11. **安装 WinRAR 6.02（内置指定安装包）**：用 sry 提供的
    `WinRAR_6.02_Setup.exe`（仓库 `payloads/`），静默安装、默认关联、
    已装跳过、装完关闭弹窗。
12. **显卡驱动检测安装（联网）**：静默、全新安装、不重启。
    - NVIDIA 40 系固定 581.08（2026-12-30 实测官方 desktop/notebook
      直链均 200；原定 587.02 官方 404 已弃用）；50 系/30 系及更早
      用官方接口查最新版。
    - AMD 从官网确认最新版本后下完整 WHQL 包；AMD 未公开 Adrenalin
      静默参数，用尽力模式（-INSTALL -FACTORYRESETINSTALL），
      若弹出安装界面需手动点 Accept & Express Install。
    - Intel 核显不处理。NVIDIA App 默认带（驱动包默认包含），
      取消勾选时尝试卸载驱动包带入的 NVIDIA App。
13. **主板 WiFi/蓝牙驱动**：扫描 PnP 设备，**没驱动才装**，有驱动不升级，
    只管 WiFi+蓝牙，静默安装。
    - Intel（VEN_8086/VID_8087）：官方 23.40.0 WiFi/蓝牙包
      （downloadmirror.intel.com，覆盖 BE200/AX210/AX201/AX200 等）。
    - Realtek/MediaTek/Qualcomm 等：暂无可靠官方直链映射，
      日志里写清设备 ID 并标记未处理，不乱装，请到主板厂商官网下载。

## 构建

GitHub Actions 在 push 时用 windows-latest 构建：
先跑 `scripts/download-payload.ps1` 从官方下载 payload 并做子集
（VC++ 全套、DirectX Jun2010 子集、.NET 3.5 官方包 x86+x64 链），
build.rs 用 zstd-19 压缩嵌入 exe，再 `cargo build --release`。
手动触发 workflow 并填 `release_version` 可发布 Release。

体积说明：v0.1.0 是 299MB，因为 DirectX 100MB + .NET 4.8 121MB +
VC++ 各年份 + WinRAR 全部未压缩嵌入。安装包本身已内部压缩，
zstd 再压只能省几个百分点；v0.1.1 的瘦身靠子集：DirectX 只留
Jun2010 组件、.NET 4.8 不再内置（系统自带）、.NET 3.5 只留
x86+x64 链。

本地构建（Windows + Rust）：先跑 payload 下载脚本再 `cargo build --release`；
不下 payload 也能编译，但第 9/10 项会日志提示内置包缺失。

## Windows 静默激活（当前第 19 项）

- 内置 `payloads/MAS_AIO.cmd`（MAS 3.14，SHA-256
  `fdb7d70ae8a9577c5c6b0b2947ed93e664ac4e2c7a58bbf3db9abe9d2f6b9f01`），
  运行时释放到 `%ProgramData%\rust-optimizer\mas\MAS_AIO.cmd`。
- 以 `/HWID /HWID-NoEditionChange /S` 无窗口静默执行，不改变 Windows 版本；
  执行前检测到系统已激活会直接跳过，执行后再读取系统许可状态校验结果。
- HWID 数字许可证需要联网，且仅支持 Windows 10/11；该步骤默认随一键优化执行，
  也可在优化项设置中单独执行。
