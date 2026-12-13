#define AppName "HertzTune"
#define AppVersion "0.1.0"
#define AppExe "hertztune.exe"

[Setup]
AppId={{E62B60BB-6D22-4A4D-9F4C-8E9BB9B67120}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=HertzTune
DefaultDirName={autopf}\HertzTune
DefaultGroupName=HertzTune
OutputDir=..\dist
OutputBaseFilename=HertzTune-Setup-x64
ArchitecturesInstallIn64BitMode=x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\\assets\\hertztune.ico
UninstallDisplayIcon={app}\{#AppExe}
PrivilegesRequired=admin

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\hertztune.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\HertzTune"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\HertzTune"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; GroupDescription: "Дополнительные задачи:"

[Run]
Filename: "{app}\{#AppExe}"; Description: "Запустить HertzTune"; Flags: postinstall nowait skipifsilent
