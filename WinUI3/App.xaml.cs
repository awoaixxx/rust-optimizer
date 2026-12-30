using Microsoft.UI.Xaml;

namespace RustOptimizer;

public partial class App : Application
{
    private Window? _window;

    public App()
    {
        this.UnhandledException += (s, e) =>
        {
            try
            {
                var p = Path.Combine(Path.GetTempPath(), "winui3-crash.log");
                File.AppendAllText(p, $"[Unhandled] {e.Message}\n{e.Exception}\n");
            }
            catch { }
        };
        InitializeComponent();
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        try
        {
            _window = new MainWindow();
            _window.Activate();
        }
        catch (Exception ex)
        {
            try
            {
                var p = Path.Combine(Path.GetTempPath(), "winui3-crash.log");
                File.AppendAllText(p, $"[OnLaunched] {ex}\n");
            }
            catch { }
            throw;
        }
    }
}
