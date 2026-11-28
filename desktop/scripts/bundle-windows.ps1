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

# The MSVC toolchain and the statically linked ONNX Runtime need the VC++ runtime beside the exe.
# VCToolsRedistDir is set by a Visual Studio Developer PowerShell and by the Windows CI job.
$redistDir = $env:VCToolsRedistDir
if ([string]::IsNullOrWhiteSpace($redistDir)) {
    throw 'VCToolsRedistDir is not set; run from a Visual Studio Developer PowerShell or set it to the VC Redist folder'
}
$crtDir = Join-Path $redistDir 'x64\Microsoft.VC143.CRT'
if (-not (Test-Path -LiteralPath $crtDir -PathType Container)) {
    throw "Visual C++ runtime folder not found: $crtDir"
}
foreach ($name in @('vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll')) {
    $dll = Join-Path $crtDir $name
    if (-not (Test-Path -LiteralPath $dll -PathType Leaf)) {
        throw "Visual C++ runtime DLL not found: $dll"
    }
    Copy-Item -LiteralPath $dll -Destination (Join-Path $appDir $name)
}

$assetSource = Join-Path $repo 'app\src\main\assets'
Copy-Item -LiteralPath (Join-Path $assetSource 'discogs-effnet-bsdynamic-1.onnx') -Destination $assetsDir
Copy-Item -LiteralPath (Join-Path $assetSource 'discogs-effnet-bsdynamic-1.json') -Destination $assetsDir
Copy-Item -LiteralPath (Join-Path $assetSource 'moods') -Destination (Join-Path $assetsDir 'moods') -Recurse

Get-ChildItem -LiteralPath (Join-Path $desktop 'licences') -File | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination $licencesDir
}

$zip = Join-Path $dist 'Attic-windows-x64.zip'
if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
Compress-Archive -LiteralPath $appDir -DestinationPath $zip -CompressionLevel Optimal

Write-Host "Built $appDir and $zip"
