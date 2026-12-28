$ErrorActionPreference='Stop'
$env:GCM_INTERACTIVE='never'
$auth=("protocol=https`nhost=github.com`nusername=gpdgleb`n`n" | git credential fill) | ConvertFrom-StringData
if(!$auth.password){throw 'missing'}
$h=@{Authorization="Bearer $($auth.password)";Accept='application/vnd.github+json';'User-Agent'='MonoBrowserRelease'}
$api='https://api.github.com/repos/gpdgleb/mono-browser-releases'
$version=(Get-Content latest.txt).Split('|')[0]
$file="Mono-Setup-$version-x64.exe"
$hash=(Get-FileHash $file).Hash
if($hash -ne (Get-Content latest.txt).Split('|')[1]){throw 'Hash mismatch'}
if([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Resolve-Path target/release/Mono.exe))).Contains((Get-Content ui/portrait.b64 -Raw).Substring(0,512))){throw 'Personal build'}
$body="На главной странице появились удобная форма добавления ярлыков, удаление крестиком и отмена удаления. В версии 0.7.2 ярлыки на главной показывают значки сайтов. Перетащите ярлык мышью или нажмите Shift и стрелку влево или вправо. Порядок сохраняется автоматически. Исходный код — https://github.com/gpdgleb/mono-browser. Начиная с 0.7.1 открывайте Chrome Web Store через меню расширений, выбирайте дополнение и нажимайте «Установить в Mono» возле адреса. Поддерживаются совместимые расширения Manifest V3 до 32 МиБ. Перед подтверждением проверьте разрешения. В версии 0.7 появились значки сайтов, установка расширений из папки или ZIP, управление и закрепление расширений. Экономия памяти теперь распространяется на все уснувшие вкладки. Устанавливайте расширения только из доверенных источников. Совместимость с Chrome ограничена возможностями WebView2.`n`nУстановите $file для Windows x64. Закройте все окна Mono перед установкой. Начиная с 0.6, после закрытия обычного окна Mono проверяет выпуски GitHub, сверяет подпись и SHA-256 и устанавливает более новую версию. Адрес вводить не нужно. Файл latest.txt нужен только программе. Обновления можно отключить в настройках.`n`nДля перехода с 0.5 и более ранних версий запустите установщик вручную один раз. Используется локальный сертификат подписи, поэтому Windows может показать предупреждение.`n`nSHA-256  $hash"
if((Get-Item $file).VersionInfo.FileVersion.Trim() -ne "$version.0"){throw 'Version mismatch'}
if((Get-AuthenticodeSignature $file).SignerCertificate.Thumbprint -ne (Get-Content installer/local.thumbprint).Trim() -and (Get-AuthenticodeSignature $file).Status -ne 'Valid'){throw 'Wrong publisher'}
$data=@{tag_name="v$version";name="Mono Browser $version · Windows x64";body=$body;draft=$true} |ConvertTo-Json
$draft=Invoke-RestMethod "$api/releases" -Method Post -Body $data -ContentType 'application/json; charset=utf-8' -Headers $h
$draft.id
foreach($f in @($file,'latest.txt')){
 $upload='https://uploads.github.com/repos/gpdgleb/mono-browser-releases/releases/'+$draft.id+'/assets?name='+$f
 $asset=Invoke-RestMethod $upload -Method Post -Headers $h -InFile $f -ContentType 'application/octet-stream'
 if($asset.size -ne (Get-Item $f).Length -or $asset.state -ne 'uploaded'){throw 'Upload failed'}
 if($asset.digest -and $asset.digest -ne "sha256:$((Get-FileHash $f).Hash)"){throw 'Digest mismatch'}
 $asset.name
}
(Invoke-RestMethod "$api/releases/$($draft.id)" -Method Patch -Headers $h -Body '{"draft":false,"make_latest":"true"}' -ContentType 'application/json').html_url
