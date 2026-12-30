param(
    [Parameter(Mandatory = $true)]
    [string]$ExePath,
    [string]$OutDir = "ui-smoke-out",
    [int]$SoakSeconds = 8
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

Add-Type @"
using System;
using System.Runtime.InteropServices;

public static class WinCap {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT {
        public int Left, Top, Right, Bottom;
    }

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

    [DllImport("user32.dll")]
    public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint nFlags);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    [DllImport("user32.dll")]
    public static extern bool RedrawWindow(IntPtr hWnd, IntPtr lprcUpdate, IntPtr hrgnUpdate, uint flags);

    [DllImport("user32.dll")]
    public static extern IntPtr SendMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);
}
"@

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$fullExe = (Resolve-Path $ExePath).Path
Write-Host "Starting $fullExe ..."
$proc = Start-Process -FilePath $fullExe -PassThru

# 1. Wait for main window handle (up to 15s)
$hwnd = [IntPtr]::Zero
for ($i = 0; $i -lt 30; $i++) {
    Start-Sleep -Milliseconds 500
    $proc.Refresh()
    if ($proc.HasExited) {
        throw "Process exited prematurely during startup with exit code $($proc.ExitCode)"
    }
    if ($proc.MainWindowHandle -ne [IntPtr]::Zero) {
        $hwnd = $proc.MainWindowHandle
        break
    }
}
if ($hwnd -eq [IntPtr]::Zero) {
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    throw "Timed out waiting for MainWindowHandle"
}
Write-Host "MainWindowHandle: $hwnd (PID $($proc.Id))"

# 2. Soak test: ensure no crash after 2-3s background probe arrives
for ($s = 1; $s -le $SoakSeconds; $s++) {
    Start-Sleep -Seconds 1
    $proc.Refresh()
    if ($proc.HasExited) {
        Write-Host "::error::Process crashed during soak at ${s}s (exit code $($proc.ExitCode))"
        throw "Process crashed at ${s}s with exit code $($proc.ExitCode)"
    }
    Write-Host "  Alive at ${s}s"
}

function Save-WindowCapture {
    param([IntPtr]$Handle, [string]$OutFile)

    [WinCap]::ShowWindow($Handle, 9) | Out-Null # SW_RESTORE
    [WinCap]::SetForegroundWindow($Handle) | Out-Null
    # RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN (0x0181)
    [WinCap]::RedrawWindow($Handle, [IntPtr]::Zero, [IntPtr]::Zero, 0x0181) | Out-Null
    Start-Sleep -Milliseconds 400

    $rect = New-Object WinCap+RECT
    [WinCap]::GetWindowRect($Handle, [ref]$rect) | Out-Null
    $w = [Math]::Max(1, $rect.Right - $rect.Left)
    $h = [Math]::Max(1, $rect.Bottom - $rect.Top)
    Write-Host "  Window rect: ${w}x${h} at ($($rect.Left), $($rect.Top))"

    $bmp = New-Object System.Drawing.Bitmap($w, $h)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $hdc = $g.GetHdc()
    # PW_RENDERFULLCONTENT = 2
    $ok = [WinCap]::PrintWindow($Handle, $hdc, 2)
    $g.ReleaseHdc($hdc)
    if (-not $ok) {
        Write-Host "  PrintWindow(PW_RENDERFULLCONTENT) returned false, trying PrintWindow(0)..."
        $hdc = $g.GetHdc()
        $ok = [WinCap]::PrintWindow($Handle, $hdc, 0)
        $g.ReleaseHdc($hdc)
    }
    if (-not $ok) {
        Write-Host "  PrintWindow returned false, falling back to CopyFromScreen..."
        $g.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size($w, $h)))
    }
    $g.Dispose()
    $bmp.Save($OutFile, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    Write-Host "  Saved $OutFile"
}

