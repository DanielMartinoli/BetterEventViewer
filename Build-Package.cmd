@echo off
rem Builds the BetterEventViewer Dev package for this PC (double-click, or run it with
rem package.ps1's options: Build-Package -Register installs it, Build-Package -Store builds
rem the bundle for the Microsoft Store instead).
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0ui\packaging\package.ps1" %*
set code=%errorlevel%
rem Started from Explorer, keep the window open to show the result (not in CI).
if not defined CI echo %cmdcmdline% | find /i "%~0" >nul && pause
exit /b %code%
