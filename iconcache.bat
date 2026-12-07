@echo off
:: Clears Explorer's thumbnail and icon caches, so the 3D model thumbnails are drawn again
:: (for checking how 3Dv renders them). Windows only. Explorer is restarted: the taskbar and
:: open Explorer windows disappear for a moment.
::   iconcache.bat
:: The same cleanup runs when 3Dv is uninstalled with "Delete the application data".
setlocal
set "CACHE=%LOCALAPPDATA%\Microsoft\Windows\Explorer"

echo Stopping the 3Dv thumbnail server...
powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name='3Dv.exe'\" | Where-Object { $_.CommandLine -like '*3dv-thumbnail-server*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }" >nul 2>&1

echo Stopping Explorer...
taskkill /f /im explorer.exe >nul 2>&1
:: Explorer's thumbnail extraction surrogates keep the cache files open too.
taskkill /f /fi "IMAGENAME eq dllhost.exe" /fi "USERNAME eq %USERNAME%" >nul 2>&1
timeout /t 2 /nobreak >nul

echo Deleting the thumbnail and icon caches...
del /f /q /a "%CACHE%\thumbcache_*.db" >nul 2>&1
del /f /q /a "%CACHE%\iconcache_*.db" >nul 2>&1
del /f /q /a "%LOCALAPPDATA%\IconCache.db" >nul 2>&1

set "LEFT=0"
for %%F in ("%CACHE%\thumbcache_*.db") do set "LEFT=1"

echo Starting Explorer...
start "" explorer.exe
:: Rebuilds the icon cache of the shell at once.
ie4uinit.exe -show >nul 2>&1

if "%LEFT%"=="1" (
    echo Some cache files were in use and stay; run this again or sign out and in.
) else (
    echo Done: thumbnails are rendered again when a folder is opened.
)
endlocal
