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
echo GENESIS - Latest verified build and Main Menu
echo Existing cities remain untouched. Save and return via the Main Menu.
cd /d "%ROOT%"
powershell -NoProfile -Command "try { $r=Invoke-RestMethod -Uri 'http://127.0.0.18:1261/api/status' -TimeoutSec 2; if ($r.schema -eq $env:CITYBOUND_SAVE_SCHEMA -and $r.runtimeLabel -eq (Split-Path -Leaf $env:CITYBOUND_RUNTIME)) { exit 0 };exit 2 } catch {}; exit 1"
if errorlevel 2 (
 echo The older main menu is still open. Choose Quit Citybound or Quit Genesis there, then reopen Genesis - Latest. No game was closed.
 pause
 exit /b 2
)
if errorlevel 1 start "Genesis Main Menu - Ctrl-C to close safely" node "%ROOT%repo_scripts\city-manager\manager.js"
powershell -NoProfile -Command "for($n=0;$n -lt 24;$n++){try{$r=Invoke-RestMethod -Uri 'http://127.0.0.18:1261/api/status' -TimeoutSec 1;if($r.schema -eq $env:CITYBOUND_SAVE_SCHEMA -and $r.runtimeLabel -eq (Split-Path -Leaf $env:CITYBOUND_RUNTIME)){exit 0}}catch{};Start-Sleep -Milliseconds 500};exit 1"
if errorlevel 1 (
 echo Main menu did not start. Check its window.
 pause
 exit /b 1
)
start "" "http://127.0.0.18:1261/"
