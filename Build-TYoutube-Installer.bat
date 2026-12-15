@echo off
setlocal
title Auto YouTube Studio - Build TYoutube-Installer.exe

echo.
echo ======================================================================
echo   AUTO YOUTUBE STUDIO - 1-CLICK BUILD TYoutube-Installer.exe
echo ======================================================================
echo.

set "REPO_ROOT=%~dp0"
set "BUILD_SCRIPT=%REPO_ROOT%installer\build-release.ps1"

if not exist "%BUILD_SCRIPT%" (
    echo [ERROR] Could not find installer\build-release.ps1 at:
    echo         "%BUILD_SCRIPT%"
    echo.
    pause
    exit /b 1
)

powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%BUILD_SCRIPT%" %*
set "EXIT_CODE=%ERRORLEVEL%"

if not "%EXIT_CODE%"=="0" (
    echo.
    echo ======================================================================
    echo   [ERROR] Installer build failed with exit code %EXIT_CODE%.
    echo   Please check the error output above and try again.
    echo ======================================================================
    echo.
) else (
    echo.
    echo ======================================================================
    echo   [DONE] Installer created in dist\
    echo   File: dist\TYoutube-Installer-V*.exe
    echo ======================================================================
    echo.
)

if "%~1"=="" (
    pause
)

exit /b %EXIT_CODE%
