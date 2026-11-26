# Builds a Windows release folder in desktop\dist\Attic and zips it beside the folder.
# Usage: powershell -ExecutionPolicy Bypass -File desktop\scripts\bundle-windows.ps1
# ATTIC_TARGET overrides the Cargo target folder. ISCC packaging\windows\Attic.iss builds the
# installer from the same folder after this script has run.
$ErrorActionPreference = 'Stop'

$desktop = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$repo = (Resolve-Path (Join-Path $desktop '..')).Path
Set-Location $desktop
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"

$target = if ($env:ATTIC_TARGET) { $env:ATTIC_TARGET } else { Join-Path $env:LOCALAPPDATA 'attic-desktop-target' }
$env:CARGO_TARGET_DIR = $target
$env:CARGO_TERM_COLOR = 'never'

Write-Host '+ cargo build -p attic-app --release'
& cargo build -p attic-app --release
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }

$exe = Join-Path $target 'release\attic.exe'
if (-not (Test-Path -LiteralPath $exe)) { throw "missing binary: $exe" }

$dist = Join-Path $desktop 'dist'
$appDir = Join-Path $dist 'Attic'
$assetsDir = Join-Path $appDir 'assets'
$licencesDir = Join-Path $appDir 'licences'
if (Test-Path -LiteralPath $appDir) { Remove-Item -LiteralPath $appDir -Recurse -Force }
New-Item -ItemType Directory -Path $assetsDir -Force | Out-Null
New-Item -ItemType Directory -Path $licencesDir -Force | Out-Null

Copy-Item -LiteralPath $exe -Destination (Join-Path $appDir 'attic.exe')
$assetSource = Join-Path $repo 'app\src\main\assets'
Copy-Item -LiteralPath (Join-Path $assetSource 'discogs-effnet-bsdynamic-1.onnx') -Destination $assetsDir
Copy-Item -LiteralPath (Join-Path $assetSource 'discogs-effnet-bsdynamic-1.json') -Destination $assetsDir
Copy-Item -LiteralPath (Join-Path $assetSource 'moods') -Destination (Join-Path $assetsDir 'moods') -Recurse

$licences = @(Join-Path $repo 'LICENSE')
$licences += Get-ChildItem -LiteralPath (Join-Path $repo 'third_party') -File | ForEach-Object { $_.FullName }
foreach ($licence in $licences) {
    Copy-Item -LiteralPath $licence -Destination $licencesDir
}

$zip = Join-Path $dist 'Attic-windows-x64.zip'
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
Compress-Archive -LiteralPath $appDir -DestinationPath $zip -CompressionLevel Optimal

Write-Host "Built $appDir and $zip"
