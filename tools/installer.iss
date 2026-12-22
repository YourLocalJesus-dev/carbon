[Setup]
AppId=CarbonCompatibility.Desktop
AppName=Carbon Compatibility
AppVersion={#Version}
DefaultDirName={userpf}\Carbon Compatibility
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\carbon-compat.exe
OutputDir=..\dist
OutputBaseFilename=Installer
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=no

[Tasks]
Name: desktopicon; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\.local\installer\payload\carbon-compat.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\.local\installer\payload\THIRD-PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\.local\installer\payload\components.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\.local\installer\payload\START-HERE.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Carbon Compatibility"; Filename: "{app}\carbon-compat.exe"
Name: "{userdesktop}\Carbon Compatibility"; Filename: "{app}\carbon-compat.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\carbon-compat.exe"; Description: "Launch Carbon Compatibility"; Flags: postinstall nowait skipifsilent
