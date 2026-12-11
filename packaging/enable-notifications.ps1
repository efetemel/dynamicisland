# Official Windows Sparse Package registration for UserNotificationListener
# Grants Dinamik Ada official access to read Discord, WhatsApp, Telegram, and Windows notifications.
# Requires Windows Developer Mode (Settings > System > For developers > Developer Mode).

$ErrorActionPreference = "Stop"

$pkgDir = $PSScriptRoot
$rootDir = Split-Path -Parent $pkgDir
$exeDir = Join-Path $rootDir "target\release"
$exePath = Join-Path $exeDir "dynamic-island.exe"

if (-not (Test-Path $exePath)) {
    Write-Error "dynamic-island.exe bulunamadi: $exePath. Once 'cargo build --release' calistirin."
    exit 1
}

# Generate clean minimal PNG icons required by AppxManifest if not present
$assetsDir = Join-Path $pkgDir "Assets"
if (-not (Test-Path $assetsDir)) {
    New-Item -ItemType Directory -Path $assetsDir | Out-Null
}

Add-Type -AssemblyName System.Drawing
function New-IslandIcon([string]$Path, [int]$Size) {
    if (Test-Path $Path) { return }
    $bmp = New-Object System.Drawing.Bitmap($Size, $Size)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.Clear([System.Drawing.Color]::Transparent)
    $bgBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 16, 18, 22))
    $dotBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 56, 169, 232))
    $pad = [int]($Size * 0.14)
    $pillH = [int]($Size * 0.34)
    $pillY = [int](($Size - $pillH) / 2)
    $g.FillRectangle($bgBrush, $pad, $pillY, $Size - 2 * $pad, $pillH)
    $dotS = [int]($Size * 0.14)
    $g.FillEllipse($dotBrush, $pad + [int]($Size * 0.12), [int](($Size - $dotS) / 2), $dotS, $dotS)
    $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose()
    $bmp.Dispose()
}

New-IslandIcon (Join-Path $assetsDir "StoreLogo.png") 50
New-IslandIcon (Join-Path $assetsDir "Square44x44Logo.png") 44
New-IslandIcon (Join-Path $assetsDir "Square150x150Logo.png") 150

# Copy manifest & Assets next to exe? No, ExternalLocation points directly to $exeDir!
Write-Host "Dinamik Ada Sparse Package kaydediliyor (ExternalLocation: $exeDir)..." -ForegroundColor Cyan

# Remove previous registration if present
Get-AppxPackage -Name "DynamicIsland.Desktop" -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue

Add-AppxPackage -Register (Join-Path $pkgDir "AppxManifest.xml") -ExternalLocation $exeDir

Write-Host ""
Write-Host "Basarili! Dinamik Ada resmi Windows kimligi ile kaydedildi." -ForegroundColor Green
Write-Host "Simdi Baslat Menusunden 'Dinamik Ada' olarak baslatabilirsiniz." -ForegroundColor Green
Write-Host "Not: Windows Ayarlar > Gizlilik ve guvenlik > Bildirimler bolumunde erisimin acik oldugundan emin olun." -ForegroundColor Yellow
