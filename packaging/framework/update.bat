@echo off
setlocal EnableExtensions DisableDelayedExpansion
rem VIper Framework manual updater (zero-exe): fetches the latest viper-framework.zip,
rem extracts it to a temporary folder, and runs its install.bat /nopause.
rem All user mods in %LOCALAPPDATA%\VIper\mods\ and viper.toml are preserved.
set "ZIP_URL=https://viper-mods.com/releases/framework/latest/viper-framework.zip"
set "GH_URL=https://github.com/viper-community/viper/releases/latest/download/viper-framework.zip"
set "NOPAUSE=0"
for %%A in (%*) do (
  if /i "%%~A"=="/nopause" set "NOPAUSE=1"
  if /i "%%~A"=="--nopause" set "NOPAUSE=1"
)

title VIper Framework Updater
echo Updating VIper Framework ...
where curl.exe >nul 2>&1
if errorlevel 1 (
  echo curl.exe was not found. Download the latest zip from https://viper-mods.com
  if "%NOPAUSE%"=="0" pause
  exit /b 1
)

set "TMPDIR=%TEMP%\viper-fw-update-%RANDOM%"
mkdir "%TMPDIR%" >nul 2>&1
if not exist "%TMPDIR%\" (
  echo Could not create temporary folder %TMPDIR%.
  if "%NOPAUSE%"=="0" pause
  exit /b 1
)

echo Downloading latest viper-framework.zip ...
curl.exe -fL -# --retry 1 --retry-delay 2 --connect-timeout 15 --max-time 300 -o "%TMPDIR%\viper-framework.zip" "%ZIP_URL%"
if errorlevel 1 (
  echo Trying GitHub Releases ...
  curl.exe -fL -# --retry 1 --retry-delay 2 --connect-timeout 15 --max-time 300 -o "%TMPDIR%\viper-framework.zip" "%GH_URL%"
)
if errorlevel 1 (
  echo Download failed. Visit https://viper-mods.com
  rd /s /q "%TMPDIR%" >nul 2>&1
  if "%NOPAUSE%"=="0" pause
  exit /b 1
)

echo Extracting ...
tar.exe -xf "%TMPDIR%\viper-framework.zip" -C "%TMPDIR%" >nul 2>&1
if errorlevel 1 (
  powershell -NoProfile -Command "Expand-Archive -LiteralPath '%TMPDIR%\viper-framework.zip' -DestinationPath '%TMPDIR%' -Force" >nul 2>&1
)
if not exist "%TMPDIR%\install.bat" (
  echo Could not extract viper-framework.zip.
  rd /s /q "%TMPDIR%" >nul 2>&1
  if "%NOPAUSE%"=="0" pause
  exit /b 1
)

call "%TMPDIR%\install.bat" /nopause
set "RC=%ERRORLEVEL%"
rd /s /q "%TMPDIR%" >nul 2>&1
if not "%RC%"=="0" (
  echo Update failed ^(code %RC%^).
  if "%NOPAUSE%"=="0" pause
  exit /b %RC%
)
echo VIper Framework is up to date.
if "%NOPAUSE%"=="0" pause
endlocal
exit /b 0