$WM_COMMAND = 0x0111
$ID_NAV_OPT         = 50
$ID_NAV_TOOLS       = 51
$ID_NAV_APPS        = 52
$ID_NAV_LOGS        = 53
$ID_SETTINGS_TOGGLE = 60

# 3. Capture all 4 hero pages + settings drawer states
Save-WindowCapture -Handle $hwnd -OutFile (Join-Path $OutDir "page-0-optimize.png")

[WinCap]::SendMessage($hwnd, $WM_COMMAND, [IntPtr]$ID_SETTINGS_TOGGLE, [IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 700
Save-WindowCapture -Handle $hwnd -OutFile (Join-Path $OutDir "page-0-settings.png")

[WinCap]::SendMessage($hwnd, $WM_COMMAND, [IntPtr]$ID_NAV_APPS, [IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 700
$proc.Refresh()
if ($proc.HasExited) { throw "Process exited after switching to Apps page ($($proc.ExitCode))" }
Save-WindowCapture -Handle $hwnd -OutFile (Join-Path $OutDir "page-2-apps.png")

[WinCap]::SendMessage($hwnd, $WM_COMMAND, [IntPtr]$ID_SETTINGS_TOGGLE, [IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 700
Save-WindowCapture -Handle $hwnd -OutFile (Join-Path $OutDir "page-2-apps-settings.png")

[WinCap]::SendMessage($hwnd, $WM_COMMAND, [IntPtr]$ID_NAV_TOOLS, [IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 700
$proc.Refresh()
if ($proc.HasExited) { throw "Process exited after switching to Tools page ($($proc.ExitCode))" }
Save-WindowCapture -Handle $hwnd -OutFile (Join-Path $OutDir "page-1-tools.png")

[WinCap]::SendMessage($hwnd, $WM_COMMAND, [IntPtr]$ID_SETTINGS_TOGGLE, [IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 700
Save-WindowCapture -Handle $hwnd -OutFile (Join-Path $OutDir "page-1-tools-settings.png")

[WinCap]::SendMessage($hwnd, $WM_COMMAND, [IntPtr]$ID_NAV_LOGS, [IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 700
$proc.Refresh()
if ($proc.HasExited) { throw "Process exited after switching to Logs page ($($proc.ExitCode))" }
Save-WindowCapture -Handle $hwnd -OutFile (Join-Path $OutDir "page-3-logs.png")

# Switch back to Optimize page cleanly
[WinCap]::SendMessage($hwnd, $WM_COMMAND, [IntPtr]$ID_NAV_OPT, [IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 400

# Also capture full primary screen as secondary check
try {
    $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $sbmp = New-Object System.Drawing.Bitmap($bounds.Width, $bounds.Height)
    $sg = [System.Drawing.Graphics]::FromImage($sbmp)
    $sg.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $sg.Dispose()
    $sbmp.Save((Join-Path $OutDir "screen-full.png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $sbmp.Dispose()
    Write-Host "  Saved screen-full.png ($($bounds.Width)x$($bounds.Height))"
} catch {
    Write-Host "  screen-full capture skipped: $($_.Exception.Message)"
}

# 4. Graceful close
$proc.CloseMainWindow() | Out-Null
if (-not $proc.WaitForExit(3000)) {
    Write-Host "  Force stopping PID $($proc.Id)"
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
}
Write-Host "App closed cleanly."

# 5. Collect persistent diagnostic logs
$logDirs = @(
    (Join-Path $env:APPDATA "rust-optimizer\logs"),
    (Join-Path $env:TEMP "rust-optimizer\logs")
)
foreach ($d in $logDirs) {
    if (Test-Path $d) {
        Get-ChildItem -Path $d -Filter "*.log" | ForEach-Object {
            Copy-Item $_.FullName -Destination $OutDir -Force
            Write-Host "Collected log: $($_.Name)"
            Write-Host "--- $($_.Name) ---"
            Get-Content $_.FullName -Raw
            Write-Host "--- end $($_.Name) ---"
        }
    }
}
