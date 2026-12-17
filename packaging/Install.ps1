
$ErrorActionPreference='Stop'
$source=Join-Path $PSScriptRoot 'DesktopOrbit.exe'
if(!(Test-Path -LiteralPath $source -PathType Leaf)){throw 'Extract the entire ZIP before installing.'}
$root=Join-Path $env:LOCALAPPDATA 'Programs\DesktopOrbit'
$exe=Join-Path $root 'DesktopOrbit.exe'
if(@(Get-Process -Name DesktopOrbit -ErrorAction SilentlyContinue).Count){throw 'Use Exit from the Desktop Orbit tray menu before installing.'}
[IO.Directory]::CreateDirectory($root)|Out-Null
$stage=Join-Path $root 'DesktopOrbit.new'
Copy-Item -LiteralPath $source -Destination $stage -Force
if((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $stage).Hash){throw 'Copy verification failed.'}
Move-Item -LiteralPath $stage -Destination $exe -Force
$link=(New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'Desktop Orbit.lnk'))
$link.TargetPath=$exe;$link.WorkingDirectory=$root;$link.IconLocation="$exe,0";$link.Save()
Start-Process -FilePath $exe -WindowStyle Hidden
Write-Output 'Desktop Orbit was installed for the current Windows user.'
