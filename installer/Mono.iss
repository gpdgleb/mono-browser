[Setup]
AppId=MonoBrowser.Desktop
AppName=Mono Browser
AppVersion=0.7.2
AppVerName=Mono Browser 0.7.2
VersionInfoVersion=0.7.2.0
VersionInfoDescription=Установка Mono Browser
DefaultDirName={localappdata}\Programs\Mono Browser
DefaultGroupName=Mono Browser
DisableProgramGroupPage=yes
DisableWelcomePage=no
DisableDirPage=no
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
LicenseFile=Agreement.txt
UninstallDisplayIcon={app}\Mono.exe
OutputDir=..
OutputBaseFilename=Mono-Setup-0.7.2-x64
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern dark hidebevels includetitlebar
WizardBackColor=#141414
WizardImageFile=..\target\brand.png
WizardSmallImageFile=..\target\small.png
WizardImageStretch=yes
SetupIconFile=..\target\mono.ico
CloseApplications=no

[Languages]
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[Messages]
WelcomeLabel1=Добро пожаловать в Mono
WelcomeLabel2=Браузер для Windows с чёрно-белым интерфейсом и настраиваемой главной страницей.%n%nПеред установкой закройте все окна Mono. Ваш профиль и настройки сохранятся.%n%nНажмите «Далее», чтобы прочитать соглашение.
LicenseLabel=Пользовательское соглашение
FinishedLabel=Mono установлен. Чтобы выбрать фон, откройте новую вкладку и нажмите «Настроить» → «Выбрать изображение».

[Tasks]
Name: desktopicon; Description: "Создать ярлык на рабочем столе"; Flags: unchecked

[Files]
Source: "..\target\MonoUpdate.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\Mono.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\ThirdParty.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\GUIDE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "Agreement.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "NOTICE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Mono"; Filename: "{app}\Mono.exe"
Name: "{userdesktop}\Mono"; Filename: "{app}\Mono.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Mono.exe"; Description: "Открыть Mono"; Flags: nowait postinstall skipifsilent

[Code]
function HasRuntime: Boolean;
var
  Ver: String;
  Key: String;
begin
  Key := 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  Result := RegQueryStringValue(HKLM32, Key, 'pv', Ver) and (Ver <> '') and (Ver <> '0.0.0.0');
  if not Result then
    Result := RegQueryStringValue(HKCU, Key, 'pv', Ver) and (Ver <> '') and (Ver <> '0.0.0.0');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
  Probe: TFileStream;
begin
  Result := '';
  if WizardSilent and FileExists(ExpandConstant('{app}\Mono.exe')) then begin
    try
      Probe := TFileStream.Create(ExpandConstant('{app}\Mono.exe'), fmOpenReadWrite or fmShareExclusive);
      Probe.Free;
    except
      Result := 'Закройте окна Mono перед обновлением.';
      exit;
    end;
  end;
  if not HasRuntime then begin
    Result := 'Установите Microsoft Edge WebView2 Runtime (Evergreen, x64) и повторите попытку.';
    if not WizardSilent then
      if MsgBox(Result + #13#10 + 'Открыть страницу Microsoft?', mbConfirmation, MB_YESNO) = IDYES then
        ShellExec('open', 'https://developer.microsoft.com/microsoft-edge/webview2/#download-section', '', '', SW_SHOWNORMAL, ewNoWait, Code);
  end;
end;
