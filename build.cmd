@echo off
rem Build ThinTab.exe (bản release tối ưu: LTO + strip + panic=abort)
rem Cần Rust stable: https://rustup.rs
setlocal
cd /d "%~dp0"

where cargo >nul 2>nul || (
    echo [!] Khong tim thay cargo. Cai Rust tai https://rustup.rs roi chay lai.
    exit /b 1
)

echo [1/3] Test (31 bai)...
cargo test --workspace || (echo [!] Test that bai & exit /b 1)

echo [2/3] Build release...
cargo build --release --target x86_64-pc-windows-msvc || (echo [!] Build that bai & exit /b 1)

echo [3/3] Chuan bi ket qua...
if not exist dist mkdir dist
copy /y target\x86_64-pc-windows-msvc\release\ThinTab.exe dist\ThinTab.exe >nul

for %%A in (dist\ThinTab.exe) do echo.
echo ========================================================
echo   Xong: dist\ThinTab.exe  (%%~zA bytes)
echo   Test UI khong can chay: dist\ThinTab.exe --selftest screenshots
echo ========================================================
endlocal
