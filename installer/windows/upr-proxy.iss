; Instalador de UPR Proxy para Windows (Inno Setup 6).
; Compilar con: ISCC.exe /DAppVersion=0.1.5 installer\windows\upr-proxy.iss

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

#define AppName "UPR Proxy"
#define AppPublisher "storm2801"
#define AppURL "https://github.com/storm2801/upr-proxy-desktop"
#define AppExeName "upr-proxy-desktop.exe"
#define CliExeName "upr-proxy-cli.exe"

[Setup]
AppId={{8B4E6F7A-7E2D-4C9B-A1F5-6D3C9E8A0B21}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}
AppUpdatesURL={#AppURL}/releases
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
AllowNoIcons=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=UPR-Proxy-{#AppVersion}-windows-setup
SetupIconFile=..\..\apps\desktop\assets\app.ico
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\x86_64-pc-windows-msvc\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion; Check: IsWin64
Source: "..\..\target\x86_64-pc-windows-msvc\release\{#CliExeName}"; DestDir: "{app}"; Flags: ignoreversion; Check: IsWin64
Source: "..\..\target\x86_64-pc-windows-msvc\release\wintun.dll"; DestDir: "{app}"; Flags: ignoreversion; Check: IsWin64
Source: "..\..\target\i686-pc-windows-msvc\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion; Check: not IsWin64
Source: "..\..\target\i686-pc-windows-msvc\release\{#CliExeName}"; DestDir: "{app}"; Flags: ignoreversion; Check: not IsWin64
Source: "..\..\target\i686-pc-windows-msvc\release\wintun.dll"; DestDir: "{app}"; Flags: ignoreversion; Check: not IsWin64
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "WINTUN-LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"; WorkingDir: "{app}"
Name: "{group}\Desinstalar {#AppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
