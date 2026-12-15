<#
.SYNOPSIS
    Auto YouTube Studio - Windows All-in-One Installer (PowerShell 5.1+)
.DESCRIPTION
    Automatically checks and installs the complete Auto YouTube Studio environment on Windows 10/11:
      1. Node.js LTS (requires >= v18)
      2. FFmpeg (Essentials build)
      3. Antigravity CLI (agy)
      4. Auto YouTube Studio binary, Remotion Template & embedded CIT Voice source (preserves data/ and output/)
      5. Remotion npm dependencies + Headless Chromium
      6. Embedded CIT Voice Studio .venv (Python 3.12 + ONNX Runtime via uv)
      7. Desktop & Start Menu shortcuts + Uninstaller
.PARAMETER InstallDir
    Installation directory (default: %LOCALAPPDATA%\AutoYouTubeStudio)
.PARAMETER SkipCitVoice
    Skip embedded CIT Voice Studio .venv setup
.PARAMETER NoLaunch
    Do not launch Auto YouTube Studio after installation finishes
.PARAMETER Quiet
    Non-interactive mode
#>
[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "AutoYouTubeStudio"),
    [switch]$SkipCitVoice,
    [switch]$NoLaunch,
    [switch]$Quiet
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$TempWorkDir = Join-Path $env:TEMP ("AutoYouTubeStudio-Setup-" + [Guid]::NewGuid().ToString("N").Substring(0, 8))

# ============================================================================
# Helper Functions
# ============================================================================

function Write-Banner {
    Write-Host ""
    Write-Host "======================================================================" -ForegroundColor Cyan
    Write-Host "   AUTO YOUTUBE STUDIO - WINDOWS ALL-IN-ONE INSTALLER                 " -ForegroundColor White
    Write-Host "   Auto Setup: Node.js + FFmpeg + agy CLI + Remotion + CIT Voice      " -ForegroundColor Gray
    Write-Host "======================================================================" -ForegroundColor Cyan
    Write-Host ""
}

function Write-Step {
    param([int]$Number, [int]$Total, [string]$Title)
    Write-Host ""
    Write-Host ("[{0}/{1}] {2}" -f $Number, $Total, $Title) -ForegroundColor Cyan
    Write-Host ("-" * 70) -ForegroundColor DarkGray
}

function Write-Ok {
    param([string]$Message)
    Write-Host ("  [OK]   {0}" -f $Message) -ForegroundColor Green
}

function Write-Info {
    param([string]$Message)
    Write-Host ("  [INFO] {0}" -f $Message) -ForegroundColor Gray
}

function Write-Warn {
    param([string]$Message)
    Write-Host ("  [WARN] {0}" -f $Message) -ForegroundColor Yellow
}

function Write-Err {
    param([string]$Message)
    Write-Host ("  [ERR]  {0}" -f $Message) -ForegroundColor Red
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
            if (-not [string]::IsNullOrWhiteSpace($trimmed)) {
                if ($seen.Add($trimmed)) {
                    $entries.Add($trimmed)
                }
            }
        }
    }

    $commonDirs = @(
        (Join-Path $env:ProgramFiles "nodejs"),
        (Join-Path $env:LOCALAPPDATA "Programs\nodejs"),
        (Join-Path $env:LOCALAPPDATA "agy\bin"),
        (Join-Path $env:USERPROFILE ".local\bin"),
        (Join-Path $env:USERPROFILE ".cargo\bin"),
        (Join-Path $InstallDir "tools\nodejs"),
        (Join-Path $InstallDir "tools\ffmpeg\bin"),
        (Join-Path $InstallDir "tools\uv")
    )
    foreach ($dir in $commonDirs) {
        if ((Test-Path $dir) -and $seen.Add($dir)) {
            $entries.Add($dir)
        }
    }

    $env:PATH = ($entries -join ';')
}

