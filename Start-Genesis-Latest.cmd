@echo off
setlocal
set "ROOT=%~dp0"
set "PATH=%ROOT%.rust-tools\mingw\mingw64\bin;%PATH%"
set "GENESIS_RUNTIME=%ROOT%target\manager-runtime-v14-genesis-alpha-4-verkeer"
set "GENESIS_MANAGER_HOST=127.0.0.18"
set "GENESIS_MANAGER_PORT=1261"
set "GENESIS_GAME_PORT=1260"
set "GENESIS_SAVE_SCHEMA=genesis-save-schema-14-streets-and-transit"
set "GENESIS_COMPAT_RUNTIME4=%ROOT%target\manager-runtime"
set "GENESIS_COMPAT_RUNTIME12=%ROOT%target\manager-runtime-v12-genesis-alpha-2-visfix"
set "GENESIS_COMPAT_RUNTIME13=%ROOT%target\manager-runtime-v13-genesis-alpha-3"
set "GENESIS_COMPAT_RUNTIME8=%ROOT%target\manager-runtime-v8-intersections"
if not exist "%ROOT%target\genesis-desktop-app\Genesis.exe" (
  echo Genesis desktop app is missing. Use Start-Genesis-Browser.cmd or rebuild the desktop host.
  exit /b 1
)
cd /d "%ROOT%"
start "" "%ROOT%target\genesis-desktop-app\Genesis.exe" --root "%ROOT:~0,-1%"
exit /b
