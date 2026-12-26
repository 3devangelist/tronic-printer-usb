; Inno Setup script. installer\package.ps1 builds it with: iscc /DAppVersion=1.2.3 installer\tronic-printer.iss
; The result is installer\Output\TronicPrinterUSB-Setup-<version>.exe

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#define AppName "Tronic Printer USB"

[Setup]
; Never change AppId: it is how a new version finds and replaces the old one. It is not the id of
; the original Bluetooth app, so both can be installed side by side.
AppId={{3C0C4C09-DF7A-4E26-83C0-6B494911169F}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppName}
AppPublisherURL=https://github.com/3devangelist/tronic-printer-usb
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
UninstallDisplayIcon={app}\tronic-printer.exe
SetupIconFile=..\assets\icon.ico
OutputDir=Output
OutputBaseFilename=TronicPrinterUSB-Setup-{#AppVersion}
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Per-user by default (no admin prompt); the user can choose "for all users".
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
; Update in place: close the running app first, and start it again afterwards.
CloseApplications=yes
RestartApplications=no
WizardStyle=modern
; The language follows Windows.
ShowLanguageDialog=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "pt"; MessagesFile: "compiler:Languages\Portuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\tronic-printer.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\tronic-print.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\tronic-mcp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\assets\icons\LICENSE"; DestDir: "{app}"; DestName: "LICENSE-icons.txt"; Flags: ignoreversion
Source: "..\assets\pictures\*.md"; DestDir: "{app}\licences"; Flags: ignoreversion
Source: "..\assets\pictures\*.txt"; DestDir: "{app}\licences"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\tronic-printer.exe"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\tronic-printer.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\tronic-printer.exe"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
