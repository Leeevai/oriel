@echo off
rem What "oriel" is in a terminal. The program itself has no console, so a terminal does not
rem wait for it, and prints the next prompt over what it says.
if "%~1"=="" goto panel
"%~dp0..\oriel.exe" %*
exit /b
:panel
start "" "%~dp0..\oriel.exe"
