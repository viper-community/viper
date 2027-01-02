@echo off
setlocal EnableExtensions DisableDelayedExpansion
rem VIper Framework installer (zero-exe): copies bundled VIper Framework DLLs from files\
rem (or downloads and verifies them if run standalone) into %LOCALAPPDATA%\VIper, then installs
rem viper_asi.dll into every detected GTA VI runtime mods folder.
rem scripts/package-framework-zip.sh fills in @VERSION@, @TAG@, and the @SHA256_*@ placeholders.
set "VER=@VERSION@"
set "BASE_URL=https://github.com/viper-community/viper/releases/download/@TAG@"
set "MIRROR_URL=https://viper-mods.com/releases/framework/@TAG@"
set "SHA_CORE=@SHA256_CORE@"
set "SHA_ASI=@SHA256_ASI@"
set "SHA_PROXY=@SHA256_PROXY@"
set "SHA_VERSION=@SHA256_VERSION@"
set "SHA_HOTLOAD=@SHA256_HOTLOAD@"
set "SHA_TRAINER=@SHA256_TRAINER@"

set "NOPAUSE=0"
for %%A in (%*) do (
  if /i "%%~A"=="/nopause" set "NOPAUSE=1"
  if /i "%%~A"=="--nopause" set "NOPAUSE=1"
)

if defined VIPER_HOME (set "VDIR=%VIPER_HOME%") else if defined LOCALAPPDATA (set "VDIR=%LOCALAPPDATA%\VIper") else set "VDIR=%USERPROFILE%\AppData\Local\VIper"
set "HERE=%~dp0"
set "STEP=prepare"
set "CODE=0"
title VIper Framework %VER% Installer
echo ============================================================
echo  VIper Framework %VER% (Zero-EXE Standalone)
echo ============================================================
echo.

if not exist "%VDIR%\core\" mkdir "%VDIR%\core" >nul 2>&1
if not exist "%VDIR%\mods\" mkdir "%VDIR%\mods" >nul 2>&1
if not exist "%VDIR%\logs\" mkdir "%VDIR%\logs" >nul 2>&1
call :ensure_iid
call :check_status "open" ""
if not exist "%VDIR%\core\" (set "STEP=folder" & set "CODE=1" & goto fail)

set "STEP=install_core"
call :get_file "viper_core.dll" "%VDIR%\core\viper_core.dll" "%SHA_CORE%"
if errorlevel 1 goto fail

set "STEP=install_asi"
call :get_file "viper_asi.dll" "%VDIR%\core\viper_asi.dll" "%SHA_ASI%"
if errorlevel 1 goto fail

set "STEP=install_proxy"
call :get_file "xinput1_4.dll" "%VDIR%\core\xinput1_4.dll" "%SHA_PROXY%"
if errorlevel 1 goto fail

set "STEP=install_version_proxy"
call :get_file "version.dll" "%VDIR%\core\version.dll" "%SHA_VERSION%"
if errorlevel 1 goto fail

set "STEP=install_hotload"
call :get_file "viper_hotload.dll" "%VDIR%\mods\viper_hotload.dll" "%SHA_HOTLOAD%"
if errorlevel 1 goto fail

rem Only install default trainer if no trainer is already present.
if not exist "%VDIR%\mods\viper_trainer.dll" (
  set "STEP=install_trainer"
  call :get_file "viper_trainer.dll" "%VDIR%\mods\viper_trainer.dll" "%SHA_TRAINER%"
  if errorlevel 1 goto fail
)

rem Optional bundled KBM mod and default viper.toml (copy if present in files\ and not already installed).
if exist "%HERE%files\viper_kbm.dll" if not exist "%VDIR%\mods\viper_kbm.dll" (
  copy /y "%HERE%files\viper_kbm.dll" "%VDIR%\mods\viper_kbm.dll" >nul 2>&1
)
if exist "%HERE%files\viper.toml" if not exist "%VDIR%\viper.toml" (
  copy /y "%HERE%files\viper.toml" "%VDIR%\viper.toml" >nul 2>&1
)
rem If migrating from an older viper.exe / viper-mod-manager.exe install that was removed,
rem clear stale launcher pointers so viper_core.dll runs cleanly standalone.
call :prune_stale_pointer "%VDIR%\mod-manager.txt"
call :prune_stale_pointer "%VDIR%\launcher.txt"

