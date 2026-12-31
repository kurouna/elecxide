@echo off
REM 注釈
set NAME=app
if "%NAME%"=="x" goto end
call other.bat
:end
