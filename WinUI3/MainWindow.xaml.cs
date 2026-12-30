using System.Runtime.InteropServices;
using System.Text.Json;
using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.ApplicationModel.DataTransfer;
using Windows.Graphics;
using Windows.Storage.Pickers;
using Windows.System;
using WinRT.Interop;

namespace RustOptimizer;

public sealed partial class MainWindow : Window
{
    private const int DWMWA_WINDOW_CORNER_PREFERENCE = 33;
    private const int DWMWCP_ROUND = 2;

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int attrValue, int attrSize);

    private readonly string[] _pageTitles = ["优化", "安装", "工具", "日志"];
    private int _currentPage;
    private bool _drawerOpen;
    private bool _running;
    private bool _nvidiaChecked = true;
    private bool _appSilent;

    private List<StepInfo> _steps = new();
    private bool[] _stepChecked = Array.Empty<bool>();
    private List<AppInfo> _apps = new();
    private bool[] _appChecked = Array.Empty<bool>();
    private List<NpiRuleInfo> _npiRules = new();

    private int _logLines;
    private int _logWarns;
    private int _logErrs;

    public MainWindow()
    {
        InitializeComponent();
        ConfigureWindow();
        AttachShadows();

        // Initialize Rust core DLL
        NativeCore.OnEvent += HandleCoreEvent;
        NativeCore.Initialize();

        var init = NativeCore.GetInitState();
        VersionText.Text = $"v{init.Version}";
        _steps = init.Steps;
        _stepChecked = Enumerable.Repeat(true, _steps.Count).ToArray(); // 默认全开
        _apps = init.Apps;
        _appChecked = Enumerable.Repeat(true, _apps.Count).ToArray();  // 默认全开
        _npiRules = init.NpiRules;

        BsodStatusText.Text = init.BsodStatus;
        RecCurrentText.Text = init.RecCurrentPath;
        NpiPrepareBtn.Content = init.HasEmbeddedNpi ? "释放工具" : "下载工具";

        RenderOptList();
        RenderAppsList();
        RenderNpiRules();

        var now = DateTime.Now.ToString("HH:mm:ss");
        AppendLog(now, "就绪。点击「开始」执行优化；右上角设置可调整启用项。", "info");
        AppendLog(now, $"日志路径: {init.LogPath}", "info");

        NativeCore.core_start_probe();
    }

    private void ConfigureWindow()
    {
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(DragBar);

        var hwnd = WindowNative.GetWindowHandle(this);
        var windowId = Win32Interop.GetWindowIdFromWindow(hwnd);
        var appWindow = AppWindow.GetFromWindowId(windowId);

        if (appWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.SetBorderAndTitleBar(true, false);
            presenter.IsResizable = true;
            presenter.IsMaximizable = false;
            presenter.IsMinimizable = true;
        }

        // Apply native rounded corners
        int roundPref = DWMWCP_ROUND;
        DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, ref roundPref, sizeof(int));

        // Compact 780x520 centered on primary display
        var displayArea = DisplayArea.GetFromWindowId(windowId, DisplayAreaFallback.Primary);
        int w = 780, h = 520;
        var wa = displayArea.WorkArea;
        int x = wa.X + (wa.Width - w) / 2;
        int y = wa.Y + (wa.Height - h) / 2;
        appWindow.MoveAndResize(new RectInt32(x, y, w, h));

        var iconPath = Path.Combine(AppContext.BaseDirectory, "Assets", "icon.ico");
        if (File.Exists(iconPath))
        {
            appWindow.SetIcon(iconPath);
        }
    }

    private void AttachShadows()
    {
        SidebarShadow.Receivers.Add(ShadowReceiver);
        DrawerShadow.Receivers.Add(ShadowReceiver);
    }

    // ------------------------------------------------------------------ Rust Core Events

    private void HandleCoreEvent(string kind, string json)
    {
        DispatcherQueue.TryEnqueue(() =>
        {
            switch (kind)
            {
                case "ui-log":
                    var lp = JsonSerializer.Deserialize<LogPayload>(json);
                    if (lp != null) AppendLog(lp.Ts, lp.Text, lp.Level);
                    break;
                case "job-progress":
                    var pp = JsonSerializer.Deserialize<ProgressPayload>(json);
                    if (pp != null)
                    {
                        _running = true;
                        HeroProgress.Visibility = Visibility.Visible;
                        HeroProgress.Value = pp.Total > 0 ? Math.Max(6, pp.Done * 100.0 / pp.Total) : 20;
                        HeroStartText.Text = $"{Math.Min(pp.Done + 1, Math.Max(1, pp.Total))}/{Math.Max(1, pp.Total)}";
                        HeroCaptionText.Text = pp.Label;
                        AppsBatchBtn.Content = HeroStartText.Text;
                        SetStatus(pp.Label, "running");
                    }
                    break;
                case "opt-done":
                    var od = JsonSerializer.Deserialize<OptDonePayload>(json);
                    if (od != null)
                    {
                        HeroCaptionText.Text = $"完成 {od.Ok} · 跳过 {od.Skip} · 提示 {od.Issue}";
                        SetStatus(
                            od.Issue > 0 ? $"完成 {od.Ok} · 提示 {od.Issue}" : $"完成 {od.Ok} · 跳过 {od.Skip}",
                            od.Issue > 0 ? "warn" : "idle");
                    }
                    break;
                case "job-done":
                    _running = false;
                    HeroProgress.Visibility = Visibility.Collapsed;
                    HeroStartText.Text = "开始";
                    UpdateOptMeta();
                    UpdateAppsMeta();
                    if (StatusText.Text.StartsWith("正在")) SetStatus("就绪 · 管理员", "idle");
                    break;
                case "bsod-status":
                    BsodStatusText.Text = JsonSerializer.Deserialize<string>(json) ?? "";
                    break;
                case "rec-path":
                    RecCurrentText.Text = JsonSerializer.Deserialize<string>(json) ?? "";
                    break;
                case "npi-rules":
                    _npiRules = JsonSerializer.Deserialize<List<NpiRuleInfo>>(json) ?? new();
                    RenderNpiRules();
                    break;
                case "apps-installed":
                    var arr = JsonSerializer.Deserialize<List<bool>>(json);
                    if (arr != null)
                    {
                        for (int i = 0; i < Math.Min(arr.Count, _apps.Count); i++)
                            _apps[i].Installed = arr[i];
                        RenderAppsList();
                    }
                    break;
            }
        });
    }

    private void SetStatus(string text, string mode)
    {
        StatusText.Text = text;
        StatusDot.Fill = mode switch
        {
            "running" => (Brush)Application.Current.Resources["SteelBrush"],
            "warn" => (Brush)Application.Current.Resources["AmberBrush"],
            _ => (Brush)Application.Current.Resources["SageBrush"],
        };
    }

    private void AppendLog(string ts, string text, string level)
    {
        _logLines++;
        if (level is "warn" or "skip") _logWarns++;
        if (level == "err") _logErrs++;

        LogsStatsText.Text = $"{_logLines} 行 · {_logWarns} 警 · {_logErrs} 错";
        if (_logErrs > 0 || _logWarns > 0)
        {
            LogsBadge.Visibility = Visibility.Visible;
            LogsBadge.Fill = (Brush)Application.Current.Resources[_logErrs > 0 ? "DangerBrush" : "AmberBrush"];
        }
        else
        {
            LogsBadge.Visibility = Visibility.Collapsed;
        }

        var tb = new TextBlock
        {
            FontFamily = new FontFamily("Consolas"),
            FontSize = 11.2,
            TextWrapping = TextWrapping.Wrap,
            Foreground = level switch
            {
                "step" => (Brush)Application.Current.Resources["SteelBrush"],
                "ok" => (Brush)Application.Current.Resources["SageBrush"],
                "warn" or "skip" => (Brush)Application.Current.Resources["AmberBrush"],
                "err" => (Brush)Application.Current.Resources["DangerBrush"],
                _ => (Brush)Application.Current.Resources["InkBrush"],
            },
            Text = $"[{ts}] {text}"
        };
        LogLinesPanel.Children.Add(tb);
        LogScrollViewer.UpdateLayout();
        LogScrollViewer.ChangeView(null, LogScrollViewer.ScrollableHeight, null, true);

        HeroLogText.Text = $"[{ts}] {text}";
    }

    // ------------------------------------------------------------------ Navigation & Drawer Animations

    private void SwitchPage(int index)
    {
        if (index < 0 || index > 3) return;
        _currentPage = index;
        if (index != 0 && _drawerOpen) SetDrawerOpen(false);

        PageTitleText.Text = _pageTitles[index];
        PageOptimize.Visibility = index == 0 ? Visibility.Visible : Visibility.Collapsed;
        PageApps.Visibility = index == 1 ? Visibility.Visible : Visibility.Collapsed;
        PageTools.Visibility = index == 2 ? Visibility.Visible : Visibility.Collapsed;
        PageLogs.Visibility = index == 3 ? Visibility.Visible : Visibility.Collapsed;
        SettingsGearBtn.Visibility = index == 0 ? Visibility.Visible : Visibility.Collapsed;

        // Animate sliding nav pill
        AnimateDouble(NavIndicatorTransform, "Y", index * 40.0, 260);

        Button[] btns = [NavOptBtn, NavAppsBtn, NavToolsBtn, NavLogsBtn];
        var ink = (Brush)Application.Current.Resources["InkBrush"];
        var sub = (Brush)Application.Current.Resources["InkSubBrush"];
        for (int i = 0; i < btns.Length; i++)
        {
            btns[i].Foreground = i == index ? ink : sub;
        }
    }

    private void SetDrawerOpen(bool open)
    {
        if (_currentPage != 0 && open) return;
        _drawerOpen = open;

        if (open)
        {
            DrawerVeil.Visibility = Visibility.Visible;
            SettingsDrawer.Visibility = Visibility.Visible;
            AnimateDouble(DrawerTransform, "X", 0, 280);
            AnimateDouble(GearRotate, "Angle", 65, 300);
        }
        else
        {
            DrawerVeil.Visibility = Visibility.Collapsed;
            AnimateDouble(GearRotate, "Angle", 0, 260);
            var sb = new Storyboard();
            var anim = new DoubleAnimation
            {
                To = 360,
                Duration = TimeSpan.FromMilliseconds(220),
                EasingFunction = new CubicEase { EasingMode = EasingMode.EaseIn }
            };
            Storyboard.SetTarget(anim, DrawerTransform);
            Storyboard.SetTargetProperty(anim, "X");
            sb.Children.Add(anim);
            sb.Completed += (_, _) =>
            {
                if (!_drawerOpen) SettingsDrawer.Visibility = Visibility.Collapsed;
            };
            sb.Begin();
        }
    }

    private static void AnimateDouble(DependencyObject target, string prop, double to, int ms)
    {
        var sb = new Storyboard();
        var anim = new DoubleAnimation
        {
            To = to,
            Duration = TimeSpan.FromMilliseconds(ms),
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
        };
        Storyboard.SetTarget(anim, target);
        Storyboard.SetTargetProperty(anim, prop);
        sb.Children.Add(anim);
        sb.Begin();
    }

    // ------------------------------------------------------------------ Dynamic Lists

    private void UpdateOptMeta()
    {
        int sel = _stepChecked.Count(v => v);
        OptCountMeta.Text = $"{sel} / {_steps.Count} 已开启";
        if (!_running) HeroCaptionText.Text = $"已开启 {sel} / {_steps.Count} 项";
    }

    private void RenderOptList()
    {
        OptListPanel.Children.Clear();
        var ink = (Brush)Application.Current.Resources["InkBrush"];
        var muted = (Brush)Application.Current.Resources["InkMutedBrush"];
        var div = (Brush)Application.Current.Resources["GlassDividerBrush"];

        for (int i = 0; i < _steps.Count; i++)
        {
            int idx = i;
            var s = _steps[i];
            if (i > 0)
            {
                OptListPanel.Children.Add(new Border { Height = 1, Background = div, Margin = new Thickness(0, 0, 4, 0) });
            }

            var row = new Grid { Padding = new Thickness(0, 6, 2, 6), ColumnSpacing = 8 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            var title = new TextBlock
            {
                Text = s.Label,
                FontSize = 11.8,
                FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
                Foreground = _stepChecked[i] ? ink : muted,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            var hint = new TextBlock
            {
                Text = s.Hint,
                FontSize = 10.5,
                Foreground = muted,
                TextTrimming = TextTrimming.CharacterEllipsis
            };
            var sp = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Spacing = 1 };
            sp.Children.Add(title);
            sp.Children.Add(hint);
            Grid.SetColumn(sp, 0);

            var runBtn = new Button
            {
                Content = "执行",
                Style = (Style)Application.Current.Resources["GlassPillButtonStyle"],
                Padding = new Thickness(9, 2, 9, 2),
                FontSize = 10.8,
                VerticalAlignment = VerticalAlignment.Center
            };
            runBtn.Click += (_, _) => NativeCore.RunOptSteps([idx], _nvidiaChecked);
            Grid.SetColumn(runBtn, 1);

            var tgl = new ToggleSwitch
            {
                IsOn = _stepChecked[i],
                OnContent = "",
                OffContent = "",
                MinWidth = 0,
                Margin = new Thickness(0),
                VerticalAlignment = VerticalAlignment.Center
            };
            tgl.Toggled += (_, _) =>
            {
                _stepChecked[idx] = tgl.IsOn;
                title.Foreground = tgl.IsOn ? ink : muted;
                UpdateOptMeta();
            };
            Grid.SetColumn(tgl, 2);

            row.Children.Add(sp);
            row.Children.Add(runBtn);
            row.Children.Add(tgl);
            OptListPanel.Children.Add(row);

            if (i == 11)
            {
                var subRow = new Grid { Padding = new Thickness(12, 2, 2, 6) };
                subRow.Children.Add(new TextBlock
                {
                    Text = "↳ 含 NVIDIA App",
                    FontSize = 11,
                    Foreground = (Brush)Application.Current.Resources["InkSubBrush"],
                    VerticalAlignment = VerticalAlignment.Center
                });
                var nTgl = new ToggleSwitch
                {
                    IsOn = _nvidiaChecked,
                    OnContent = "",
                    OffContent = "",
                    MinWidth = 0,
                    HorizontalAlignment = HorizontalAlignment.Right
                };
                nTgl.Toggled += (_, _) => _nvidiaChecked = nTgl.IsOn;
                subRow.Children.Add(nTgl);
                OptListPanel.Children.Add(subRow);
            }
        }
        UpdateOptMeta();
    }

    private void UpdateAppsMeta()
    {
        int sel = _appChecked.Count(v => v);
        int inst = _apps.Count(a => a.Installed);
        AppsInstalledMeta.Text = $"{inst} 已安装";
        if (!_running) AppsBatchBtn.Content = $"安装 ({sel})";
    }

    private void RenderAppsList()
    {
        AppsListPanel.Children.Clear();
        var ink = (Brush)Application.Current.Resources["InkBrush"];
        var muted = (Brush)Application.Current.Resources["InkMutedBrush"];
        var sage = (Brush)Application.Current.Resources["SageBrush"];
        var div = (Brush)Application.Current.Resources["GlassDividerBrush"];

        for (int i = 0; i < _apps.Count; i++)
        {
            int idx = i;
            var a = _apps[i];
            if (i > 0)
            {
                AppsListPanel.Children.Add(new Border { Height = 1, Background = div, Margin = new Thickness(0, 0, 4, 0) });
            }

            var row = new Grid { Padding = new Thickness(0, 7, 4, 7), ColumnSpacing = 10 };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            var iconFile = Path.Combine(AppContext.BaseDirectory, "Assets", "icons", a.Icon);
            var img = new Image { Width = 26, Height = 26, VerticalAlignment = VerticalAlignment.Center };
            if (File.Exists(iconFile))
            {
                img.Source = new BitmapImage(new Uri(iconFile));
            }
            Grid.SetColumn(img, 0);

            var sp = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Spacing = 1 };
            sp.Children.Add(new TextBlock { Text = a.Name, FontSize = 12, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, Foreground = ink });
            sp.Children.Add(new TextBlock { Text = a.Installed ? "已安装" : a.Tag, FontSize = 10.5, Foreground = a.Installed ? sage : muted });
            Grid.SetColumn(sp, 1);

            var webBtn = new Button
            {
                Content = "官网",
                Style = (Style)Application.Current.Resources["GlassPillButtonStyle"],
                Padding = new Thickness(9, 2, 9, 2),
                FontSize = 10.8,
                VerticalAlignment = VerticalAlignment.Center
            };
            webBtn.Click += (_, _) => NativeCore.core_open_app_site((nuint)idx);
            Grid.SetColumn(webBtn, 2);

            var getBtn = new Button
            {
                Content = "安装",
                Style = (Style)Application.Current.Resources["GlassPillButtonStyle"],
                FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
                Padding = new Thickness(10, 2, 10, 2),
                FontSize = 10.8,
                VerticalAlignment = VerticalAlignment.Center
            };
            getBtn.Click += (_, _) => NativeCore.RunAppsInstall([idx], _appSilent);
            Grid.SetColumn(getBtn, 3);

            var tgl = new ToggleSwitch
            {
                IsOn = _appChecked[i],
                OnContent = "",
                OffContent = "",
                MinWidth = 0,
                VerticalAlignment = VerticalAlignment.Center
            };
            tgl.Toggled += (_, _) =>
            {
                _appChecked[idx] = tgl.IsOn;
                UpdateAppsMeta();
            };
            Grid.SetColumn(tgl, 4);

            row.Children.Add(img);
            row.Children.Add(sp);
            row.Children.Add(webBtn);
            row.Children.Add(getBtn);
            row.Children.Add(tgl);
            AppsListPanel.Children.Add(row);
        }
        UpdateAppsMeta();
    }

    private void RenderNpiRules()
    {
        NpiRulesList.Items.Clear();
        NpiEmptyText.Visibility = _npiRules.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        foreach (var r in _npiRules)
        {
            NpiRulesList.Items.Add($"{r.Exe}  —  {r.Mode}");
        }
    }

    // ------------------------------------------------------------------ Event Handlers

    private void NavBtn_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button b && int.TryParse(b.Tag?.ToString(), out int idx))
            SwitchPage(idx);
    }

    private void SettingsGearBtn_Click(object sender, RoutedEventArgs e) => SetDrawerOpen(!_drawerOpen);
    private void DrawerCloseBtn_Click(object sender, RoutedEventArgs e) => SetDrawerOpen(false);
    private void DrawerVeil_Tapped(object sender, TappedRoutedEventArgs e) => SetDrawerOpen(false);

    private void MinBtn_Click(object sender, RoutedEventArgs e)
    {
        var hwnd = WindowNative.GetWindowHandle(this);
        var id = Win32Interop.GetWindowIdFromWindow(hwnd);
        if (AppWindow.GetFromWindowId(id).Presenter is OverlappedPresenter p) p.Minimize();
    }

    private void CloseBtn_Click(object sender, RoutedEventArgs e) => Close();

    private void HeroStartBtn_Click(object sender, RoutedEventArgs e)
    {
        if (_running) return;
        var selected = Enumerable.Range(0, _stepChecked.Length).Where(i => _stepChecked[i]).ToList();
        NativeCore.RunOptSteps(selected, _nvidiaChecked);
    }

    private void OptAllBtn_Click(object sender, RoutedEventArgs e) { _stepChecked = Enumerable.Repeat(true, _steps.Count).ToArray(); RenderOptList(); }
    private void OptNoneBtn_Click(object sender, RoutedEventArgs e) { _stepChecked = Enumerable.Repeat(false, _steps.Count).ToArray(); RenderOptList(); }
    private void OptSysBtn_Click(object sender, RoutedEventArgs e) { _stepChecked = Enumerable.Range(0, _steps.Count).Select(i => i < 8).ToArray(); RenderOptList(); }

    private void AppsAllBtn_Click(object sender, RoutedEventArgs e) { _appChecked = Enumerable.Repeat(true, _apps.Count).ToArray(); RenderAppsList(); }
    private void AppsNoneBtn_Click(object sender, RoutedEventArgs e) { _appChecked = Enumerable.Repeat(false, _apps.Count).ToArray(); RenderAppsList(); }
    private void AppsSilentToggle_Toggled(object sender, RoutedEventArgs e) => _appSilent = AppsSilentToggle.IsOn;
    private void AppsBatchBtn_Click(object sender, RoutedEventArgs e)
    {
        if (_running) return;
        var selected = Enumerable.Range(0, _appChecked.Length).Where(i => _appChecked[i]).ToList();
        NativeCore.RunAppsInstall(selected, _appSilent);
    }

    private void BsodScanBtn_Click(object sender, RoutedEventArgs e) => NativeCore.core_bsod_scan();
    private void BsodOpenBtn_Click(object sender, RoutedEventArgs e) => NativeCore.core_open_minidump();
    private void RecRefreshBtn_Click(object sender, RoutedEventArgs e) => NativeCore.core_rec_refresh();
    private void RecApplyBtn_Click(object sender, RoutedEventArgs e) =>
        NativeCore.RecMigrate(RecPathInput.Text, RecMoveToggle.IsOn, RecTempToggle.IsOn);

    private async void RecBrowseBtn_Click(object sender, RoutedEventArgs e)
    {
        var picker = new FolderPicker();
        picker.FileTypeFilter.Add("*");
        InitializeWithWindow.Initialize(picker, WindowNative.GetWindowHandle(this));
        var folder = await picker.PickSingleFolderAsync();
        if (folder != null) RecPathInput.Text = folder.Path;
    }

    private void NpiPrepareBtn_Click(object sender, RoutedEventArgs e) => NativeCore.core_npi_prepare();
    private void NpiOpenBtn_Click(object sender, RoutedEventArgs e) => NativeCore.core_npi_open_gui();
    private void NpiScanBtn_Click(object sender, RoutedEventArgs e) => NativeCore.core_npi_scan();
    private void NpiDisableBtn_Click(object sender, RoutedEventArgs e) => NativeCore.NpiApply(NpiExeInput.Text, "disable");
    private void NpiAllowBtn_Click(object sender, RoutedEventArgs e) => NativeCore.NpiApply(NpiExeInput.Text, "allow");
    private void NpiDefaultBtn_Click(object sender, RoutedEventArgs e) => NativeCore.NpiApply(NpiExeInput.Text, "default");

    private async void NpiBrowseBtn_Click(object sender, RoutedEventArgs e)
    {
        var picker = new FileOpenPicker();
        picker.FileTypeFilter.Add(".exe");
        InitializeWithWindow.Initialize(picker, WindowNative.GetWindowHandle(this));
        var file = await picker.PickSingleFileAsync();
        if (file != null) NpiExeInput.Text = file.Path;
    }

    private void NpiRulesList_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (NpiRulesList.SelectedIndex >= 0 && NpiRulesList.SelectedIndex < _npiRules.Count)
        {
            NpiExeInput.Text = _npiRules[NpiRulesList.SelectedIndex].Exe;
        }
    }

    private void LogCopyBtn_Click(object sender, RoutedEventArgs e)
    {
        var txt = NativeCore.GetLogExportText();
        var pkg = new DataPackage();
        pkg.SetText(txt);
        Clipboard.SetContent(pkg);
        AppendLog(DateTime.Now.ToString("HH:mm:ss"), $"✔ 已复制完整诊断日志到剪贴板（{txt.Length} 字符）。", "ok");
    }

    private async void LogExportBtn_Click(object sender, RoutedEventArgs e)
    {
        var picker = new FileSavePicker();
        picker.FileTypeChoices.Add("日志文件", [".log"]);
        picker.SuggestedFileName = Path.GetFileNameWithoutExtension(NativeCore.GetDefaultExportFilename());
        InitializeWithWindow.Initialize(picker, WindowNative.GetWindowHandle(this));
        var file = await picker.PickSaveFileAsync();
        if (file != null) NativeCore.ExportLogFile(file.Path);
    }

    private void LogDirBtn_Click(object sender, RoutedEventArgs e) => NativeCore.core_open_log_dir();

    private void LogClearBtn_Click(object sender, RoutedEventArgs e)
    {
        LogLinesPanel.Children.Clear();
        _logLines = 0;
        _logWarns = 0;
        _logErrs = 0;
        LogsBadge.Visibility = Visibility.Collapsed;
        LogsStatsText.Text = "0 行 · 0 警 · 0 错";
        NativeCore.core_clear_log_view();
    }

    private void AccelOpt_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args) { SwitchPage(0); args.Handled = true; }
    private void AccelApps_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args) { SwitchPage(1); args.Handled = true; }
    private void AccelTools_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args) { SwitchPage(2); args.Handled = true; }
    private void AccelLogs_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args) { SwitchPage(3); args.Handled = true; }
    private void AccelSettings_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        if (_currentPage == 0) { SetDrawerOpen(!_drawerOpen); args.Handled = true; }
    }
    private void AccelEsc_Invoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        if (_drawerOpen) { SetDrawerOpen(false); args.Handled = true; }
    }

    private void RootGrid_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Escape && _drawerOpen)
        {
            SetDrawerOpen(false);
            e.Handled = true;
        }
    }
}
