@echo off
setlocal
rem  QW v4 quick runner.  Double-click this file, or drag any .qw file onto it.
set "QW=%USERPROFILE%\.cargo\bin\qw.exe"
set "F=%~1"

if "%F%"=="" (
    echo.
    echo   QW v4 - run a program
    echo   press Enter to run examples\quickstart.qw, or type any .qw file name
    echo.
    set /p "F=  file: "
)
if "%F%"=="" set "F=%~dp0examples\quickstart.qw"

if not exist "%F%" (
    echo.
    echo   Could not find "%F%"
    echo.
    pause
    exit /b 1
)

echo.
echo   running: %F%
echo   ------------------------------------------------------------------
"%QW%" run "%F%"
if errorlevel 1 (
    echo   ------------------------------------------------------------------
    echo   run failed - here is the type check:
    "%QW%" check "%F%"
)
echo   ------------------------------------------------------------------
echo.
pause
