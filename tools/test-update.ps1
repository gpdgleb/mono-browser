# Run from Mono with PowerShell 7 after setup.ps1. Only a temporary profile and install folder.
$ErrorActionPreference='Stop'
$key='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\MonoBrowser.Desktop_is1'
if(Test-Path $key){throw 'A real installation already exists. Use a clean account.'}
$dir=Join-Path (Resolve-Path target).Path ('test-update-'+[guid]::NewGuid().ToString('N'))
$inbox=New-Item -ItemType Directory -Path "$dir\Updates" -Force
$dest="$dir\app"
$src=Get-Content target\Updater.cs -Encoding utf8 -Raw
$src=$src.Replace('Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "MonoBrowser")',('@"'+$dir+'"'))
$src=$src.Replace('Check(args.Length==0?GitHub:args[0]);','Check("");')
$src=$src.Replace('new Version("0.7.3")','new Version("0.6.0")')
$src=$src.Replace('/SP-','/SP- /NOICONS /TASKS=\"\" /DIR=\"'+$dest.Replace('\','\\')+'\"')
$src | Set-Content "$dir\test.cs" -Encoding utf8BOM
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /platform:x64 "/out:$dir\test.exe" "$dir\test.cs"
if($LASTEXITCODE){throw 'Compile failed'}
function Invoke-MonoUpdateTest([string]$Expected){
    $p=Start-Process "$dir\test.exe" -WindowStyle Hidden -PassThru -Wait
    $msg=Get-Content "$dir\update-status.txt" -Raw
    Write-Host $msg
    if($p.ExitCode -ne 0 -or !$msg.Contains($Expected)){throw 'Update check failed'}
}
$setup='Mono-Setup-0.7.3-x64.exe'
(Get-Content latest.txt).Replace('0.7.3','5.0.0') | Set-Content "$inbox\latest.txt" -Encoding ascii
Invoke-MonoUpdateTest 'Подпись'
Copy-Item latest.txt $inbox -Force
'corrupt' | Set-Content "$inbox\$setup"
Invoke-MonoUpdateTest 'Подпись'
Copy-Item $setup $inbox -Force
Invoke-MonoUpdateTest 'Запущена установка'
if((Get-FileHash "$dest\Mono.exe").Hash -ne (Get-FileHash target\release\Mono.exe).Hash){throw 'browser mismatch'}
if((Get-FileHash "$dest\MonoUpdate.exe").Hash -ne (Get-FileHash target\MonoUpdate.exe).Hash){throw 'updater mismatch'}
$p=Start-Process "$dest\unins000.exe" -WindowStyle Hidden -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -Wait -PassThru
if($p.ExitCode -ne 0 -or (Test-Path $key) -or (Test-Path $dest)){throw 'Uninstall failed'}
Write-Host 'Installed files verified and test installation removed.'
