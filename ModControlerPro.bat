@echo off
title Mod Controler Pro
echo ========================================================
echo   Mod Controler Pro - Universal Game Mod Manager
echo ========================================================
for /f "tokens=5" %%a in ('netstat -aon ^| findstr :1420 ^| findstr LISTENING') do taskkill /f /pid %%a >nul 2>&1
echo Iniciando servidor y ventana de Tauri...
npm run tauri dev
pause