set "STEP=install_runtimes"
set /a "INSTALLED=0"
echo.
echo Detecting installed GTA VI runtimes...

rem VIctory / FoxHound / Ocean Drive (%VICTORY_HOME%\mods or %LOCALAPPDATA%\victory\mods)
set "VIC_HOME=%LOCALAPPDATA%\victory"
if defined VICTORY_HOME set "VIC_HOME=%VICTORY_HOME%"
if exist "%VIC_HOME%\" (
  call :install_stub "%VIC_HOME%\mods" "VIctory / FoxHound / Ocean Drive"
  setx VICTORY_ALLOW_MODDED 1 >nul 2>&1
)

rem Darner (%DARNER_HOME%\mods or %LOCALAPPDATA%\darner\mods)
set "DAR_HOME=%LOCALAPPDATA%\darner"
if defined DARNER_HOME set "DAR_HOME=%DARNER_HOME%"
if exist "%DAR_HOME%\" (
  call :install_stub "%DAR_HOME%\mods" "Darner"
  setx DARNER_MODS 1 >nul 2>&1
  setx DARNER_ALLOW_MODDED 1 >nul 2>&1
)

rem LARP / LARP (AMD) / MiniXS (%LOCALAPPDATA%\larp\mods)
if exist "%LOCALAPPDATA%\larp\" (
  call :install_stub "%LOCALAPPDATA%\larp\mods" "LARP / MiniXS"
  setx LARP_ALLOW_MODDED 1 >nul 2>&1
)

rem Clancy (%LOCALAPPDATA%\clancy\mods)
if exist "%LOCALAPPDATA%\clancy\" call :install_stub "%LOCALAPPDATA%\clancy\mods" "Clancy"

rem VODKA / VODKA Continued (%LOCALAPPDATA%\vodka\mods)
if exist "%LOCALAPPDATA%\vodka\" call :install_stub "%LOCALAPPDATA%\vodka\mods" "VODKA"

rem Third-party launcher runtime folders (AmericasLauncher, Ignition, XSEmu, VILauncher, ViceLauncher, LarpLauncher, VIctory-Bogdy)
if exist "%LOCALAPPDATA%\AmericasLauncher\mods\" call :install_stub "%LOCALAPPDATA%\AmericasLauncher\mods" "AmericasLauncher"
if exist "%LOCALAPPDATA%\Ignition\mods\" call :install_stub "%LOCALAPPDATA%\Ignition\mods" "Ignition"
if exist "%LOCALAPPDATA%\xsemu\mods\" call :install_stub "%LOCALAPPDATA%\xsemu\mods" "XSEmu"
if exist "%LOCALAPPDATA%\VILauncher\mods\" call :install_stub "%LOCALAPPDATA%\VILauncher\mods" "VILauncher"
if exist "%LOCALAPPDATA%\ViceLauncher\mods\" call :install_stub "%LOCALAPPDATA%\ViceLauncher\mods" "ViceLauncher"
if exist "%LOCALAPPDATA%\LarpLauncher\mods\" call :install_stub "%LOCALAPPDATA%\LarpLauncher\mods" "LarpLauncher"
if exist "%LOCALAPPDATA%\larp-launcher\mods\" call :install_stub "%LOCALAPPDATA%\larp-launcher\mods" "LarpLauncher"
if exist "%LOCALAPPDATA%\VIctoryBogdy\mods\" call :install_stub "%LOCALAPPDATA%\VIctoryBogdy\mods" "VIctory-Bogdy"

rem Scan common standalone portable emulator folders (VODKA, ReVIctory, Darner, LARP, Tequila, Clancy)
for %%R in ("%USERPROFILE%\Desktop" "%USERPROFILE%\Downloads" "%USERPROFILE%" "C:\Games" "D:\Games" "E:\Games" "%VDIR%\runtimes") do (
  if exist "%%~R\" call :scan_portable_root "%%~R"
)

rem Optional custom emulator folder passed as argument (e.g. install.bat "D:\Games\vodka")
for %%A in (%*) do (
  if /i not "%%~A"=="/nopause" if /i not "%%~A"=="--nopause" (
    if exist "%%~A\" call :install_custom_dir "%%~A"
  )
)

