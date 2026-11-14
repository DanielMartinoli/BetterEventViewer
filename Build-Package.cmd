@echo off
rem Builds the BetterEventViewer MSIX bundle into dist\ (double-click, or run it with
rem package.ps1's options, for example: Build-Package -Register).
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0ui\packaging\package.ps1" %*
set code=%errorlevel%
rem Started from Explorer, keep the window open to show the result (not in CI).
if not defined CI echo %cmdcmdline% | find /i "%~0" >nul && pause
exit /b %code%
