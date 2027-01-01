@echo off
setlocal
set "ROOT=%~dp0"
set "PATH=%ROOT%.rust-tools\mingw\mingw64\bin;%PATH%"
set "CITYBOUND_RUNTIME=%ROOT%target\manager-runtime-v12-genesis-alpha-2"
set "CITYBOUND_MANAGER_HOST=127.0.0.18"
set "CITYBOUND_MANAGER_PORT=1261"
set "CITYBOUND_GAME_PORT=1260"
set "CITYBOUND_SAVE_SCHEMA=citybound-save-schema-12-mobility-grade-separated"
set "CITYBOUND_COMPAT_RUNTIME4=%ROOT%target\manager-runtime"
set "CITYBOUND_COMPAT_RUNTIME8=%ROOT%target\manager-runtime-v8-intersections"
set "CITYBOUND_COMPAT_RUNTIME10=%ROOT%target\manager-runtime-v10-queuefix"
set "CITYBOUND_COMPAT_RUNTIME11=%ROOT%target\manager-runtime-v11-mobility-savefix"
set "CITYBOUND_MANAGED_SAVES=%ROOT%managed-cities"
if not exist "%ROOT%target\genesis-desktop-app-v7\Genesis.exe" (
  echo Genesis desktop app is missing. Use Start-Genesis-Browser.cmd or rebuild the desktop host.
  exit /b 1
)
cd /d "%ROOT%"
start "" "%ROOT%target\genesis-desktop-app-v7\Genesis.exe" --root "%ROOT:~0,-1%"
exit /b
