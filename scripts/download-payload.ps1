# Download official payload installers into payload/ for embedding.
# Sources verified 2026-12-30 (all HTTP 200). Binaries are NOT committed.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
New-Item -ItemType Directory -Force payload | Out-Null

$items = @(
  # VC++ redistributables (Microsoft official)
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
  @{ Name='vc14_x64.exe';   Url='https://aka.ms/vc14/vc_redist.x64.exe' },
  # DirectX June 2010 redist (Microsoft official, 95.6 MB)
  @{ Name='directx_Jun2010_redist.exe'; Url='https://download.microsoft.com/download/8/4/A/84A35BF1-DAFE-4AE8-82AF-AD2AE20B6B14/directx_Jun2010_redist.exe' },
  # .NET Framework 4.8 offline installer (Microsoft fwlink)
  @{ Name='ndp48.exe'; Url='https://go.microsoft.com/fwlink/?linkid=2088631' },
  # WinRAR 7.30 x64 (rarlab official)
  @{ Name='winrar-x64.exe'; Url='https://www.rarlab.com/rar/winrar-x64-730.exe' }
)

foreach ($it in $items) {
  $dest = Join-Path 'payload' $it.Name
  Write-Host "Downloading $($it.Name) <- $($it.Url)"
  Invoke-WebRequest -Uri $it.Url -OutFile $dest -UseBasicParsing
  $size = (Get-Item $dest).Length
  if ($size -lt 100000) { throw "$($it.Name) suspiciously small: $size bytes" }
  Write-Host "  OK $size bytes"
}
Write-Host "All payloads downloaded."
Get-ChildItem payload | Format-Table Name, Length
