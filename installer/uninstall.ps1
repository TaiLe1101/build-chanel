<#
.SYNOPSIS
    Auto YouTube Studio - Uninstaller (PowerShell 5.1+)
.DESCRIPTION
    Uninstalls Auto YouTube Studio, removes Desktop/Start Menu shortcuts, and cleans up
    application directories. Prompts whether to keep or delete personal data (data\, output\).
.PARAMETER InstallDir
    Installation directory (default: %LOCALAPPDATA%\AutoYouTubeStudio)
.PARAMETER DeleteUserData
    Delete data\ and output\ without prompting
.PARAMETER KeepUserData
    Keep data\ and output\ without prompting
#>
[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "AutoYouTubeStudio"),
    [switch]$DeleteUserData,
    [switch]$KeepUserData
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Remove-UserPathEntry {
    param([string]$Directory)
    $currentUserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ([string]::IsNullOrWhiteSpace($currentUserPath)) {
        return
    }
    $normTarget = $Directory.TrimEnd('\')
    $parts = @($currentUserPath -split ';' | Where-Object {
        (-not [string]::IsNullOrWhiteSpace($_)) -and ($_.Trim().TrimEnd('\') -ine $normTarget)
    })
    $newPath = ($parts -join ';')
    if ($newPath -ne $currentUserPath) {
        [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
        Write-Host ("  [OK]   Removed from User PATH: {0}" -f $normTarget) -ForegroundColor Green
    }
}

Write-Host ""
Write-Host "======================================================================" -ForegroundColor Yellow
Write-Host "   AUTO YOUTUBE STUDIO - UNINSTALLER                                  " -ForegroundColor White
Write-Host "======================================================================" -ForegroundColor Yellow
Write-Host ("  Install Dir: {0}" -f $InstallDir) -ForegroundColor Gray
Write-Host ""

# 1. Stop running process if active
$running = Get-Process -Name "auto-youtube-studio" -ErrorAction SilentlyContinue
if ($running) {
    Write-Host "  [INFO] Stopping Auto YouTube Studio..." -ForegroundColor Gray
    $running | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 800
}

# 2. Remove Desktop & Start Menu shortcuts
$desktopShortcut = Join-Path ([Environment]::GetFolderPath("Desktop")) "Auto YouTube Studio.lnk"
if (Test-Path $desktopShortcut) {
    Remove-Item -Path $desktopShortcut -Force -ErrorAction SilentlyContinue
    Write-Host "  [OK]   Removed Desktop shortcut." -ForegroundColor Green
}

$startMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Auto YouTube Studio"
if (Test-Path $startMenuDir) {
    Remove-Item -Path $startMenuDir -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "  [OK]   Removed Start Menu shortcuts." -ForegroundColor Green
}

# 3. Clean up portable tool PATH entries if added by installer
Remove-UserPathEntry -Directory (Join-Path $InstallDir "tools\ffmpeg\bin")
Remove-UserPathEntry -Directory (Join-Path $InstallDir "tools\nodejs")
Remove-UserPathEntry -Directory (Join-Path $InstallDir "tools\uv")

# 4. Ask about user data (data/ and output/)
$shouldDeleteData = $false
if ($DeleteUserData) {
    $shouldDeleteData = $true
} elseif ($KeepUserData) {
    $shouldDeleteData = $false
} else {
    $hasData = (Test-Path (Join-Path $InstallDir "data")) -or (Test-Path (Join-Path $InstallDir "output"))
    if ($hasData) {
        Write-Host ""
        Write-Host "  Do you want to DELETE personal data (data\auto_youtube.db, credentials\, output\ videos)?" -ForegroundColor Yellow
        $ans = Read-Host "  Enter 'Y' to delete everything, or press Enter / 'N' to KEEP user data [y/N]"
        if (-not [string]::IsNullOrWhiteSpace($ans) -and ($ans.Trim().ToLowerInvariant() -eq "y" -or $ans.Trim().ToLowerInvariant() -eq "yes")) {
            $shouldDeleteData = $true
        }
    }
}

# 5. Remove application binaries, template, embedded cit-voice, and portable tools
$itemsToRemove = @(
    "auto-youtube-studio.exe",
    "remotion-template",
    "cit-voice",
    "tools",
    "install.log",
    "README-INSTALL.txt"
)
foreach ($rel in $itemsToRemove) {
    $full = Join-Path $InstallDir $rel
    if (Test-Path $full) {
        Write-Host ("  [INFO] Removing {0}..." -f $rel) -ForegroundColor Gray
        Remove-Item -Path $full -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($shouldDeleteData) {
    foreach ($rel in @("data", "output")) {
        $full = Join-Path $InstallDir $rel
        if (Test-Path $full) {
            Write-Host ("  [INFO] Removing user data {0}..." -f $rel) -ForegroundColor Gray
            Remove-Item -Path $full -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
    Write-Host "  [OK]   Removed all user data." -ForegroundColor Green
} else {
    Write-Host ("  [OK]   Preserved data\ and output\ at: {0}" -f $InstallDir) -ForegroundColor Green
}

# 6. If user chose to delete everything, schedule self-removal of remaining uninstall scripts & empty folder
if ($shouldDeleteData -and (Test-Path $InstallDir)) {
    $cmdLine = 'ping 127.0.0.1 -n 3 >nul & rmdir /s /q "' + $InstallDir + '"'
    Start-Process -FilePath "cmd.exe" -ArgumentList "/c", $cmdLine -WindowStyle Hidden
}

Write-Host ""
Write-Host "======================================================================" -ForegroundColor Green
Write-Host "   AUTO YOUTUBE STUDIO UNINSTALLED SUCCESSFULLY!                      " -ForegroundColor Green
Write-Host "======================================================================" -ForegroundColor Green
Write-Host ""
