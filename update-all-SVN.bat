@echo off
REM Purpose: Updating every SVN working copy located beside this script in one run.
REM Responsibility: Locating TortoiseProc.exe, finding first-level working copies,
REM and running their updates sequentially through the existing TortoiseSVN install.
REM Side effects: Updating working copies on disk; pausing for the user at the end.

setlocal

set "TORTOISEPROC=C:\Program Files\TortoiseSVN\bin\TortoiseProc.exe"

cd /d "%~dp0"

REM Validate the external executable before starting any update.
if not exist "%TORTOISEPROC%" (
    echo TortoiseProc.exe not found at:
    echo %TORTOISEPROC%
    pause
    exit /b 1
)

echo Updating all SVN working copies with TortoiseSVN...
echo.

REM Update each first-level folder that contains a .svn child, one at a time.
for /d %%D in (*) do (
    if exist "%%D\.svn" (
        echo ==================================================
        echo Updating folder: %%D
        start /wait "" "%TORTOISEPROC%" /command:update /path:"%%D" /closeonend:1
    )
)

echo.
echo Done.
pause