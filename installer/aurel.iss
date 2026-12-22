; Built by tools\package.ps1, which passes AppVersion and Source.
[Setup]
AppId={{6B0C7C0E-52B1-4C0B-9D0E-A0E11B5E2C51}
AppName=AUREL
AppVersion={#AppVersion}
AppPublisher=AUREL
; Installs for the current user, so no administrator prompt is needed.
PrivilegesRequired=lowest
DefaultDirName={autopf}\AUREL
DisableProgramGroupPage=yes
DisableDirPage=auto
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22621
OutputDir=..\dist
OutputBaseFilename=AUREL-setup
SetupIconFile=..\assets\branding\aurel.ico
UninstallDisplayIcon={app}\aurel.ico
UninstallDisplayName=AUREL
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
CloseApplications=yes

[Tasks]
Name: desktopicon; Description: "Create a desktop shortcut"

[InstallDelete]
; An update must not leave engine files from an older Chromium behind.
Type: filesandordirs; Name: "{app}\locales"

[Files]
Source: "{#Source}\aurel.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\*.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\*.pak"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\*.dat"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\*.bin"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\*.json"; DestDir: "{app}"; Excludes: "archive.json"; Flags: ignoreversion skipifsourcedoesntexist
Source: "{#Source}\locales\*"; DestDir: "{app}\locales"; Flags: ignoreversion
Source: "..\assets\branding\aurel.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\AUREL"; Filename: "{app}\aurel.exe"; IconFilename: "{app}\aurel.ico"
Name: "{autodesktop}\AUREL"; Filename: "{app}\aurel.exe"; IconFilename: "{app}\aurel.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\aurel.exe"; Description: "Open AUREL"; Flags: nowait postinstall skipifsilent
