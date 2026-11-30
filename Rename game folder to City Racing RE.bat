@echo off
title Rename the game folder to City Racing RE
echo Renames the game folder in "C:\Program Files (x86)\GameTop.com" to "City Racing RE",
echo points every tool and Claude's memory at it, then runs all the checks.
echo.
echo Claude and the game must be CLOSED (Windows will not rename a folder a program is using).
echo You will get one Windows admin prompt - approve it.
echo.
pause
"%LOCALAPPDATA%\Programs\Python\Python314\python.exe" "%~dp0rename_paths.py" finish
echo.
echo The same text is saved in rename_report.txt in the work folder.
pause
