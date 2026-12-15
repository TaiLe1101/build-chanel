@echo off
setlocal
title Auto YouTube Studio - Windows All-in-One Installer

echo.
echo ======================================================================
echo   AUTO YOUTUBE STUDIO - ALL-IN-ONE INSTALLER (WINDOWS)
echo ======================================================================
echo.

set "SCRIPT_DIR=%~dp0"
set "PS_SCRIPT=%SCRIPT_DIR%install.ps1"

if not exist "%PS_SCRIPT%" (
    echo [ERROR] Could not find install.ps1 in:
    echo         "%SCRIPT_DIR%"
    echo.
    pause
    exit /b 1
)

powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%PS_SCRIPT%" %*
set "EXIT_CODE=%ERRORLEVEL%"

if not "%EXIT_CODE%"=="0" (
    echo.
    echo ======================================================================
    echo   [ERROR] Installation failed with exit code %EXIT_CODE%.
    echo   Please check the error output above (or install.log) and retry.
    echo ======================================================================
    echo.
    pause
    exit /b %EXIT_CODE%
)

echo.
echo Done! You can close this window.
timeout /t 4 >nul
exit /b 0
