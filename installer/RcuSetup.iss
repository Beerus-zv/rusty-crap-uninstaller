; Inno Setup 6 script for Rusty Crap Uninstaller (RCU), the Rust port of BCUninstaller.
; Build with: iscc.exe RcuSetup.iss  (from the installer folder)
; Requires dist\RCU-portable-6.3.0 to be populated first (see README).

#define MyAppName          "Rusty Crap Uninstaller"
#define MyAppNameShort     "RCU"
#define MyAppPublisher     "Andrés_z"
#define MyAppEditor        "Andrés_z"
#define MyAppURL           "https://github.com/Beerus-zv/rusty-crap-uninstaller"
#define MyAppExeName       "rcu-gui.exe"
#define MyAppVersion       "6.3.0"
#define MyAppVersionShort  "6.3.0"
#define MyAppCopyright     "Copyright " + GetDateTimeString('yyyy','','') + " Andrés_z. Original BCUninstaller (c) Marcin Szeniak and contributors."

#define InputDir           "..\dist\RCU-portable-6.3.0"
#define MainExePath        InputDir + "\" + MyAppExeName

[Setup]
AppId={{5e3c2b1a-7f6d-4a8e-9b2c-1d4e6f8a0b3c}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}
AppComments=Editor: {#MyAppEditor}. Rust port of BCUninstaller. Original project by Marcin Szeniak and contributors.
DefaultDirName={commonpf}\Rusty Crap Uninstaller
DefaultGroupName={#MyAppName}
UninstallDisplayIcon={app}\{#MyAppExeName}
WizardImageFile=assets\bigImage.bmp
WizardSmallImageFile=assets\smallImage.bmp
SetupIconFile=assets\logo.ico
AllowNoIcons=yes
DisableDirPage=no
LicenseFile=..\LICENSE
OutputBaseFilename={#MyAppNameShort}_{#MyAppVersionShort}_setup
OutputDir=..\dist
Compression=lzma2/ultra
SolidCompression=yes
LZMAUseSeparateProcess=yes
LZMADictionarySize=548570
LZMANumFastBytes=273
LZMANumBlockThreads=8
PrivilegesRequired=admin
ArchitecturesAllowed=x86compatible
ArchitecturesInstallIn64BitMode=x64compatible
VersionInfoCompany={#MyAppPublisher}
VersionInfoCopyright={#MyAppCopyright}
VersionInfoProductName={#MyAppName}
VersionInfoProductTextVersion={#MyAppVersion}
VersionInfoTextVersion={#MyAppVersion}

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[Files]
Source: "{#InputDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\Rusty Crap Uninstaller Console"; Filename: "{app}\rcu-console.exe"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{commondesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent shellexec

[UninstallDelete]
Type: files; Name: "{app}\RCU.settings"
Type: files; Name: "{app}\*.log"
Type: files; Name: "{app}\CustomNotes.xml"
Type: files; Name: "{app}\InfoCache.xml"
Type: files; Name: "{app}\CertCache.xml"
Type: files; Name: "{app}\UsageStatistics.xml"
Type: files; Name: "{app}\RatingCashe*"
Type: filesandordirs; Name: "{app}\Cache"