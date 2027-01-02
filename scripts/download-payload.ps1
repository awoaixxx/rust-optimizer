# Download official payloads and prepare slim subsets for embedding.
# v0.1.1 slimming: payloads are zstd-compressed in build.rs, but installers
# are already internally compressed, so the real cuts are:
#  - DirectX: only the Jun2010 subset of the 100 MB redist (~9 MB)
#  - .NET 3.5: x86+x64 chain of the official 242 MB dotnetfx35.exe,
#    dropping ia64 and Vista-era MSU updates
#  - .NET 4.8: not embedded (in-box on Win10 1903+/Win11; online if missing)
#  - WinRAR: sry's supplied 6.02 installer, committed in payloads/
# Sources verified 2026-12-30 (all HTTP 200). Downloaded binaries NOT committed.
$ErrorActionPreference = 'Stop'
trap { Write-Host "::error::download-payload failed: $($_.Exception.Message) at line $($_.InvocationInfo.ScriptLineNumber)"; exit 1 }
$ProgressPreference = 'SilentlyContinue'
New-Item -ItemType Directory -Force payload | Out-Null
New-Item -ItemType Directory -Force payload-tree\directx | Out-Null
New-Item -ItemType Directory -Force payload-tree\dotnet35 | Out-Null
$tmp = Join-Path $PWD 'payload-tmp'
New-Item -ItemType Directory -Force $tmp | Out-Null

function Get-Payload($name, $url, $dest) {
  Write-Host "Downloading $name <- $url"
  Invoke-WebRequest -Uri $url -OutFile $dest -UseBasicParsing
  $size = (Get-Item $dest).Length
  if ($size -lt 100000) { throw "$name suspiciously small: $size bytes" }
  Write-Host "  OK $size bytes"
}

# --- VC++ redistributables (Microsoft official) ---
$vc = @(
  @{ Name='vc2005_x86.exe'; Url='https://download.microsoft.com/download/8/B/4/8B42259F-5D70-43F4-AC2E-4B208FD8D66A/vcredist_x86.EXE' },
  @{ Name='vc2005_x64.exe'; Url='https://download.microsoft.com/download/8/B/4/8B42259F-5D70-43F4-AC2E-4B208FD8D66A/vcredist_x64.EXE' },
  @{ Name='vc2008_x86.exe'; Url='https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x86.exe' },
  @{ Name='vc2008_x64.exe'; Url='https://download.microsoft.com/download/5/D/8/5D8C65CB-C849-4025-8E95-C3966CAFD8AE/vcredist_x64.exe' },
  @{ Name='vc2010_x86.exe'; Url='https://download.microsoft.com/download/1/6/5/165255E7-1014-4D0A-B094-B6A430A6BFFC/vcredist_x86.exe' },
  @{ Name='vc2010_x64.exe'; Url='https://download.microsoft.com/download/1/6/5/165255E7-1014-4D0A-B094-B6A430A6BFFC/vcredist_x64.exe' },
  @{ Name='vc2012_x86.exe'; Url='https://download.microsoft.com/download/1/6/B/16B06F60-3B20-4FF2-B699-5E9B7962F9AE/VSU_4/vcredist_x86.exe' },
  @{ Name='vc2012_x64.exe'; Url='https://download.microsoft.com/download/1/6/B/16B06F60-3B20-4FF2-B699-5E9B7962F9AE/VSU_4/vcredist_x64.exe' },
  @{ Name='vc2013_x86.exe'; Url='https://download.microsoft.com/download/2/E/6/2E61CFA4-993B-4DD4-91DA-3737CD5CD6E3/vcredist_x86.exe' },
  @{ Name='vc2013_x64.exe'; Url='https://download.microsoft.com/download/2/E/6/2E61CFA4-993B-4DD4-91DA-3737CD5CD6E3/vcredist_x64.exe' },
  @{ Name='vc14_x86.exe';   Url='https://aka.ms/vc14/vc_redist.x86.exe' },
  @{ Name='vc14_x64.exe';   Url='https://aka.ms/vc14/vc_redist.x64.exe' }
)
foreach ($it in $vc) { Get-Payload $it.Name $it.Url (Join-Path 'payload' $it.Name) }