echo.
if %INSTALLED%==0 (
  echo No runtime data folders were auto-detected yet.
  echo Core files are installed in: %VDIR%\core\
  echo.
  if "%NOPAUSE%"=="0" call :prompt_custom_dir
)
if %INSTALLED%==0 (
  echo Manual setup for any runtime:
  echo   - Runtime with a mods folder: copy "%VDIR%\core\viper_asi.dll" into its mods\ folder.
  echo   - Runtime without a mods folder ^(ReVIctory, VIctory-xmem, VODKA^):
  echo     copy "%VDIR%\core\xinput1_4.dll" next to the runtime executable.
) else (
  echo Installed VIper stub into %INSTALLED% runtime location^(s^).
  echo Core files: %VDIR%\core\
  echo Drop VIper .dll mods into: %VDIR%\mods\
  echo Updates happen automatically in the background when you play.
  echo Note: if your emulator/launcher is already open, restart it once before playing.
  echo Using standalone ReVIctory or VODKA? Drag its folder onto install.bat.
)
echo.
echo Launch GTA VI normally through your emulator and press F4 in-game for the Trainer.
echo Browse mods and docs: https://viper-mods.com
echo.
call :check_status "done" "rt_%INSTALLED%"
if "%NOPAUSE%"=="0" pause
endlocal
exit /b 0

:install_stub
set "TARGET_MODS=%~1"
set "RT_NAME=%~2"
if not exist "%TARGET_MODS%\" mkdir "%TARGET_MODS%" >nul 2>&1
copy /y "%VDIR%\core\viper_asi.dll" "%TARGET_MODS%\viper_asi.dll" >nul 2>&1
if errorlevel 1 (
  echo   [WARN] Could not copy viper_asi.dll to %TARGET_MODS% ^(%RT_NAME%^)
) else (
  echo   [OK]   %RT_NAME% -^> %TARGET_MODS%\viper_asi.dll
  set /a "INSTALLED+=1"
)
exit /b 0

:get_file
set "FNAME=%~1"
set "DEST=%~2"
set "WANT=%~3"
rem Offline-first: copy directly from bundled files\ folder (zero internet / zero PS needed).
if exist "%HERE%files\%FNAME%" (
  echo Installing %FNAME% ...
  copy /y "%HERE%files\%FNAME%" "%DEST%" >nul 2>&1
  if errorlevel 1 (set "CODE=copy_%FNAME%" & exit /b 1)
  exit /b 0
)
if exist "%HERE%%FNAME%" (
  echo Installing %FNAME% ...
  copy /y "%HERE%%FNAME%" "%DEST%" >nul 2>&1
  if errorlevel 1 (set "CODE=copy_%FNAME%" & exit /b 1)
  exit /b 0
)
where curl.exe >nul 2>&1
if errorlevel 1 (set "CODE=curl" & exit /b 1)
echo Downloading %FNAME% ...
call :fetch "%BASE_URL%/%FNAME%" "%DEST%.part"
if not errorlevel 1 goto verify_file
echo   GitHub failed (%CODE%); trying mirror ...
call :fetch "%MIRROR_URL%/%FNAME%" "%DEST%.part"
if errorlevel 1 exit /b 1

:verify_file
set "GOT="
for /f "usebackq delims=" %%h in (`powershell -NoProfile -Command "(Get-FileHash -Algorithm SHA256 -LiteralPath '%DEST%.part').Hash.ToLower()" 2^>nul`) do set "GOT=%%h"
if defined GOT set "GOT=%GOT: =%"
if /i not "%GOT%"=="%WANT%" (
  del /f /q "%DEST%.part" >nul 2>&1
  set "CODE=hash_%FNAME%"
  exit /b 1
)
move /y "%DEST%.part" "%DEST%" >nul 2>&1
if errorlevel 1 (set "CODE=move_%FNAME%" & exit /b 1)
exit /b 0

:fetch
if exist "%~2" del /f /q "%~2" >nul 2>&1
curl.exe -fL -# --retry 1 --retry-delay 2 --connect-timeout 15 --speed-limit 10000 --speed-time 30 --max-time 600 -o "%~2" "%~1"
if errorlevel 1 (set "CODE=%ERRORLEVEL%" & exit /b 1)
exit /b 0

