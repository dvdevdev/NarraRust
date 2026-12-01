@echo off
setlocal
if exist "%USERPROFILE%\.cargo\bin" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
if exist "%VSWHERE%" (
  for /f "usebackq tokens=*" %%i in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VSROOT=%%i"
)
if defined VSROOT call "%VSROOT%\Common7\Tools\VsDevCmd.bat" -arch=x64
if not defined VSROOT echo Visual Studio C++ Build Tools nao encontrado. Consulte README.md.
cargo build --release
if errorlevel 1 exit /b %errorlevel%
copy /Y "target\release\narrarust.exe" "NarraRust.exe" >nul
echo Executavel: target\release\narrarust.exe
echo Cópia portátil: NarraRust.exe
