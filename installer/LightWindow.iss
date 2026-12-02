[Setup]
AppId={{7C43DBD3-E822-4D26-9128-E5E4718CFB23}
AppName=LightWindow
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}.0
DefaultDirName={localappdata}\Programs\LightWindow
DefaultGroupName=LightWindow
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0.17763
UninstallDisplayIcon={app}\LightWindow.exe
SetupIconFile=..\assets\lightwindow.ico
OutputBaseFilename=LightWindow-{#AppVersion}-win-x64-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Files]
Source: "{#BrowserExe}"; DestDir: "{app}"; DestName: "LightWindow.exe"
Source: "LightWindow.installed"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#WebViewBootstrapper}"; DestName: "MicrosoftEdgeWebview2Setup.exe"; Flags: dontcopy noencryption

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Icons]
Name: "{userprograms}\LightWindow"; Filename: "{app}\LightWindow.exe"
Name: "{userdesktop}\LightWindow"; Filename: "{app}\LightWindow.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\LightWindow.exe"; Description: "{cm:LaunchProgram,LightWindow}"; Flags: nowait postinstall skipifsilent

[Code]
const
  WebViewKey = 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

function HasWebViewVersion(Root: Integer): Boolean;
var
  Version: String;
begin
  Result := RegQueryStringValue(Root, WebViewKey, 'pv', Version)
    and (Version <> '') and (Version <> '0.0.0.0');
end;

function HasWebViewRuntime: Boolean;
begin
  Result := HasWebViewVersion(HKLM32) or HasWebViewVersion(HKCU);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ExitCode: Integer;
begin
  Result := '';
  if HasWebViewRuntime then
    exit;
  ExtractTemporaryFile('MicrosoftEdgeWebview2Setup.exe');
  if not Exec(ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe'),
    '/silent /install', '', SW_HIDE, ewWaitUntilTerminated, ExitCode) then
    Result := 'Unable to launch Microsoft Edge WebView2 Runtime setup. Error: ' + IntToStr(ExitCode)
  else if not HasWebViewRuntime then
    Result := 'Microsoft Edge WebView2 Runtime is required. Connect to the internet and retry. Exit code: ' + IntToStr(ExitCode);
end;
