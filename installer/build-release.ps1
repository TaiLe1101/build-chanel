<#
.SYNOPSIS
    Auto YouTube Studio - Release Packager (Windows)
.DESCRIPTION
    Builds the release binary and packages a single-file Windows All-in-One installer (.exe):
      1. Reads version from Cargo.toml and runs `cargo build --release` (unless -SkipCargoBuild)
      2. Stages temporary payload in `dist\AutoYouTubeStudio-Setup\` (binary, remotion-template, cit-voice, scripts)
      3. Compiles single-file `dist\TYoutube-Installer-V<version>.exe` via Inno Setup 6 and cleans up staging files
.PARAMETER SkipCargoBuild
    Skip `cargo build --release` and reuse existing target\release\auto-youtube-studio.exe
.PARAMETER SkipInnoSetup
    Skip Inno Setup `.exe` build step
#>
[CmdletBinding()]
param(
    [switch]$SkipCargoBuild,
    [switch]$SkipInnoSetup
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$InstallerDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = Split-Path -Parent $InstallerDir
$CargoTomlPath = Join-Path $RepoRoot "Cargo.toml"
$DistDir = Join-Path $RepoRoot "dist"
$StageDir = Join-Path $DistDir "AutoYouTubeStudio-Setup"
$IssPath = Join-Path $InstallerDir "AutoYouTubeStudio.iss"

function Get-AppVersionFromCargoToml {
    param([string]$Path)
    if (-not (Test-Path $Path)) {
        throw "Cargo.toml not found at: $Path"
    }
    $inPackageSection = $false
    foreach ($line in (Get-Content -Path $Path -Encoding UTF8)) {
        $trimmed = $line.Trim()
        if ($trimmed -match '^\[(.+)\]$') {
            $inPackageSection = ($Matches[1].Trim() -eq "package")
            continue
        }
        if ($inPackageSection -and $trimmed -match '^version\s*=\s*"([^"]+)"') {
            return $Matches[1].Trim()
        }
    }
    throw "Could not read version field under [package] in $Path"
}

function Copy-RemotionTemplateForRelease {
    param([string]$SourceDir, [string]$DestDir)
    if (Test-Path $DestDir) {
        Remove-Item -Path $DestDir -Recurse -Force
    }
    New-Item -ItemType Directory -Path $DestDir -Force | Out-Null

    $excludedTopDirs = @("node_modules", ".remotion", "out")
    foreach ($item in (Get-ChildItem -Path $SourceDir -Force)) {
        if ($item.PSIsContainer -and ($excludedTopDirs -contains $item.Name)) {
            continue
        }
        $targetPath = Join-Path $DestDir $item.Name
        if ($item.PSIsContainer -and ($item.Name -ieq "public")) {
            New-Item -ItemType Directory -Path $targetPath -Force | Out-Null
            foreach ($pItem in (Get-ChildItem -Path $item.FullName -Force)) {
                $pTarget = Join-Path $targetPath $pItem.Name
                if ($pItem.PSIsContainer -and ($pItem.Name -ieq "audio")) {
                    New-Item -ItemType Directory -Path $pTarget -Force | Out-Null
                    foreach ($aItem in (Get-ChildItem -Path $pItem.FullName -Force)) {
                        if ($aItem.PSIsContainer -and ($aItem.Name -ieq "AutoEpisode")) {
                            continue
                        }
                        Copy-Item -Path $aItem.FullName -Destination (Join-Path $pTarget $aItem.Name) -Recurse -Force
                    }
                } else {
                    Copy-Item -Path $pItem.FullName -Destination $pTarget -Recurse -Force
                }
            }
        } else {
            Copy-Item -Path $item.FullName -Destination $targetPath -Recurse -Force
        }
    }
}

function Copy-CitVoiceForRelease {
    param([string]$SourceDir, [string]$DestDir)
    if (Test-Path $DestDir) {
        Remove-Item -Path $DestDir -Recurse -Force
    }
    New-Item -ItemType Directory -Path $DestDir -Force | Out-Null

    $excludedTopDirs = @(
        ".git", ".github", ".venv", "venv", "gpu_venv",
        "__pycache__", ".pytest_cache", "tests", "docs",
        "packaging", "app-desktop"
    )
    foreach ($item in (Get-ChildItem -Path $SourceDir -Force)) {
        if ($item.PSIsContainer -and ($excludedTopDirs -contains $item.Name)) {
            continue
        }
        $targetPath = Join-Path $DestDir $item.Name
        Copy-Item -Path $item.FullName -Destination $targetPath -Recurse -Force
    }
    Get-ChildItem -Path $DestDir -Directory -Recurse -Filter "__pycache__" -ErrorAction SilentlyContinue |
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
}

function Refresh-SessionPath {
    $machinePath = [Environment]::GetEnvironmentVariable("Path", "Machine")
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $entries = New-Object System.Collections.Generic.List[string]
    $seen = New-Object System.Collections.Generic.HashSet[string]([StringComparer]::OrdinalIgnoreCase)

    foreach ($block in @($machinePath, $userPath, $env:PATH)) {
        if ([string]::IsNullOrWhiteSpace($block)) { continue }
        foreach ($part in ($block -split ';')) {
            $trimmed = $part.Trim()
            if (-not [string]::IsNullOrWhiteSpace($trimmed) -and $seen.Add($trimmed)) {
                $entries.Add($trimmed)
            }
        }
    }
    $env:PATH = ($entries -join ';')
}

function Find-InnoSetupCompiler {
    $cmd = Get-Command "iscc.exe" -ErrorAction SilentlyContinue
    if ($null -ne $cmd) {
        return $cmd.Source
    }
    $candidates = @(
        (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe"),
        (Join-Path $env:ProgramFiles "Inno Setup 6\ISCC.exe"),
        (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe")
    )
    foreach ($path in $candidates) {
        if (-not [string]::IsNullOrWhiteSpace($path) -and (Test-Path $path)) {
            return $path
        }
    }
    return $null
}

function Ensure-InnoSetupCompiler {
    $iscc = Find-InnoSetupCompiler
    if ($null -ne $iscc) {
        return $iscc
    }

    Write-Host "  [INFO] Inno Setup 6 (iscc.exe) not found. Installing via winget..." -ForegroundColor Yellow
    $winget = Get-Command "winget" -ErrorAction SilentlyContinue
    if ($null -eq $winget) {
        throw "Inno Setup 6 (iscc.exe) not found and winget is unavailable. Install Inno Setup 6 from https://jrsoftware.org/isdl.php and retry."
    }

    $wingetArgs = @(
        "install", "--id", "JRSoftware.InnoSetup", "-e",
        "--accept-package-agreements", "--accept-source-agreements",
        "--silent"
    )
    $proc = Start-Process -FilePath $winget.Source -ArgumentList $wingetArgs -Wait -PassThru -NoNewWindow
    Refresh-SessionPath

    $iscc = Find-InnoSetupCompiler
    if ($null -ne $iscc) {
        Write-Host ("  [OK] Installed Inno Setup 6: {0}" -f $iscc) -ForegroundColor Green
        return $iscc
    }

    throw ("Inno Setup 6 installation via winget failed (exit code {0}) and iscc.exe was not found. Install manually from https://jrsoftware.org/isdl.php and retry." -f $proc.ExitCode)
}

$AppVersion = Get-AppVersionFromCargoToml -Path $CargoTomlPath
$InstallerExeName = "TYoutube-Installer-V$AppVersion.exe"
$InstallerExePath = Join-Path $DistDir $InstallerExeName

Write-Host ""
Write-Host "======================================================================" -ForegroundColor Cyan
Write-Host "   AUTO YOUTUBE STUDIO - WINDOWS RELEASE PACKAGER                     " -ForegroundColor White
Write-Host "======================================================================" -ForegroundColor Cyan
Write-Host ("  Version   : V{0} (from Cargo.toml)" -f $AppVersion) -ForegroundColor Gray
Write-Host ("  Repo root : {0}" -f $RepoRoot) -ForegroundColor Gray
Write-Host ("  Output    : {0}" -f $InstallerExePath) -ForegroundColor Gray
Write-Host ""

# Step 1: Build Release Binary
if (-not $SkipCargoBuild) {
    Write-Host "[1/3] Building release binary (cargo build --release)..." -ForegroundColor Cyan
    Push-Location $RepoRoot
    try {
        & cargo build --release
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release failed with exit code $LASTEXITCODE"
        }
    } finally {
        Pop-Location
    }
    Write-Host "  [OK] Release build completed." -ForegroundColor Green
} else {
    Write-Host "[1/3] Skipping cargo build --release (-SkipCargoBuild)." -ForegroundColor Yellow
}

$ReleaseExe = Join-Path $RepoRoot "target\release\auto-youtube-studio.exe"
if (-not (Test-Path $ReleaseExe)) {
    throw "Release binary not found at: $ReleaseExe"
}

$RemotionSource = Join-Path $RepoRoot "remotion-template"
if (-not (Test-Path (Join-Path $RemotionSource "package.json"))) {
    throw "remotion-template directory not found at: $RemotionSource"
}

$CitVoiceSource = Join-Path $RepoRoot "cit-voice"
if (-not (Test-Path (Join-Path $CitVoiceSource "apps\web_stream.py"))) {
    throw "cit-voice directory not found at: $CitVoiceSource"
}

# Step 2: Stage dist\AutoYouTubeStudio-Setup\
Write-Host ""
Write-Host "[2/3] Staging installer payload..." -ForegroundColor Cyan
if (-not (Test-Path $DistDir)) {
    New-Item -ItemType Directory -Path $DistDir -Force | Out-Null
}
if (Test-Path $StageDir) {
    Remove-Item -Path $StageDir -Recurse -Force
}
$StageAppDir = Join-Path $StageDir "app"
New-Item -ItemType Directory -Path $StageAppDir -Force | Out-Null

Copy-Item -Path $ReleaseExe -Destination (Join-Path $StageAppDir "auto-youtube-studio.exe") -Force
Copy-RemotionTemplateForRelease -SourceDir $RemotionSource -DestDir (Join-Path $StageAppDir "remotion-template")
Copy-CitVoiceForRelease -SourceDir $CitVoiceSource -DestDir (Join-Path $StageAppDir "cit-voice")

$InstallerFiles = @(
    "install.ps1",
    "Install-AutoYouTubeStudio.bat",
    "uninstall.ps1",
    "Uninstall-AutoYouTubeStudio.bat",
    "README-INSTALL.txt"
)
foreach ($file in $InstallerFiles) {
    $src = Join-Path $InstallerDir $file
    if (-not (Test-Path $src)) {
        throw "Missing required installer file: $src"
    }
    Copy-Item -Path $src -Destination (Join-Path $StageDir $file) -Force
}
Write-Host ("  [OK] Staged installer directory: {0}" -f $StageDir) -ForegroundColor Green

# Step 3: Build standalone single-file EXE installer via Inno Setup 6
Write-Host ""
Write-Host ("[3/3] Building single-file installer dist\{0} via Inno Setup 6..." -f $InstallerExeName) -ForegroundColor Cyan
if ($SkipInnoSetup) {
    Write-Host "  [INFO] Skipping Inno Setup (-SkipInnoSetup)." -ForegroundColor Yellow
} else {
    $iscc = Ensure-InnoSetupCompiler
    Write-Host ("  [INFO] Using ISCC: {0}" -f $iscc) -ForegroundColor Gray
    if (Test-Path $InstallerExePath) {
        Remove-Item -Path $InstallerExePath -Force
    }
    & $iscc ("/DMyAppVersion={0}" -f $AppVersion) $IssPath
    if ($LASTEXITCODE -ne 0) {
        throw "Inno Setup compiler (iscc.exe) failed with exit code $LASTEXITCODE"
    }
    if (-not (Test-Path $InstallerExePath) -or ((Get-Item $InstallerExePath).Length -eq 0)) {
        throw "Valid installer output not found at: $InstallerExePath"
    }
    $exeSizeMb = [Math]::Round(((Get-Item $InstallerExePath).Length / 1MB), 2)
    Write-Host ("  [OK] Created single-file Windows installer: {0} ({1} MB)" -f $InstallerExePath, $exeSizeMb) -ForegroundColor Green

    if (Test-Path $StageDir) {
        Remove-Item -Path $StageDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    $legacyZip = Join-Path $DistDir "AutoYouTubeStudio-Windows-Installer.zip"
    if (Test-Path $legacyZip) {
        Remove-Item -Path $legacyZip -Force -ErrorAction SilentlyContinue
    }
}

Write-Host ""
Write-Host "======================================================================" -ForegroundColor Green
Write-Host "   INSTALLER BUILD COMPLETE!                                          " -ForegroundColor Green
Write-Host "======================================================================" -ForegroundColor Green
Write-Host ("  - Version       : V{0}" -f $AppVersion) -ForegroundColor White
if (Test-Path $InstallerExePath) {
    $finalExeSizeMb = [Math]::Round(((Get-Item $InstallerExePath).Length / 1MB), 2)
    Write-Host ("  - Installer EXE : {0} ({1} MB)" -f $InstallerExePath, $finalExeSizeMb) -ForegroundColor Cyan
}
Write-Host ""