function Add-UserPathEntry {
    param([string]$Directory)
    if ([string]::IsNullOrWhiteSpace($Directory) -or -not (Test-Path $Directory)) {
        return
    }
    $normDir = $Directory.TrimEnd('\')
    $currentUserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $parts = @()
    if (-not [string]::IsNullOrWhiteSpace($currentUserPath)) {
        $parts = @($currentUserPath -split ';' | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
    }

    $exists = $false
    foreach ($p in $parts) {
        if ($p.Trim().TrimEnd('\') -ieq $normDir) {
            $exists = $true
            break
        }
    }

    if (-not $exists) {
        $newPath = if ($parts.Count -gt 0) { ($parts -join ';') + ';' + $normDir } else { $normDir }
        [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
        Write-Info ("Added to User PATH: {0}" -f $normDir)
    }
    Refresh-SessionPath
}

function Test-CommandAvailable {
    param([string]$Name)
    return $null -ne (Get-Command $Name -ErrorAction SilentlyContinue)
}

function Get-NodeMajorVersion {
    if (-not (Test-CommandAvailable "node")) {
        return 0
    }
    try {
        $ver = (& node --version 2>$null | Select-Object -First 1)
        if ($ver -match '^v?(\d+)\.') {
            return [int]$Matches[1]
        }
    } catch {
        return 0
    }
    return 0
}

function Test-FfmpegAvailable {
    if (-not (Test-CommandAvailable "ffmpeg")) {
        return $false
    }
    try {
        $null = & ffmpeg -version 2>$null
        return ($LASTEXITCODE -eq 0)
    } catch {
        return $false
    }
}

function Download-File {
    param(
        [string]$Url,
        [string]$OutFile
    )
    $parent = Split-Path -Parent $OutFile
    if (-not (Test-Path $parent)) {
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
    }
    Write-Info ("Downloading: {0}" -f $Url)
    $oldProgress = $ProgressPreference
    try {
        $ProgressPreference = "SilentlyContinue"
        Invoke-WebRequest -Uri $Url -OutFile $OutFile -UseBasicParsing -Headers @{ "User-Agent" = "AutoYouTubeStudio-Installer/1.0" }
    } finally {
        $ProgressPreference = $oldProgress
    }
    if (-not (Test-Path $OutFile) -or ((Get-Item $OutFile).Length -eq 0)) {
        throw "Download failed or empty file: $Url"
    }
}

function Invoke-WingetInstall {
    param([string]$PackageId, [string]$DisplayName)
    if (-not (Test-CommandAvailable "winget")) {
        Write-Warn "winget is not available. Using direct download fallback."
        return $false
    }
    Write-Info ("Installing {0} via winget ({1})..." -f $DisplayName, $PackageId)
    try {
        $args = @(
            "install", "--id", $PackageId, "-e",
            "--accept-package-agreements", "--accept-source-agreements",
            "--silent"
        )
        $proc = Start-Process -FilePath "winget" -ArgumentList $args -Wait -PassThru -NoNewWindow
        Refresh-SessionPath
        if ($proc.ExitCode -eq 0) {
            return $true
        }
        Write-Warn ("winget returned exit code {0} for {1}. Trying fallback..." -f $proc.ExitCode, $DisplayName)
        return $false
    } catch {
        Write-Warn ("Failed to run winget for {0}: {1}" -f $DisplayName, $_.Exception.Message)
        return $false
    }
}

function Copy-RemotionTemplateClean {
    param(
        [string]$SourceDir,
        [string]$DestDir
    )
    if (-not (Test-Path $DestDir)) {
        New-Item -ItemType Directory -Path $DestDir -Force | Out-Null
    }

    $excludedTopDirs = @("node_modules", "out", ".remotion")
    $items = Get-ChildItem -Path $SourceDir -Force
    foreach ($item in $items) {
        if ($item.PSIsContainer -and ($excludedTopDirs -contains $item.Name)) {
            continue
        }
        $targetPath = Join-Path $DestDir $item.Name
        if ($item.PSIsContainer) {
            if ($item.Name -ieq "public") {
                if (-not (Test-Path $targetPath)) {
                    New-Item -ItemType Directory -Path $targetPath -Force | Out-Null
                }
                $publicItems = Get-ChildItem -Path $item.FullName -Force
                foreach ($pItem in $publicItems) {
                    $pTarget = Join-Path $targetPath $pItem.Name
                    if ($pItem.PSIsContainer -and ($pItem.Name -ieq "audio")) {
                        if (-not (Test-Path $pTarget)) {
                            New-Item -ItemType Directory -Path $pTarget -Force | Out-Null
                        }
                        $audioItems = Get-ChildItem -Path $pItem.FullName -Force
                        foreach ($aItem in $audioItems) {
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
        } else {
            Copy-Item -Path $item.FullName -Destination $targetPath -Force
        }
    }
}

function Copy-CitVoiceClean {
    param(
        [string]$SourceDir,
        [string]$DestDir
    )
    if (-not (Test-Path $DestDir)) {
        New-Item -ItemType Directory -Path $DestDir -Force | Out-Null
    }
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
        if ($item.PSIsContainer) {
            Copy-Item -Path $item.FullName -Destination $targetPath -Recurse -Force
        } else {
            Copy-Item -Path $item.FullName -Destination $targetPath -Force
        }
    }
}

function Find-AgyExecutable {
    $cmd = Get-Command "agy" -ErrorAction SilentlyContinue
    if ($null -ne $cmd) {
        return $cmd.Source
    }
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA "agy\bin\agy.exe"),
        (Join-Path $env:USERPROFILE ".local\bin\agy.exe")
    )
    foreach ($p in $candidates) {
        if (Test-Path $p) {
            return $p
        }
    }
    return $null
}

function Find-UvExecutable {
    $cmd = Get-Command "uv" -ErrorAction SilentlyContinue
    if ($null -ne $cmd) {
        return $cmd.Source
    }
    $candidates = @(
        (Join-Path $InstallDir "tools\uv\uv.exe"),
        (Join-Path $env:USERPROFILE ".local\bin\uv.exe"),
        (Join-Path $env:USERPROFILE ".cargo\bin\uv.exe"),
        (Join-Path $env:LOCALAPPDATA "uv\uv.exe")
    )
    foreach ($p in $candidates) {
        if (Test-Path $p) {
            return $p
        }
    }
    return $null
}

function New-AppShortcut {
    param(
        [string]$ShortcutPath,
        [string]$TargetPath,
        [string]$WorkingDirectory,
        [string]$Description,
        [string]$Arguments = ""
    )
    $parent = Split-Path -Parent $ShortcutPath
    if (-not (Test-Path $parent)) {
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
    }
    $wsh = New-Object -ComObject WScript.Shell
    $shortcut = $wsh.CreateShortcut($ShortcutPath)
    $shortcut.TargetPath = $TargetPath
    $shortcut.WorkingDirectory = $WorkingDirectory
    $shortcut.Description = $Description
    if ($TargetPath -match '\.exe$') {
        $shortcut.IconLocation = "$TargetPath,0"
    }
    if (-not [string]::IsNullOrWhiteSpace($Arguments)) {
        $shortcut.Arguments = $Arguments
    }
    $shortcut.Save()
}

# ============================================================================
# Step 1: Node.js LTS (requires >= v18)
# ============================================================================

function Ensure-NodeJs {
    Write-Step -Number 1 -Total 8 -Title "Checking & Installing Node.js LTS (requires >= v18)"
    Refresh-SessionPath

    $major = Get-NodeMajorVersion
    if ($major -ge 18) {
        $ver = (& node --version 2>$null | Select-Object -First 1)
        Write-Ok ("Node.js already installed: {0}" -f $ver)
        return $ver
    }

    if ($major -gt 0) {
        Write-Warn ("Found old Node.js v{0} (requires >= v18). Upgrading to Node.js LTS..." -f $major)
    } else {
        Write-Info "Node.js not found. Installing Node.js LTS..."
    }

    # Attempt 1: winget
    $installedViaWinget = Invoke-WingetInstall -PackageId "OpenJS.NodeJS.LTS" -DisplayName "Node.js LTS"
    Refresh-SessionPath
    if ($installedViaWinget -and (Get-NodeMajorVersion) -ge 18) {
        $ver = (& node --version 2>$null | Select-Object -First 1)
        Write-Ok ("Installed Node.js {0} via winget." -f $ver)
        return $ver
    }

    # Attempt 2: Official nodejs.org LTS MSI -> fallback to portable user ZIP
    Write-Info "Fetching latest Node.js LTS version from nodejs.org..."
    $indexUrl = "https://nodejs.org/dist/index.json"
    $releases = Invoke-RestMethod -Uri $indexUrl -UseBasicParsing -Headers @{ "User-Agent" = "AutoYouTubeStudio-Installer/1.0" }
    $ltsRelease = $releases | Where-Object { $_.lts -ne $false -and $_.lts -ne $null } | Select-Object -First 1
    if ($null -eq $ltsRelease) {
        throw "Could not find Node.js LTS release from $indexUrl"
    }

    $nodeVersion = [string]$ltsRelease.version
    Write-Info ("Latest Node.js LTS version: {0}" -f $nodeVersion)

    $msiName = "node-{0}-x64.msi" -f $nodeVersion
    $msiUrl = "https://nodejs.org/dist/{0}/{1}" -f $nodeVersion, $msiName
    $msiPath = Join-Path $TempWorkDir $msiName

    $msiSuccess = $false
    try {
        Download-File -Url $msiUrl -OutFile $msiPath
        Write-Info "Running Node.js MSI installer (silent)..."
        $proc = Start-Process -FilePath "msiexec.exe" -ArgumentList @("/i", "`"$msiPath`"", "/qn", "/norestart") -Wait -PassThru
        Refresh-SessionPath
        if ($proc.ExitCode -eq 0 -and (Get-NodeMajorVersion) -ge 18) {
            $msiSuccess = $true
        } else {
            Write-Warn ("MSI install exited with code {0}. Falling back to Portable ZIP..." -f $proc.ExitCode)
        }
    } catch {
        Write-Warn ("Node.js MSI install failed: {0}. Falling back to Portable ZIP..." -f $_.Exception.Message)
    }

    if (-not $msiSuccess) {
        $zipName = "node-{0}-win-x64.zip" -f $nodeVersion
        $zipUrl = "https://nodejs.org/dist/{0}/{1}" -f $nodeVersion, $zipName
        $zipPath = Join-Path $TempWorkDir $zipName
        $extractRoot = Join-Path $TempWorkDir "node-extract"
        $portableNodeDir = Join-Path $InstallDir "tools\nodejs"

        Download-File -Url $zipUrl -OutFile $zipPath
        Write-Info ("Extracting Node.js Portable to {0}..." -f $portableNodeDir)
        Expand-Archive -Path $zipPath -DestinationPath $extractRoot -Force

        $innerDir = Get-ChildItem -Path $extractRoot -Directory | Select-Object -First 1
        if ($null -eq $innerDir) {
            throw "Invalid Node.js ZIP structure."
        }
        if (Test-Path $portableNodeDir) {
            Remove-Item -Path $portableNodeDir -Recurse -Force
        }
        New-Item -ItemType Directory -Path (Split-Path -Parent $portableNodeDir) -Force | Out-Null
        Move-Item -Path $innerDir.FullName -Destination $portableNodeDir -Force
        Add-UserPathEntry -Directory $portableNodeDir
    }

    Refresh-SessionPath
    if ((Get-NodeMajorVersion) -lt 18) {
        throw "Could not verify Node.js >= v18 after installation."
    }

    $finalVer = (& node --version 2>$null | Select-Object -First 1)
    Write-Ok ("Node.js ready: {0}" -f $finalVer)
    return $finalVer
}

# ============================================================================
# Step 2: FFmpeg
# ============================================================================

function Ensure-Ffmpeg {
    Write-Step -Number 2 -Total 8 -Title "Checking & Installing FFmpeg"
    Refresh-SessionPath

    if (Test-FfmpegAvailable) {
        $firstLine = (& ffmpeg -version 2>$null | Select-Object -First 1)
        Write-Ok ("FFmpeg already installed: {0}" -f $firstLine)
        return "Already installed"
    }

    Write-Info "FFmpeg not found in PATH. Installing..."

    # Attempt 1: winget
    $installedViaWinget = Invoke-WingetInstall -PackageId "Gyan.FFmpeg" -DisplayName "FFmpeg"
    Refresh-SessionPath
    if ($installedViaWinget -and (Test-FfmpegAvailable)) {
        Write-Ok "Installed FFmpeg via winget."
        return "Installed via winget"
    }

    # Attempt 2: Direct download with GitHub BtbN CDN mirror first, fallback to Gyan.dev
    $ffmpegMirrors = @(
        "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip",
        "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip"
    )
    $zipPath = Join-Path $TempWorkDir "ffmpeg-win64.zip"
    $extractRoot = Join-Path $TempWorkDir "ffmpeg-extract"
    $targetFfmpegDir = Join-Path $InstallDir "tools\ffmpeg"

    $downloaded = $false
    $lastErr = $null
    foreach ($mirrorUrl in $ffmpegMirrors) {
        try {
            if (Test-Path $zipPath) { Remove-Item -Path $zipPath -Force -ErrorAction SilentlyContinue }
            Download-File -Url $mirrorUrl -OutFile $zipPath
            $downloaded = $true
            break
        } catch {
            $lastErr = $_.Exception.Message
            Write-Warn ("FFmpeg mirror failed ({0}): {1}. Trying next mirror..." -f $mirrorUrl, $lastErr)
        }
    }
    if (-not $downloaded) {
        throw ("Failed to download FFmpeg from all mirrors. Last error: {0}" -f $lastErr)
    }

    Write-Info ("Extracting FFmpeg to {0}..." -f $targetFfmpegDir)
    Expand-Archive -Path $zipPath -DestinationPath $extractRoot -Force

    $ffmpegExe = Get-ChildItem -Path $extractRoot -Filter "ffmpeg.exe" -Recurse | Select-Object -First 1
    if ($null -eq $ffmpegExe) {
        throw "ffmpeg.exe not found in downloaded archive."
    }

    $binSourceDir = $ffmpegExe.Directory.FullName
    $targetBinDir = Join-Path $targetFfmpegDir "bin"
    if (Test-Path $targetFfmpegDir) {
        Remove-Item -Path $targetFfmpegDir -Recurse -Force
    }
    New-Item -ItemType Directory -Path $targetBinDir -Force | Out-Null
    Copy-Item -Path (Join-Path $binSourceDir "*") -Destination $targetBinDir -Recurse -Force

    Add-UserPathEntry -Directory $targetBinDir
    Refresh-SessionPath

    if (-not (Test-FfmpegAvailable)) {
        throw "Could not verify ffmpeg.exe after installation."
    }

    Write-Ok ("Installed FFmpeg at {0}" -f $targetBinDir)
    return ("Portable ({0})" -f $targetBinDir)
}

# ============================================================================
# Step 3: Antigravity CLI (agy)
# ============================================================================

function Ensure-AgyCli {
    Write-Step -Number 3 -Total 8 -Title "Checking & Installing Antigravity CLI (agy)"
    Refresh-SessionPath

    $existing = Find-AgyExecutable
    if ($null -ne $existing) {
        $ver = (& $existing --version 2>$null | Select-Object -First 1)
        Add-UserPathEntry -Directory (Split-Path -Parent $existing)
        Write-Ok ("Antigravity CLI already installed: {0} ({1})" -f $ver, $existing)
        return ("Already installed ({0})" -f $ver)
    }

    # Attempt 1: Direct manifest download with -UseBasicParsing (works on all Windows/Server/VM machines)
    Write-Info "agy CLI not found. Downloading official release directly..."
    try {
        $arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
        $platform = if ($arch -eq "ARM64") { "windows_arm64" } else { "windows_amd64" }
        $manifestUrl = "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/$platform.json"
        Write-Info ("Fetching agy manifest ({0})..." -f $platform)
        $manifest = Invoke-RestMethod -Uri $manifestUrl -UseBasicParsing -Headers @{ "User-Agent" = "AutoYouTubeStudio-Installer/1.0" }
        $targetDir = Join-Path $env:LOCALAPPDATA "agy\bin"
        if (-not (Test-Path $targetDir)) {
            New-Item -ItemType Directory -Path $targetDir -Force | Out-Null
        }
        $tmpAgy = Join-Path $TempWorkDir "agy.exe"
        Download-File -Url ([string]$manifest.url) -OutFile $tmpAgy
        if (-not [string]::IsNullOrWhiteSpace([string]$manifest.sha512)) {
            $actualHash = (Get-FileHash -Path $tmpAgy -Algorithm SHA512).Hash.ToLowerInvariant()
            $expectedHash = ([string]$manifest.sha512).Trim().ToLowerInvariant()
            if ($actualHash -ne $expectedHash) {
                throw "SHA512 checksum mismatch for agy.exe."
            }
        }
        $destAgy = Join-Path $targetDir "agy.exe"
        Copy-Item -Path $tmpAgy -Destination $destAgy -Force
        Add-UserPathEntry -Directory $targetDir
        Refresh-SessionPath
    } catch {
        Write-Warn ("Direct agy download failed: {0}. Trying official script..." -f $_.Exception.Message)
    }

    # Attempt 2: Official install script in isolated PowerShell process
    $installed = Find-AgyExecutable
    if ($null -eq $installed) {
        try {
            $agyScriptPath = Join-Path $TempWorkDir "install-agy.ps1"
            Download-File -Url "https://antigravity.google/cli/install.ps1" -OutFile $agyScriptPath
            $proc = Start-Process -FilePath "powershell.exe" -ArgumentList @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $agyScriptPath) -Wait -PassThru -NoNewWindow
            if ($proc.ExitCode -ne 0) {
                Write-Warn ("Official agy script returned exit code {0}." -f $proc.ExitCode)
            }
            Refresh-SessionPath
            $installed = Find-AgyExecutable
        } catch {
            Write-Warn ("Official agy script failed: {0}. Trying winget..." -f $_.Exception.Message)
        }
    }

    # Attempt 3: winget fallback
    if ($null -eq $installed) {
        $null = Invoke-WingetInstall -PackageId "Google.AntigravityCLI" -DisplayName "Antigravity CLI (agy)"
        Refresh-SessionPath
        $installed = Find-AgyExecutable
    }

    if ($null -ne $installed) {
        Add-UserPathEntry -Directory (Split-Path -Parent $installed)
        $ver = (& $installed --version 2>$null | Select-Object -First 1)
        Write-Ok ("Installed Antigravity CLI: {0} ({1})" -f $ver, $installed)
        return ("Installed ({0})" -f $ver)
    }

    throw "Failed to install Antigravity CLI (agy). Please check network access and retry."
}

# ============================================================================
# Step 4: Install Binary, Remotion Template & Embedded CIT Voice (Preserve Data)
# ============================================================================

function Install-AppPayload {
    Write-Step -Number 4 -Total 8 -Title "Installing Auto YouTube Studio, Remotion Template & Embedded CIT Voice"

    $repoRoot = Split-Path -Parent $ScriptDir
    $exeCandidates = @(
        (Join-Path $ScriptDir "app\auto-youtube-studio.exe"),
        (Join-Path $ScriptDir "auto-youtube-studio.exe"),
        (Join-Path $repoRoot "target\release\auto-youtube-studio.exe")
    )
    $sourceExe = $exeCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ([string]::IsNullOrWhiteSpace($sourceExe)) {
        throw "auto-youtube-studio.exe not found in installer payload."
    }

    $remotionCandidates = @(
        (Join-Path $ScriptDir "app\remotion-template"),
        (Join-Path $ScriptDir "remotion-template"),
        (Join-Path $repoRoot "remotion-template")
    )
    $sourceRemotion = $remotionCandidates | Where-Object { Test-Path (Join-Path $_ "package.json") } | Select-Object -First 1
    if ([string]::IsNullOrWhiteSpace($sourceRemotion)) {
        throw "Valid remotion-template directory not found in installer payload."
    }

    $running = Get-Process -Name "auto-youtube-studio" -ErrorAction SilentlyContinue
    if ($running) {
        Write-Warn "Closing running Auto YouTube Studio instance before updating..."
        $running | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 800
    }

    if (-not (Test-Path $InstallDir)) {
        New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    }

    $destExe = Join-Path $InstallDir "auto-youtube-studio.exe"
    if (([IO.Path]::GetFullPath($sourceExe).TrimEnd('\')) -ine ([IO.Path]::GetFullPath($destExe).TrimEnd('\'))) {
        Copy-Item -Path $sourceExe -Destination $destExe -Force
        Write-Ok ("Copied application binary -> {0}" -f $destExe)
    } else {
        Write-Ok ("Application binary ready at {0}" -f $destExe)
    }

    $destRemotion = Join-Path $InstallDir "remotion-template"
    if (([IO.Path]::GetFullPath($sourceRemotion).TrimEnd('\')) -ine ([IO.Path]::GetFullPath($destRemotion).TrimEnd('\'))) {
        Write-Info ("Updating remotion-template -> {0}" -f $destRemotion)
        Copy-RemotionTemplateClean -SourceDir $sourceRemotion -DestDir $destRemotion
        Write-Ok "Installed Remotion Template (preserved existing node_modules if present)."
    } else {
        Write-Ok ("Remotion Template ready at {0}" -f $destRemotion)
    }

    $citCandidates = @(
        (Join-Path $ScriptDir "app\cit-voice"),
        (Join-Path $ScriptDir "cit-voice"),
        (Join-Path $repoRoot "cit-voice")
    )
    $sourceCit = $citCandidates | Where-Object { Test-Path (Join-Path $_ "apps\web_stream.py") } | Select-Object -First 1
    if (-not [string]::IsNullOrWhiteSpace($sourceCit)) {
        $destCit = Join-Path $InstallDir "cit-voice"
        if (([IO.Path]::GetFullPath($sourceCit).TrimEnd('\')) -ine ([IO.Path]::GetFullPath($destCit).TrimEnd('\'))) {
            Write-Info ("Updating embedded cit-voice -> {0}" -f $destCit)
            Copy-CitVoiceClean -SourceDir $sourceCit -DestDir $destCit
            Write-Ok "Installed embedded CIT Voice source (preserved existing .venv if present)."
        } else {
            Write-Ok ("Embedded CIT Voice ready at {0}" -f $destCit)
        }
    } else {
        Write-Warn "Embedded cit-voice source folder not found in installer payload."
    }

    $dataDir = Join-Path $InstallDir "data"
    $outputDir = Join-Path $InstallDir "output"
    if (Test-Path (Join-Path $dataDir "auto_youtube.db")) {
        Write-Ok "Preserved existing user data (data\auto_youtube.db)."
    } else {
        if (-not (Test-Path $dataDir)) {
            New-Item -ItemType Directory -Path $dataDir -Force | Out-Null
        }
    }
    if (-not (Test-Path $outputDir)) {
        New-Item -ItemType Directory -Path $outputDir -Force | Out-Null
    }
}

# ============================================================================
# Step 5: Remotion npm dependencies + Headless Chromium
# ============================================================================

function Install-RemotionDeps {
    Write-Step -Number 5 -Total 8 -Title "Installing Remotion Dependencies & Headless Chromium"
    Refresh-SessionPath

    $remotionDir = Join-Path $InstallDir "remotion-template"
    if (-not (Test-Path (Join-Path $remotionDir "package.json"))) {
        throw "package.json not found in $remotionDir"
    }

    Push-Location $remotionDir
    $prevEap = $ErrorActionPreference
    try {
        $ErrorActionPreference = "Continue"
        Write-Info "Running 'npm install --no-audit --no-fund' (may take 1-3 minutes on first run)..."
        & npm.cmd install --no-audit --no-fund
        if ($LASTEXITCODE -ne 0) {
            throw "npm install failed with exit code $LASTEXITCODE"
        }
        Write-Ok "Installed Remotion npm packages."

        Write-Info "Ensuring Headless Chromium ('npx remotion browser ensure')..."
        & npx.cmd remotion browser ensure
        if ($LASTEXITCODE -ne 0) {
            Write-Warn "npx remotion browser ensure returned exit code $LASTEXITCODE. Remotion will download Chromium on first render."
            return "npm OK (Chromium downloads on first render)"
        }
        Write-Ok "Headless Chromium ready!"
        return "npm + Headless Chromium ready"
    } finally {
        $ErrorActionPreference = $prevEap
        Pop-Location
    }
}

# ============================================================================
# Step 6: Embedded Headless CIT Voice Studio (.venv via uv)
# ============================================================================

function Ensure-CitVoiceStudio {
    Write-Step -Number 6 -Total 8 -Title "Setting up Embedded CIT Voice Studio (.venv Python 3.12 + ONNX)"
    Refresh-SessionPath

    if ($SkipCitVoice) {
        Write-Info "Skipped CIT Voice Studio (-SkipCitVoice)."
        return "Skipped (-SkipCitVoice)"
    }

    $citDir = Join-Path $InstallDir "cit-voice"
    if (-not (Test-Path (Join-Path $citDir "apps\web_stream.py"))) {
        throw ("Embedded CIT Voice source not found at {0}." -f $citDir)
    }

    $venvPython = Join-Path $citDir ".venv\Scripts\python.exe"
    if (Test-Path $venvPython) {
        Push-Location $citDir
        $prevEap = $ErrorActionPreference
        try {
            $ErrorActionPreference = "Continue"
            $env:PYTHONUTF8 = "1"
            $null = & $venvPython -c "import apps.web_stream" 2>$null
            if ($LASTEXITCODE -eq 0) {
                Write-Ok ("Embedded CIT Voice .venv already ready: {0}" -f $venvPython)
                return "Ready (embedded background sidecar)"
            }
            Write-Warn "Existing cit-voice\.venv failed check; re-syncing via uv..."
        } catch {
            Write-Warn "Could not verify existing cit-voice\.venv; re-syncing via uv..."
        } finally {
            $ErrorActionPreference = $prevEap
            Pop-Location
        }
    }

    # Ensure uv is installed (Attempt 1: direct portable ZIP -> Attempt 2: official script -> Attempt 3: winget)
    $uvExe = Find-UvExecutable
    if ($null -eq $uvExe) {
        Write-Info "uv not found. Downloading portable uv from GitHub Releases..."
        try {
            $uvZipUrl = "https://github.com/astral-sh/uv/releases/latest/download/uv-x86_64-pc-windows-msvc.zip"
            $uvZipPath = Join-Path $TempWorkDir "uv-win64.zip"
            $uvExtract = Join-Path $TempWorkDir "uv-extract"
            $uvTargetDir = Join-Path $InstallDir "tools\uv"
            Download-File -Url $uvZipUrl -OutFile $uvZipPath
            Expand-Archive -Path $uvZipPath -DestinationPath $uvExtract -Force
            $uvFound = Get-ChildItem -Path $uvExtract -Filter "uv.exe" -Recurse | Select-Object -First 1
            if ($null -ne $uvFound) {
                if (-not (Test-Path $uvTargetDir)) {
                    New-Item -ItemType Directory -Path $uvTargetDir -Force | Out-Null
                }
                Copy-Item -Path (Join-Path $uvFound.Directory.FullName "*") -Destination $uvTargetDir -Recurse -Force
                Add-UserPathEntry -Directory $uvTargetDir
                $uvExe = Join-Path $uvTargetDir "uv.exe"
            }
        } catch {
            Write-Warn ("Portable uv download failed: {0}. Trying official script..." -f $_.Exception.Message)
        }
    }
    if ($null -eq $uvExe) {
        try {
            $uvScriptPath = Join-Path $TempWorkDir "install-uv.ps1"
            Download-File -Url "https://astral.sh/uv/install.ps1" -OutFile $uvScriptPath
            $proc = Start-Process -FilePath "powershell.exe" -ArgumentList @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $uvScriptPath) -Wait -PassThru -NoNewWindow
            if ($proc.ExitCode -ne 0) {
                Write-Warn ("Official uv script returned exit code {0}." -f $proc.ExitCode)
            }
            Refresh-SessionPath
            $uvExe = Find-UvExecutable
        } catch {
            Write-Warn ("Official uv script failed: {0}. Trying winget..." -f $_.Exception.Message)
        }
    }
    if ($null -eq $uvExe) {
        $null = Invoke-WingetInstall -PackageId "astral-sh.uv" -DisplayName "uv"
        Refresh-SessionPath
        $uvExe = Find-UvExecutable
    }
    if ($null -eq $uvExe -or -not (Test-Path $uvExe)) {
        throw "Could not install uv to create cit-voice\.venv. Please check network access and retry."
    }

    Add-UserPathEntry -Directory (Split-Path -Parent $uvExe)
    Write-Info "Syncing Python 3.12 + ONNX Runtime environment for embedded CIT Voice (1-2 minutes on first run)..."
    Push-Location $citDir
    $prevEap = $ErrorActionPreference
    try {
        $ErrorActionPreference = "Continue"
        & $uvExe sync --frozen
        if ($LASTEXITCODE -ne 0) {
            throw "uv sync --frozen failed with exit code $LASTEXITCODE"
        }
        if (-not (Test-Path $venvPython)) {
            throw "uv sync finished but .venv\Scripts\python.exe was not found."
        }
        Write-Info "Verifying CIT Voice module import (apps.web_stream)..."
        $env:PYTHONUTF8 = "1"
        & $venvPython -c "import apps.web_stream as ws; print('CIT_VENV_OK', ws.APP_VERSION)"
        if ($LASTEXITCODE -ne 0) {
            throw "CIT Voice .venv verification (import apps.web_stream) failed with exit code $LASTEXITCODE"
        }
    } finally {
        $ErrorActionPreference = $prevEap
        Pop-Location
    }

    Write-Ok "Embedded CIT Voice .venv installed and verified!"
    return "Ready (Python 3.12 + ONNX background sidecar)"
}

# ============================================================================
# Step 7: Shortcuts & Uninstaller
# ============================================================================

function Install-ShortcutsAndUninstaller {
    Write-Step -Number 7 -Total 8 -Title "Creating Desktop & Start Menu Shortcuts"

    $appExe = Join-Path $InstallDir "auto-youtube-studio.exe"

    $supportFiles = @("uninstall.ps1", "Uninstall-AutoYouTubeStudio.bat", "README-INSTALL.txt")
    foreach ($fileName in $supportFiles) {
        $src = Join-Path $ScriptDir $fileName
        $dst = Join-Path $InstallDir $fileName
        if ((Test-Path $src) -and (([IO.Path]::GetFullPath($src).TrimEnd('\')) -ine ([IO.Path]::GetFullPath($dst).TrimEnd('\')))) {
            Copy-Item -Path $src -Destination $dst -Force
        }
    }

    $desktopDir = [Environment]::GetFolderPath("Desktop")
    if (-not [string]::IsNullOrWhiteSpace($desktopDir) -and (Test-Path $desktopDir)) {
        $desktopShortcut = Join-Path $desktopDir "Auto YouTube Studio.lnk"
        New-AppShortcut -ShortcutPath $desktopShortcut `
            -TargetPath $appExe `
            -WorkingDirectory $InstallDir `
            -Description "Auto YouTube Studio - AI YouTube Automation & Remotion Studio"
        Write-Ok ("Created Desktop shortcut: {0}" -f $desktopShortcut)
    }

    $startMenuRoot = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Auto YouTube Studio"
    $startShortcut = Join-Path $startMenuRoot "Auto YouTube Studio.lnk"
    New-AppShortcut -ShortcutPath $startShortcut `
        -TargetPath $appExe `
        -WorkingDirectory $InstallDir `
        -Description "Auto YouTube Studio"
    Write-Ok ("Created Start Menu shortcut: {0}" -f $startShortcut)

    $uninstallBat = Join-Path $InstallDir "Uninstall-AutoYouTubeStudio.bat"
    if (Test-Path $uninstallBat) {
        $uninstallShortcut = Join-Path $startMenuRoot "Uninstall Auto YouTube Studio.lnk"
        New-AppShortcut -ShortcutPath $uninstallShortcut `
            -TargetPath $uninstallBat `
            -WorkingDirectory $InstallDir `
            -Description "Uninstall Auto YouTube Studio"
        Write-Ok "Created Start Menu Uninstall shortcut."
    }
}

# ============================================================================
# Main Execution
# ============================================================================

$transcriptStarted = $false
try {
    if (-not (Test-Path $InstallDir)) {
        New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    }
    $logFile = Join-Path $InstallDir "install.log"
    try {
        Start-Transcript -Path $logFile -Force | Out-Null
        $transcriptStarted = $true
    } catch {
        # Ignore if host does not support transcripts
    }

    Write-Banner
    Write-Info ("Install Dir : {0}" -f $InstallDir)
    Write-Info ("Install Log : {0}" -f $logFile)

    if (-not (Test-Path $TempWorkDir)) {
        New-Item -ItemType Directory -Path $TempWorkDir -Force | Out-Null
    }

    $failedSteps = New-Object System.Collections.Generic.List[string]

    try { $nodeSummary = Ensure-NodeJs } catch { $nodeSummary = "ERROR: $($_.Exception.Message)"; Write-Err $nodeSummary; $failedSteps.Add("Node.js") }
    try { $ffmpegSummary = Ensure-Ffmpeg } catch { $ffmpegSummary = "ERROR: $($_.Exception.Message)"; Write-Err $ffmpegSummary; $failedSteps.Add("FFmpeg") }
    try { $agySummary = Ensure-AgyCli } catch { $agySummary = "ERROR: $($_.Exception.Message)"; Write-Err $agySummary; $failedSteps.Add("Antigravity CLI (agy)") }
    Install-AppPayload
    try { $remotionSummary = Install-RemotionDeps } catch { $remotionSummary = "ERROR: $($_.Exception.Message)"; Write-Err $remotionSummary; $failedSteps.Add("Remotion") }
    try { $citSummary = Ensure-CitVoiceStudio } catch { $citSummary = "ERROR: $($_.Exception.Message)"; Write-Err $citSummary; $failedSteps.Add("CIT Voice (.venv)") }
    Install-ShortcutsAndUninstaller

    # Step 8: Summary & Launch
    Write-Step -Number 8 -Total 8 -Title "Installation Complete!"
    Write-Host ""
    if ($failedSteps.Count -eq 0) {
        Write-Host "======================================================================" -ForegroundColor Green
        Write-Host "   AUTO YOUTUBE STUDIO INSTALLED SUCCESSFULLY!                        " -ForegroundColor Green
        Write-Host "======================================================================" -ForegroundColor Green
    } else {
        Write-Host "======================================================================" -ForegroundColor Yellow
        Write-Host ("   FINISHED WITH {0} FAILED STEP(S): {1}" -f $failedSteps.Count, ($failedSteps -join ", ")) -ForegroundColor Yellow
        Write-Host ("   Check details in: {0}" -f $logFile) -ForegroundColor Yellow
        Write-Host "======================================================================" -ForegroundColor Yellow
    }
    Write-Host ("  - Install Dir     : {0}" -f $InstallDir) -ForegroundColor White
    Write-Host ("  - Node.js         : {0}" -f $nodeSummary) -ForegroundColor White
    Write-Host ("  - FFmpeg          : {0}" -f $ffmpegSummary) -ForegroundColor White
    Write-Host ("  - Antigravity CLI : {0}" -f $agySummary) -ForegroundColor White
    Write-Host ("  - Remotion        : {0}" -f $remotionSummary) -ForegroundColor White
    Write-Host ("  - CIT Voice .venv : {0}" -f $citSummary) -ForegroundColor White
    Write-Host ""
    Write-Host "  QUICK START:" -ForegroundColor Yellow
    Write-Host "  1. Run 'agy' once in Terminal to sign in with Google (no API key needed)." -ForegroundColor Cyan
    Write-Host "  2. Open Auto YouTube Studio -> Settings -> connect YouTube / TikTok!" -ForegroundColor Cyan
    Write-Host "======================================================================" -ForegroundColor Green
    Write-Host ""

    if (-not $NoLaunch) {
        $appExe = Join-Path $InstallDir "auto-youtube-studio.exe"
        if (Test-Path $appExe) {
            Write-Info "Launching Auto YouTube Studio..."
            Start-Process -FilePath $appExe -WorkingDirectory $InstallDir
        }
    }

    if ($failedSteps.Count -gt 0) {
        exit 1
    }
} catch {
    Write-Host ""
    Write-Err ("Installation failed: {0}" -f $_.Exception.Message)
    Write-Host ""
    exit 1
} finally {
    if ($transcriptStarted) {
        try { Stop-Transcript | Out-Null } catch {}
    }
    if (Test-Path $TempWorkDir) {
        Remove-Item -Path $TempWorkDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
