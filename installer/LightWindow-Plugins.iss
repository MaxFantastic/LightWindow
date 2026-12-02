[Setup]
AppId={{9B92EF2A-357C-4AF2-9D25-9311D388B7D4}
AppName=LightWindow 常用插件包
AppVersion={#PackVersion}
AppPublisher=LightWindow
AppPublisherURL=https://github.com/MaxFantastic/LightWindow
VersionInfoVersion={#PackVersion}.0
DefaultDirName={localappdata}\Programs\LightWindowPlugins
DefaultGroupName=LightWindow 插件包
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64os
MinVersion=10.0.17763
SetupIconFile=..\assets\lightwindow.ico
OutputBaseFilename=LightWindow-Plugins-{#PackVersion}-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=no
RestartApplications=no
InfoBeforeFile={#PluginSource}\USAGE.txt

[Types]
Name: "full"; Description: "全部插件文件"
Name: "custom"; Description: "选择插件文件"; Flags: iscustom

[Components]
Name: "todo"; Description: "待办清单"; Types: full
Name: "sessions"; Description: "标签会话管家"; Types: full
Name: "text"; Description: "文本工具箱"; Types: full

[Files]
Source: "{#PluginSource}\todo\*"; DestDir: "{app}\todo"; Components: todo; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#PluginSource}\tab-sessions\*"; DestDir: "{app}\tab-sessions"; Components: sessions; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#PluginSource}\text-tools\*"; DestDir: "{app}\text-tools"; Components: text; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#PluginSource}\USAGE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PluginSource}\common-pack.json"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\LightWindow 插件包\插件文件夹"; Filename: "{app}"
Name: "{userprograms}\LightWindow 插件包\使用说明"; Filename: "{app}\USAGE.txt"

[Run]
Filename: "{app}"; Description: "打开插件文件夹"; Flags: shellexec postinstall skipifsilent
