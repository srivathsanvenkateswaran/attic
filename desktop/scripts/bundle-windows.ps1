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

# Returns the x64 CRT folder under a VC Redist MSVC version folder. Visual Studio names the folder
# after the toolset it ships, so match the pattern instead of assuming a particular version.
function Get-CrtDir {
    param([Parameter(Mandatory)][string]$RedistDir)

    $x64 = Join-Path $RedistDir 'x64'
    $crt = if (Test-Path -LiteralPath $x64 -PathType Container) {
        Get-ChildItem -LiteralPath $x64 -Directory -Filter 'Microsoft.VC*.CRT' |
            Sort-Object Name -Descending |
            Select-Object -First 1
    }
    if (-not $crt) {
        throw "Visual C++ runtime folder not found under $x64 (expected Microsoft.VC*.CRT)"
    }
    return $crt.FullName
}

# The MSVC toolchain and the statically linked ONNX Runtime need the VC++ runtime beside the exe.
# VCToolsRedistDir is set by a Visual Studio Developer PowerShell and by the Windows CI job.
# Without it, use the version from the same Visual Studio installation vswhere finds.
$redistDir = $env:VCToolsRedistDir
if ([string]::IsNullOrWhiteSpace($redistDir)) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (-not (Test-Path -LiteralPath $vswhere -PathType Leaf)) {
        throw "vswhere.exe not found: $vswhere"
    }
    $vs = & $vswhere -latest -products * -property installationPath
    if ([string]::IsNullOrWhiteSpace($vs)) {
        throw 'Visual Studio installation not found; set VCToolsRedistDir to the VC Redist MSVC version folder'
    }
    $versionFile = Join-Path $vs 'VC\Auxiliary\Build\Microsoft.VCRedistVersion.default.txt'
    if (-not (Test-Path -LiteralPath $versionFile -PathType Leaf)) {
        throw "VC++ redist version file not found: $versionFile"
    }
    $version = (Get-Content -LiteralPath $versionFile -TotalCount 1).Trim()
    if ([string]::IsNullOrWhiteSpace($version)) {
        throw "no VC++ redist version in $versionFile"
    }
    $redistDir = Join-Path $vs "VC\Redist\MSVC\$version"
}
$crtDir = Get-CrtDir -RedistDir $redistDir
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