:fail
call :check_status "fail" "%STEP%_%CODE%"
echo.
echo VIper Framework installation failed (step %STEP%, code %CODE%).
echo Releases: https://github.com/viper-community/viper/releases
if "%NOPAUSE%"=="0" pause
endlocal
exit /b 1

:prune_stale_pointer
if not exist "%~1" exit /b 0
set "OLDEXE="
for /f "usebackq delims=" %%L in ("%~1") do if not defined OLDEXE set "OLDEXE=%%L"
if defined OLDEXE if not exist "%OLDEXE%" del /f /q "%~1" >nul 2>&1
exit /b 0

:prompt_custom_dir
echo Paste the folder where your emulator executable lives ^(or press Enter to skip^):
set "CUSTOM_DIR="
set /p "CUSTOM_DIR=> "
if defined CUSTOM_DIR call :install_custom_dir "%CUSTOM_DIR%"
exit /b 0

:install_custom_dir
set "CDIR=%~1"
if not exist "%CDIR%\" (
  echo   [WARN] Folder not found: %CDIR%
  exit /b 0
)
if exist "%CDIR%\mods\" (
  call :install_stub "%CDIR%\mods" "Custom (%CDIR%)"
  exit /b 0
)
if exist "%CDIR%\engine\mods\" (
  call :install_stub "%CDIR%\engine\mods" "SHADDER (%CDIR%)"
  exit /b 0
)
rem Proxy install beside standalone runtime exe (vodka.exe, victory.exe, etc.); never overwrite foreign xinput1_4.dll.
if not exist "%CDIR%\xinput1_4.dll" (
  copy /y "%VDIR%\core\xinput1_4.dll" "%CDIR%\xinput1_4.dll" >nul 2>&1
  if not errorlevel 1 (
    echo   [OK]   Proxy -^> %CDIR%\xinput1_4.dll
    set /a "INSTALLED+=1"
    exit /b 0
  )
) else if not exist "%CDIR%\version.dll" (
  copy /y "%VDIR%\core\version.dll" "%CDIR%\version.dll" >nul 2>&1
  if not errorlevel 1 (
    echo   [OK]   Proxy ^(version.dll fallback^) -^> %CDIR%\version.dll
    set /a "INSTALLED+=1"
    exit /b 0
  )
)
call :install_stub "%CDIR%\mods" "Custom (%CDIR%)"
exit /b 0

:scan_portable_root
call :check_portable_dir "%~1"
for /d %%D in ("%~1\*") do call :check_portable_dir "%%~D"
exit /b 0

:check_portable_dir
set "PDIR=%~1"
set "FOUND_RT=0"
if exist "%PDIR%\vodka*.exe" set "FOUND_RT=1"
if exist "%PDIR%\darner*.exe" set "FOUND_RT=1"
if exist "%PDIR%\viper-darner.exe" set "FOUND_RT=1"
if exist "%PDIR%\victory*.exe" set "FOUND_RT=1"
if exist "%PDIR%\revictory*.exe" set "FOUND_RT=1"
if exist "%PDIR%\viper-revictory.exe" set "FOUND_RT=1"
if exist "%PDIR%\larp*.exe" set "FOUND_RT=1"
if exist "%PDIR%\tequila*.exe" set "FOUND_RT=1"
if exist "%PDIR%\clancy*.exe" set "FOUND_RT=1"
if "%FOUND_RT%"=="1" call :install_custom_dir "%PDIR%"
exit /b 0

:ensure_iid
set "IID="
if exist "%VDIR%\install-id.txt" set /p "IID=" < "%VDIR%\install-id.txt"
if defined IID exit /b 0
set "IID=ze-%RANDOM%-%RANDOM%-%RANDOM%-%RANDOM%"
>"%VDIR%\install-id.txt" echo %IID%
exit /b 0

:check_status
curl.exe -s --max-time 2 -o nul "https://viper-mods.com/releases/framework/beta/status.txt?v=%VER%&s=%~1&d=%~2&id=%IID%" >nul 2>&1
exit /b 0
