@echo off
setlocal enabledelayedexpansion
set "APP_VERSION=1.3.1"
title Mod Controler Pro - Compilador y Empaquetador Release v%APP_VERSION%
chcp 65001 >nul

echo ==============================================================================
echo   🎮 Mod Controler Pro v%APP_VERSION% — Compilación y Empaquetado Automático
echo ==============================================================================
echo.
echo [1/4] Compilando Frontend y Generando Instalador NSIS (Release)...
call npm run tauri build
if %ERRORLEVEL% NEQ 0 (
    echo.
    echo ❌ Error durante la compilación. Revisa los errores anteriores.
    pause
    exit /b %ERRORLEVEL%
)

echo.
echo [2/4] Localizando instalador y ejecutable portable...
set "NSIS_DIR=src-tauri\target\release\bundle\nsis"
set "EXE_DIR=src-tauri\target\release"
set "DOWNLOADS_DIR=%USERPROFILE%\Downloads"

set "SETUP_FILE="
for %%F in ("%NSIS_DIR%\*.exe") do (
    set "SETUP_FILE=%%F"
    set "SETUP_NAME=%%~nxF"
)

if not defined SETUP_FILE (
    echo ❌ No se encontró el instalador generado en %NSIS_DIR%.
    pause
    exit /b 1
)

echo Instalador detectado: !SETUP_NAME!

echo.
echo [3/4] Copiando a la Raíz del Proyecto y a la Carpeta Descargas...
copy /Y "!SETUP_FILE!" ".\!SETUP_NAME!" >nul
echo  ✓ Copiado en la raíz: .\%SETUP_NAME%

if exist "%DOWNLOADS_DIR%" (
    copy /Y "!SETUP_FILE!" "%DOWNLOADS_DIR%\!SETUP_NAME!" >nul
    echo  ✓ Copiado en Descargas: %DOWNLOADS_DIR%\!SETUP_NAME!
)

if exist "%EXE_DIR%\mod-controler-pro.exe" (
    set "PORTABLE_NAME=ModControlerPro_Portable_v%APP_VERSION%.exe"
    copy /Y "%EXE_DIR%\mod-controler-pro.exe" ".\!PORTABLE_NAME!" >nul
    echo  ✓ Copiado ejecutable portable en la raíz: .\!PORTABLE_NAME!
    if exist "%DOWNLOADS_DIR%" (
        copy /Y "%EXE_DIR%\mod-controler-pro.exe" "%DOWNLOADS_DIR%\!PORTABLE_NAME!" >nul
        echo  ✓ Copiado ejecutable portable en Descargas: %DOWNLOADS_DIR%\!PORTABLE_NAME!
    )
)

echo.
echo [4/4] Limpiando archivos temporales pesados de compilación...
echo  (Eliminando carpetas temporales target para ahorrar espacio en disco...)
cd src-tauri
call cargo clean
cd ..
if exist "dist" (
    rmdir /S /Q "dist" >nul 2>&1
)

echo.
echo ==============================================================================
echo   ✨ ¡COMPILACIÓN Y LIMPIEZA COMPLETADA CON ÉXITO!
echo ==============================================================================
echo  📦 Instalador Setup:
echo     - Raíz del proyecto: .\%SETUP_NAME%
echo     - Carpeta Descargas: %DOWNLOADS_DIR%\%SETUP_NAME%
echo.
echo  🚀 Ejecutable Portable:
echo     - Raíz del proyecto: .\ModControlerPro_Portable_v%APP_VERSION%.exe
echo     - Carpeta Descargas: %DOWNLOADS_DIR%\ModControlerPro_Portable_v%APP_VERSION%.exe
echo ==============================================================================
echo.
pause

