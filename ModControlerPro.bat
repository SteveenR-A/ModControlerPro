@echo off
title Mod Controler Pro (Native GPUI)
echo ========================================================
echo   Mod Controler Pro - Universal Game Mod Manager (GPUI)
echo ========================================================
if "%1"=="--dev" (
    cargo run -p mcp-gpui
) else (
    cargo run --release -p mcp-gpui
)
if errorlevel 1 pause
