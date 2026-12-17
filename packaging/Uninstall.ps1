
[CmdletBinding(SupportsShouldProcess,ConfirmImpact='Medium')]
param()
$ErrorActionPreference='Stop'
$exe=Join-Path $env:LOCALAPPDATA 'Programs\DesktopOrbit\DesktopOrbit.exe'
$menu=Join-Path ([Environment]::GetFolderPath('Programs')) 'Desktop Orbit.lnk'
if(!(Test-Path -LiteralPath $exe -PathType Leaf)){return}
if(@(Get-Process -Name DesktopOrbit -ErrorAction SilentlyContinue|Where-Object Path -eq $exe).Count){throw 'Exit via the tray menu first to restore the original desktop icons.'}
if(!$PSCmdlet.ShouldProcess('Desktop Orbit for this Windows user','Uninstall')){return}
$key='HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if((Get-ItemPropertyValue -LiteralPath $key -Name RedMonkeyDesktopOrbit -ErrorAction SilentlyContinue) -eq ('"'+$exe+'"')){
 Remove-ItemProperty -LiteralPath $key -Name RedMonkeyDesktopOrbit
}
if(Test-Path -LiteralPath $menu -PathType Leaf){
 $link=(New-Object -ComObject WScript.Shell).CreateShortcut($menu)
 if($link.TargetPath -eq $exe){Remove-Item -LiteralPath $menu}
}
Remove-Item -LiteralPath $exe
Write-Output 'Desktop Orbit removed. Desktop files and app preferences were not deleted.'
