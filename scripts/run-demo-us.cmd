@echo off
rem Opens the app on the US DEMO company (Lone Star Office Supply Co., Austin, Texas), not your real data.
rem The demo data lives in %LOCALAPPDATA%\TallyCheck-DemoUS; made by tests\ui\demo-data-us.mjs.
setlocal
set "ACCOUNTING_DATA_DIR=%LOCALAPPDATA%\TallyCheck-DemoUS"
set "APP=%~dp0..\target\debug\accounting-desktop.exe"
if not exist "%APP%" set "APP=%~dp0..\target\release\accounting-desktop.exe"
if not exist "%APP%" (
  echo Build the app first: cargo build -p accounting-desktop
  exit /b 1
)
start "" "%APP%"
