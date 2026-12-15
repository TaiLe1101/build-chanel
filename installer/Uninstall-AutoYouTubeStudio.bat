@echo off
setlocal
title Auto YouTube Studio - Uninstaller

set "SCRIPT_DIR=%~dp0"
set "PS_SCRIPT=%SCRIPT_DIR%uninstall.ps1"

if not exist "%PS_SCRIPT%" (
    echo [ERROR] Could not find uninstall.ps1 in "%SCRIPT_DIR%".
    pause
    exit /b 1
)

powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%PS_SCRIPT%" -InstallDir "%SCRIPT_DIR:~0,-1%" %*
set "EXIT_CODE=%ERRORLEVEL%"

echo.
pause
exit /b %EXIT_CODE%
