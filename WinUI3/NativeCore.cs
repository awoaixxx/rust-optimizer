using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace RustOptimizer;

public sealed class StepInfo
{
    [JsonPropertyName("index")] public int Index { get; set; }
    [JsonPropertyName("category")] public int Category { get; set; }
    [JsonPropertyName("label")] public string Label { get; set; } = "";
    [JsonPropertyName("hint")] public string Hint { get; set; } = "";
}

public sealed class AppInfo
{
    [JsonPropertyName("index")] public int Index { get; set; }
    [JsonPropertyName("name")] public string Name { get; set; } = "";
    [JsonPropertyName("tag")] public string Tag { get; set; } = "";
    [JsonPropertyName("installed")] public bool Installed { get; set; }
    [JsonPropertyName("icon")] public string Icon { get; set; } = "";
}

public sealed class NpiRuleInfo
{
    [JsonPropertyName("exe")] public string Exe { get; set; } = "";
    [JsonPropertyName("mode")] public string Mode { get; set; } = "";
}

public sealed class InitState
{
    [JsonPropertyName("version")] public string Version { get; set; } = "0.1.5";
    [JsonPropertyName("steps")] public List<StepInfo> Steps { get; set; } = new();
    [JsonPropertyName("apps")] public List<AppInfo> Apps { get; set; } = new();
    [JsonPropertyName("bsod_status")] public string BsodStatus { get; set; } = "";
    [JsonPropertyName("rec_current_path")] public string RecCurrentPath { get; set; } = "";
    [JsonPropertyName("has_embedded_npi")] public bool HasEmbeddedNpi { get; set; }
    [JsonPropertyName("npi_rules")] public List<NpiRuleInfo> NpiRules { get; set; } = new();
    [JsonPropertyName("log_path")] public string LogPath { get; set; } = "";
}

public sealed class LogPayload
{
    [JsonPropertyName("ts")] public string Ts { get; set; } = "";
    [JsonPropertyName("text")] public string Text { get; set; } = "";
    [JsonPropertyName("level")] public string Level { get; set; } = "info";
}

public sealed class ProgressPayload
{
    [JsonPropertyName("done")] public int Done { get; set; }
    [JsonPropertyName("total")] public int Total { get; set; }
    [JsonPropertyName("label")] public string Label { get; set; } = "";
}

public sealed class OptDonePayload
{
    [JsonPropertyName("ok")] public int Ok { get; set; }
    [JsonPropertyName("skip")] public int Skip { get; set; }
    [JsonPropertyName("issue")] public int Issue { get; set; }
}

public static class NativeCore
{
    private const string DllName = "rust_optimizer_core.dll";

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    public delegate void EventCallback(IntPtr kindPtr, IntPtr jsonPtr);

    // Keep delegate alive for lifetime of process
    private static EventCallback? _callbackKeepAlive;
    public static event Action<string, string>? OnEvent;

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    private static extern void core_free_string(IntPtr ptr);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    private static extern void core_init(EventCallback? cb);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr core_get_init_state();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void core_start_probe();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    private static extern void core_run_opt_steps(byte[] stepsJsonUtf8, [MarshalAs(UnmanagedType.I1)] bool nvidiaApp);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    private static extern void core_run_apps_install(byte[] indicesJsonUtf8, [MarshalAs(UnmanagedType.I1)] bool silent);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void core_open_app_site(nuint idx);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void core_bsod_scan();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void core_open_minidump();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void core_rec_refresh();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    private static extern void core_rec_migrate(byte[] targetUtf8, [MarshalAs(UnmanagedType.I1)] bool moveFiles, [MarshalAs(UnmanagedType.I1)] bool syncTemp);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void core_npi_prepare();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void core_npi_open_gui();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void core_npi_scan();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    private static extern void core_npi_apply(byte[] exeUtf8, byte[] modeUtf8);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr core_get_log_export_text();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr core_default_export_filename();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    private static extern long core_export_log_file(byte[] destUtf8);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void core_open_log_dir();

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void core_clear_log_view();

    private static byte[] ToUtf8Z(string s)
    {
        var bytes = Encoding.UTF8.GetBytes(s);
        var buf = new byte[bytes.Length + 1];
        Buffer.BlockCopy(bytes, 0, buf, 0, bytes.Length);
        return buf;
    }

    private static string TakeRustString(IntPtr ptr)
    {
        if (ptr == IntPtr.Zero) return "";
        try
        {
            return Marshal.PtrToStringUTF8(ptr) ?? "";
        }
        finally
        {
            core_free_string(ptr);
        }
    }

    public static void Initialize()
    {
        _callbackKeepAlive = (kindPtr, jsonPtr) =>
        {
            var kind = Marshal.PtrToStringUTF8(kindPtr) ?? "";
            var json = Marshal.PtrToStringUTF8(jsonPtr) ?? "";
            OnEvent?.Invoke(kind, json);
        };
        core_init(_callbackKeepAlive);
    }

    public static InitState GetInitState()
    {
        var json = TakeRustString(core_get_init_state());
        return JsonSerializer.Deserialize<InitState>(json) ?? new InitState();
    }

    public static void RunOptSteps(IEnumerable<int> steps, bool nvidiaApp) =>
        core_run_opt_steps(ToUtf8Z(JsonSerializer.Serialize(steps)), nvidiaApp);

    public static void RunAppsInstall(IEnumerable<int> indices, bool silent) =>
        core_run_apps_install(ToUtf8Z(JsonSerializer.Serialize(indices)), silent);

    public static void RecMigrate(string target, bool moveFiles, bool syncTemp) =>
        core_rec_migrate(ToUtf8Z(target), moveFiles, syncTemp);

    public static void NpiApply(string exe, string mode) =>
        core_npi_apply(ToUtf8Z(exe), ToUtf8Z(mode));

    public static string GetLogExportText() => TakeRustString(core_get_log_export_text());

    public static string GetDefaultExportFilename() => TakeRustString(core_default_export_filename());

    public static long ExportLogFile(string dest) => core_export_log_file(ToUtf8Z(dest));
}
