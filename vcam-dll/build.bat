@echo off
setlocal
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul
if errorlevel 1 exit /b 1
cd /d "%~dp0"
cl /nologo /LD /O2 /EHsc /MT /DUNICODE /D_UNICODE glen_dongo_vcam.cpp /Fe:glen_dongo_vcam.dll /link /DEF:glen_dongo_vcam.def ole32.lib oleaut32.lib advapi32.lib user32.lib strmiids.lib uuid.lib winmm.lib
exit /b %errorlevel%