# --- DirectX June 2010 redist -> Jun2010 subset ---
$dxExe = Join-Path $tmp 'directx_Jun2010_redist.exe'
Get-Payload 'directx_Jun2010_redist.exe' 'https://download.microsoft.com/download/8/4/A/84A35BF1-DAFE-4AE8-82AF-AD2AE20B6B14/directx_Jun2010_redist.exe' $dxExe
$dxExtract = Join-Path $tmp 'dx-extract'
New-Item -ItemType Directory -Force $dxExtract | Out-Null
$p = Start-Process $dxExe -ArgumentList '/Q', "/T:$dxExtract" -Wait -PassThru -WindowStyle Hidden
Write-Host "DirectX redist extract exit code $($p.ExitCode), files: $((Get-ChildItem $dxExtract).Count)"
$keep = @('DXSETUP.exe','DSETUP.dll','dsetup32.dll','dxupdate.cab')
Get-ChildItem $dxExtract -File | Where-Object {
  $keep -contains $_.Name -or $_.Name -like 'Jun2010_*' -or
  $_.Name -like 'Feb2010_X3DAudio_*' -or $_.Name -like 'Apr2007_xinput_*'
} | Copy-Item -Destination 'payload-tree\directx'
if (-not (Test-Path 'payload-tree\directx\DXSETUP.exe')) { throw 'DirectX subset missing DXSETUP.exe' }
$dxSize = (Get-ChildItem 'payload-tree\directx' | Measure-Object Length -Sum).Sum
Write-Host "DirectX subset: $((Get-ChildItem 'payload-tree\directx').Count) files, $dxSize bytes"

# --- .NET Framework 3.5 SP1 official full package -> x86+x64 chain ---
$netExe = Join-Path $tmp 'dotnetfx35.exe'
Get-Payload 'dotnetfx35.exe' 'https://download.microsoft.com/download/2/0/E/20E90413-712F-438C-988E-FDAA79A8AC3D/dotnetfx35.exe' $netExe
$netExtract = Join-Path $tmp 'net35-extract'
New-Item -ItemType Directory -Force $netExtract | Out-Null
# The SFX extraction switches (/x, /extract) do not work on this package;
# 7-Zip (preinstalled on the runner) or WinRAR unpacks the embedded cab directly.
$sevenZip = (Get-Command 7z -ErrorAction SilentlyContinue).Source
if (-not $sevenZip -and (Test-Path 'C:\Program Files\7-Zip\7z.exe')) {
  $sevenZip = 'C:\Program Files\7-Zip\7z.exe'
}
if ($sevenZip) {
  Write-Host "Extracting dotnetfx35.exe with $sevenZip"
  & $sevenZip x $netExe "-o$netExtract" -y | Select-Object -Last 5
  Write-Host "7z exit code $LASTEXITCODE"
} else {
  $winrar = (Get-Command WinRAR -ErrorAction SilentlyContinue).Source
  if (-not $winrar -and (Test-Path 'C:\Program Files\WinRAR\WinRAR.exe')) {
    $winrar = 'C:\Program Files\WinRAR\WinRAR.exe'
  }
  if (-not $winrar) { throw 'Neither 7z nor WinRAR found to extract dotnetfx35.exe' }
  Write-Host "Extracting dotnetfx35.exe with $winrar"
  $p = Start-Process $winrar -ArgumentList 'x', '-y', '-ibck', $netExe, "$netExtract\" -Wait -PassThru
  Write-Host "WinRAR exit code $($p.ExitCode)"
}
$setup = Get-ChildItem $netExtract -Recurse -Filter 'dotNetFx35setup.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $setup) {
  Get-ChildItem $netExtract -Recurse | Select-Object -First 50 FullName | Format-Table
  throw 'dotnetfx35 extraction failed: dotNetFx35setup.exe not found'
}
# Copy the tree, dropping ia64 payloads and Vista-era MSU updates (dotNetMSP).
$srcRoot = $netExtract
Get-ChildItem $srcRoot -Recurse -File | ForEach-Object {
  $rel = $_.FullName.Substring($srcRoot.Length).TrimStart('\')
  if ($rel -match '(?i)(^|\\)ia64(\\|$)' -or $rel -match '(?i)ia64' -or $rel -match '(?i)dotNetMSP') { return }
  $dest = Join-Path 'payload-tree\dotnet35' $rel
  New-Item -ItemType Directory -Force (Split-Path $dest) | Out-Null
  Copy-Item $_.FullName $dest
}
$netSetup = Get-ChildItem 'payload-tree\dotnet35' -Recurse -Filter 'dotNetFx35setup.exe' | Select-Object -First 1
if (-not $netSetup) { throw '.NET 3.5 subset missing dotNetFx35setup.exe' }
$netSize = (Get-ChildItem 'payload-tree\dotnet35' -Recurse -File | Measure-Object Length -Sum).Sum
Write-Host ".NET 3.5 subset: $((Get-ChildItem 'payload-tree\dotnet35' -Recurse -File).Count) files, $netSize bytes, setup at $($netSetup.FullName)"

Write-Host 'Payload summary:'
Get-ChildItem payload | Format-Table Name, Length
Write-Host "WinRAR (committed): $((Get-Item 'payloads\WinRAR_v7.30_x64_SC.exe').Length) bytes"
