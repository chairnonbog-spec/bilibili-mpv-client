@echo off
setlocal
cd /d "%~dp0"

where npm.cmd >nul 2>nul
if errorlevel 1 (
    echo [ERROR] npm not found. Please install Node.js first.
    pause
    exit /b 1
)

echo ============================================
echo  Starting bilibili-mpv-client (latest code)
echo  Frontend: Vite dev server  ^| Player: libmpv
echo  Close this window to stop the app.
echo ============================================
echo.

call npm.cmd run tauri dev
set EXITCODE=%errorlevel%

if not "%EXITCODE%"=="0" (
    echo.
    echo [ERROR] app exited with code %EXITCODE%
    pause
)
exit /b %EXITCODE%
