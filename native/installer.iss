#define Build "..\.local\upstream\target\release"
[Setup]
AppId=CarbonNative.Desktop
AppName=Carbon Native
AppVersion=0.1.0-preview.4
VersionInfoVersion=0.1.0.4
DefaultDirName={userpf}\Carbon Native
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\carbon-native.exe
SetupIconFile=..\.local\upstream\packaging\carbon.ico
OutputDir=..\dist\native
OutputBaseFilename=Installer
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=no
InfoBeforeFile=preview.txt

[Tasks]
Name: desktopicon; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#Build}\carbon-native.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Build}\lists\*"; DestDir: "{app}\lists"; Flags: ignoreversion recursesubdirs
Source: "{#Build}\notices\*"; DestDir: "{app}\notices"; Flags: ignoreversion recursesubdirs
Source: "preview.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Carbon Native"; Filename: "{app}\carbon-native.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\Carbon Native"; Filename: "{app}\carbon-native.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\carbon-native.exe"; Description: "Launch Carbon Native"; Flags: postinstall nowait skipifsilent
