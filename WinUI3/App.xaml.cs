using Microsoft.UI.Xaml;

namespace RustOptimizer;

public partial class App : Application
{
    private Window? _window;

    public App()
    {
        AppDomain.CurrentDomain.UnhandledException += (s, e) => LogCrash("AppDomain", e.ExceptionObject);
        this.UnhandledException += (s, e) =>
        {
            LogCrash("Unhandled", $"{e.Message}\n{e.Exception}");
            e.Handled = false;
        };
        try
        {
            LogCrash("Boot", $"BaseDir={AppContext.BaseDirectory} Cwd={Environment.CurrentDirectory}");
            InitializeComponent();
            LogCrash("Boot", "App.InitializeComponent OK");
        }
        catch (Exception ex)
        {
            LogCrash("App.ctor", ex);
            throw;
        }
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        try
        {
            LogCrash("Boot", "OnLaunched start");
            _window = new MainWindow();
            LogCrash("Boot", "MainWindow constructed");
            _window.Activate();
            LogCrash("Boot", "MainWindow activated");
        }
        catch (Exception ex)
        {
            LogCrash("OnLaunched", ex);
            throw;
        }
    }

    private static void LogCrash(string tag, object? detail)
    {
        try
        {
            var p = Path.Combine(Path.GetTempPath(), "winui3-crash.log");
            File.AppendAllText(p, $"[{DateTime.Now:HH:mm:ss.fff}] [{tag}] {detail}\n");
        }
        catch { }
    }
}
