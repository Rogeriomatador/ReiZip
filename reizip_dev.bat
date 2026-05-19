@echo off
chcp 65001 >nul
title ReiZip - Painel de Desenvolvimento

set "ROOT=%~dp0"
cd /d "%ROOT%"

:menu
cls
echo =====================================================
echo                  ReiZip - Painel DEV
echo =====================================================
echo.
echo Pasta atual:
echo %CD%
echo.
echo Escolha uma opção:
echo.
echo [1] Rodar o ReiZip no PC
echo [2] Gerar instalador/build do Windows
echo [3] Verificar informações do Tauri
echo [4] Verificar se FFmpeg está instalado
echo [5] Instalar/atualizar pacotes NPM
echo [6] Build Android Debug
echo [7] Procurar APKs gerados
echo [8] Limpar builds temporários do Tauri
echo [9] Abrir pasta do projeto
echo [0] Sair
echo.

set /p OPCAO=Digite o número: 

if "%OPCAO%"=="1" goto dev
if "%OPCAO%"=="2" goto build_windows
if "%OPCAO%"=="3" goto tauri_info
if "%OPCAO%"=="4" goto check_ffmpeg
if "%OPCAO%"=="5" goto npm_install
if "%OPCAO%"=="6" goto android_debug
if "%OPCAO%"=="7" goto find_apks
if "%OPCAO%"=="8" goto clean
if "%OPCAO%"=="9" goto open_folder
if "%OPCAO%"=="0" goto exit

echo.
echo Opção inválida.
pause
goto menu

:dev
cls
echo =====================================================
echo Rodando ReiZip no PC...
echo =====================================================
echo.
call npm.cmd run dev
echo.
pause
goto menu

:build_windows
cls
echo =====================================================
echo Gerando build/instalador do Windows...
echo =====================================================
echo.
call npm.cmd run build
echo.
echo Se deu certo, procure os arquivos em:
echo src-tauri\target\release\bundle\
echo.
pause
goto menu

:tauri_info
cls
echo =====================================================
echo Verificando informações do Tauri...
echo =====================================================
echo.
call npm.cmd run check
echo.
pause
goto menu

:check_ffmpeg
cls
echo =====================================================
echo Verificando FFmpeg...
echo =====================================================
echo.
where ffmpeg >nul 2>nul
if errorlevel 1 (
  echo FFmpeg NÃO encontrado no PATH.
  echo.
  echo Para vídeos funcionarem no Windows, instale o FFmpeg
  echo ou coloque ffmpeg.exe no PATH.
  echo.
  echo Depois teste de novo esta opção.
) else (
  echo FFmpeg encontrado:
  where ffmpeg
  echo.
  ffmpeg -version
)
echo.
pause
goto menu

:npm_install
cls
echo =====================================================
echo Instalando/atualizando pacotes NPM...
echo =====================================================
echo.
call npm.cmd install
echo.
pause
goto menu

:android_debug
cls
echo =====================================================
echo Gerando APK Android Debug...
echo =====================================================
echo.
call npm.cmd run android:build
echo.
echo Depois use a opção 7 para localizar os APKs.
echo.
pause
goto menu

:find_apks
cls
echo =====================================================
echo Procurando APKs gerados...
echo =====================================================
echo.
if exist "src-tauri\gen\android\app\build\outputs\apk" (
  dir /s /b "src-tauri\gen\android\app\build\outputs\apk\*.apk"
) else (
  echo Pasta de APK ainda não existe.
  echo Rode primeiro o build Android.
)
echo.
pause
goto menu

:clean
cls
echo =====================================================
echo Limpando builds temporários...
echo =====================================================
echo.
echo Isso vai remover:
echo src-tauri\target
echo.
set /p CONFIRMAR=Tem certeza? Digite S para confirmar: 
if /I "%CONFIRMAR%"=="S" (
  if exist "src-tauri\target" rmdir /s /q "src-tauri\target"
  echo Limpeza concluída.
) else (
  echo Limpeza cancelada.
)
echo.
pause
goto menu

:open_folder
explorer "%CD%"
goto menu

:exit
exit
