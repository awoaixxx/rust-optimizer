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
    public static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    [DllImport("user32.dll")]
    public static extern bool SetCursorPos(int X, int Y);

    [DllImport("user32.dll")]
    public static extern void mouse_event(uint dwFlags, int dx, int dy, uint dwData, UIntPtr dwExtraInfo);

    [DllImport("user32.dll")]
    public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);
}
"@

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$fullExe = (Resolve-Path $ExePath).Path
$exeDir = Split-Path -Parent $fullExe
$crashLog = Join-Path $env:TEMP "winui3-crash.log"
if (Test-Path $crashLog) { Remove-Item $crashLog -Force -ErrorAction SilentlyContinue }
Write-Host "Starting $fullExe (cwd: $exeDir) ..."
$proc = Start-Process -FilePath $fullExe -WorkingDirectory $exeDir -PassThru

# 1. Wait for main window handle (up to 20s)
$hwnd = [IntPtr]::Zero
for ($i = 0; $i -lt 40; $i++) {
    Start-Sleep -Milliseconds 500
    $proc.Refresh()
    if ($proc.HasExited) {
        if (Test-Path $crashLog) {
            Write-Host "=== winui3-crash.log ==="
            Get-Content $crashLog -Raw | Write-Host
        } else {
            Write-Host "=== winui3-crash.log NOT created ==="
        }
        Write-Host "=== Key files in $exeDir ==="
        Get-ChildItem $exeDir -File | Where-Object { $_.Name -match '\.(pri|xbf|exe|dll|json)$' } | Select-Object -First 30 Name, Length | Format-Table | Out-String | Write-Host
        Write-Host "=== Recent Application Event Log ==="
        Get-WinEvent -LogName Application -MaxEvents 8 -ErrorAction SilentlyContinue |
            Where-Object { $_.TimeCreated -gt (Get-Date).AddMinutes(-2) } |
            ForEach-Object { Write-Host "[$($_.TimeCreated)] $($_.ProviderName) ($($_.Id)): $($_.Message)" }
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

# 2. Soak test (also gives WebView2 + background probe time to paint)
for ($s = 1; $s -le $SoakSeconds; $s++) {
    Start-Sleep -Seconds 1
    $proc.Refresh()
    if ($proc.HasExited) {
        throw "Process crashed at ${s}s with exit code $($proc.ExitCode)"
    }
    Write-Host "  Alive at ${s}s"
}

function Focus-AppWindow {
    param([IntPtr]$Handle)
    # HWND_TOPMOST temporarily so terminal window never covers our screenshot
    [WinCap]::ShowWindow($Handle, 9) | Out-Null
    [WinCap]::SetWindowPos($Handle, [IntPtr](-1), 0, 0, 0, 0, 0x0003) | Out-Null
    [WinCap]::SetForegroundWindow($Handle) | Out-Null
    Start-Sleep -Milliseconds 250
    $rect = New-Object WinCap+RECT
    [WinCap]::GetWindowRect($Handle, [ref]$rect) | Out-Null
    # Click harmless empty space inside stage header area to ensure WebView2 holds keyboard focus
    $cx = $rect.Left + 340
    $cy = $rect.Top + 32
    [WinCap]::SetCursorPos($cx, $cy) | Out-Null
    [WinCap]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    [WinCap]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 180
}

function Save-ScreenRegion {
    param([IntPtr]$Handle, [string]$OutFile)
    $rect = New-Object WinCap+RECT
    [WinCap]::GetWindowRect($Handle, [ref]$rect) | Out-Null
    $w = [Math]::Max(1, $rect.Right - $rect.Left)
    $h = [Math]::Max(1, $rect.Bottom - $rect.Top)
    Write-Host "  Window rect: ${w}x${h} at ($($rect.Left), $($rect.Top))"
    $bmp = New-Object System.Drawing.Bitmap($w, $h)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size($w, $h)))
    $g.Dispose()
    $bmp.Save($OutFile, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    Write-Host "  Saved $OutFile"
}

Focus-AppWindow -Handle $hwnd
Start-Sleep -Milliseconds 600

# 3. Capture Optimize hero + desktop translucency + Settings drawer + Apps / Tools / Logs pages
Save-ScreenRegion -Handle $hwnd -OutFile (Join-Path $OutDir "page-0-optimize.png")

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

[System.Windows.Forms.SendKeys]::SendWait("%s")
Start-Sleep -Milliseconds 700
Save-ScreenRegion -Handle $hwnd -OutFile (Join-Path $OutDir "page-0-settings.png")

[System.Windows.Forms.SendKeys]::SendWait("%2")
Start-Sleep -Milliseconds 700
Save-ScreenRegion -Handle $hwnd -OutFile (Join-Path $OutDir "page-2-apps.png")

[System.Windows.Forms.SendKeys]::SendWait("%3")
Start-Sleep -Milliseconds 700
Save-ScreenRegion -Handle $hwnd -OutFile (Join-Path $OutDir "page-1-tools.png")

[System.Windows.Forms.SendKeys]::SendWait("%4")
Start-Sleep -Milliseconds 700
Save-ScreenRegion -Handle $hwnd -OutFile (Join-Path $OutDir "page-3-logs.png")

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
            Get-Content $_.FullName -Raw
        }
    }
}
