@echo off
chcp 65001 >nul
setlocal enabledelayedexpansion

:: ============================================================
:: Motoko Launcher for Windows
:: Checks and installs dependencies, builds, and runs motoko.
:: ============================================================

set "ROOT=%~dp0"
cd /d "%ROOT%"

set "NEED_BUILD=0"
set "MISSING="

:: ------------------------------------------------------------
:: 1. Check Rust toolchain
:: ------------------------------------------------------------
where cargo >nul 2>&1
if %errorlevel% neq 0 (
    echo [*] Rust toolchain not found. Installing via rustup...
    echo.
    curl -sSf -o "%TEMP%\rustup-init.exe" https://win.rustup.rs/x86_64
    if !errorlevel! neq 0 (
        echo [!] Failed to download rustup. Install manually: https://rustup.rs
        pause
        exit /b 1
    )
    "%TEMP%\rustup-init.exe" -y --default-toolchain stable
    if !errorlevel! neq 0 (
        echo [!] Rust installation failed.
        pause
        exit /b 1
    )
    :: Reload PATH
    set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
    echo [OK] Rust installed.
    set "NEED_BUILD=1"
) else (
    echo [OK] Rust found.
)

:: ------------------------------------------------------------
:: 2. Check FFmpeg / FFprobe
:: ------------------------------------------------------------
set "FFMPEG_OK=1"
where ffmpeg >nul 2>&1
if %errorlevel% neq 0 set "FFMPEG_OK=0"
where ffprobe >nul 2>&1
if %errorlevel% neq 0 set "FFMPEG_OK=0"

if "%FFMPEG_OK%"=="0" (
    echo [*] FFmpeg not found. Attempting install via winget...
    where winget >nul 2>&1
    if !errorlevel! equ 0 (
        winget install --id Gyan.FFmpeg -e --accept-source-agreements --accept-package-agreements
        if !errorlevel! neq 0 (
            echo [!] winget install failed. Trying choco...
            goto :try_choco_ffmpeg
        )
        echo [OK] FFmpeg installed via winget. Restart this script if not detected.
    ) else (
        :try_choco_ffmpeg
        where choco >nul 2>&1
        if !errorlevel! equ 0 (
            choco install ffmpeg -y
            if !errorlevel! neq 0 (
                echo [!] choco install failed.
                set "MISSING=!MISSING! FFmpeg"
            ) else (
                echo [OK] FFmpeg installed via choco.
            )
        ) else (
            echo [!] Cannot auto-install FFmpeg. No winget or choco found.
            echo     Install manually: https://ffmpeg.org/download.html
            echo     Add ffmpeg.exe and ffprobe.exe to your PATH.
            set "MISSING=!MISSING! FFmpeg"
        )
    )
    :: Refresh PATH from registry
    for /f "tokens=2*" %%A in ('reg query "HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment" /v Path 2^>nul') do set "PATH=%%B;!PATH!"
    for /f "tokens=2*" %%A in ('reg query "HKCU\Environment" /v Path 2^>nul') do set "PATH=%%B;!PATH!"
) else (
    echo [OK] FFmpeg found.
)

:: ------------------------------------------------------------
:: 3. Check Python (optional, for ML plugins)
:: ------------------------------------------------------------
set "PYTHON_CMD="
where python >nul 2>&1
if %errorlevel% equ 0 (
    set "PYTHON_CMD=python"
) else (
    where python3 >nul 2>&1
    if !errorlevel! equ 0 (
        set "PYTHON_CMD=python3"
    )
)

if defined PYTHON_CMD (
    echo [OK] Python found: %PYTHON_CMD%

    :: Check if ML requirements are installed
    %PYTHON_CMD% -c "import onnxruntime, cv2, numpy" >nul 2>&1
    if !errorlevel! neq 0 (
        echo [*] Installing ML plugin Python dependencies...
        %PYTHON_CMD% -m pip install -r "%ROOT%plugins\ml\requirements.txt" --quiet
        if !errorlevel! neq 0 (
            echo [!] pip install failed. ML plugins may not work.
            echo     Run manually: pip install -r plugins\ml\requirements.txt
        ) else (
            echo [OK] ML Python packages installed.
        )
    ) else (
        echo [OK] ML Python packages present.
    )
) else (
    echo [--] Python not found. ML plugins will be unavailable.
    echo     Install from: https://www.python.org/downloads/
)

:: ------------------------------------------------------------
:: 4. Report missing critical deps
:: ------------------------------------------------------------
if defined MISSING (
    echo.
    echo [!] Missing critical dependencies:%MISSING%
    echo     Motoko requires FFmpeg to function.
    echo     Install the missing tools and re-run this script.
    pause
    exit /b 1
)

:: ------------------------------------------------------------
:: 5. Build motoko if needed
:: ------------------------------------------------------------
if not exist "%ROOT%target\release\motoko.exe" set "NEED_BUILD=1"

if "%NEED_BUILD%"=="1" (
    echo.
    echo [*] Building motoko...
    cargo build --release
    if !errorlevel! neq 0 (
        echo [!] Build failed.
        pause
        exit /b 1
    )
    echo [OK] Build complete.
)

:: ------------------------------------------------------------
:: 6. Run motoko with forwarded arguments
:: ------------------------------------------------------------
echo.
"%ROOT%target\release\motoko.exe" %*
