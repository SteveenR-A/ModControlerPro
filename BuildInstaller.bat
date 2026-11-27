@echo off
setlocal enabledelayedexpansion
set "APP_VERSION=1.3.1"
title Mod Controler Pro - Compilador y Empaquetador Nativo GPUI v%APP_VERSION%
chcp 65001 >nul

echo ==============================================================================
echo   Mod Controler Pro v%APP_VERSION% — Compilacion Release Nativa (GPUI)
echo ==============================================================================
echo.
echo [1/2] Compilando binario nativo mcp-gpui (Release)...
cargo build --release -p mcp-gpui --locked
if %ERRORLEVEL% NEQ 0 (
    echo.
    echo Error durante la compilacion. Revisa los errores anteriores.
    pause
    exit /b %ERRORLEVEL%
)

echo.
echo [2/2] Copiando ejecutable a la raiz del proyecto y a Descargas...
set "EXE_PATH=target\release\mcp-gpui.exe"
set "OUT_NAME=ModControlerPro_v%APP_VERSION%_x64.exe"
set "DOWNLOADS_DIR=%USERPROFILE%\Downloads"

if not exist "%EXE_PATH%" (
    echo No se encontro el ejecutable generado en %EXE_PATH%.
    pause
    exit /b 1
)

copy /Y "%EXE_PATH%" ".\%OUT_NAME%" >nul
echo   [OK] Copiado en la raiz: .\%OUT_NAME%

if exist "%DOWNLOADS_DIR%" (
    copy /Y "%EXE_PATH%" "%DOWNLOADS_DIR%\%OUT_NAME%" >nul
    echo   [OK] Copiado en Descargas: %DOWNLOADS_DIR%\%OUT_NAME%
)

echo.
echo ==============================================================================
echo   COMPILACION COMPLETADA CON EXITO
echo ==============================================================================
echo   Ejecutable: .\%OUT_NAME%
echo ==============================================================================
echo.
pause
