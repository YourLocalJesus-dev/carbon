#define Build "..\.local\target\release"
[Setup]
AppId=CarbonNative.Desktop{code:TestSuffix}
UsePreviousLanguage=no
AppName=Carbon Native
AppVersion={#Version}
VersionInfoVersion={#Numbers}
VersionInfoProductTextVersion={#Version}
DefaultDirName={userpf}\Carbon Native{code:TestSuffix}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\carbon-native.exe
SetupIconFile=browser\packaging\carbon.ico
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
Name: "{userprograms}\Carbon Native"; Filename: "{app}\carbon-native.exe"; WorkingDir: "{app}"; Check: NormalSetup
Name: "{userdesktop}\Carbon Native"; Filename: "{app}\carbon-native.exe"; WorkingDir: "{app}"; Tasks: desktopicon; Check: NormalSetup

[Run]
Filename: "{app}\carbon-native.exe"; Description: "Launch Carbon Native"; Flags: postinstall nowait skipifsilent

[Code]
function NormalSetup: Boolean;
begin
  Result := ExpandConstant('{param:CARBONTEST|0}') <> '1';
end;

function TestSuffix(Param: String): String;
begin
  if NormalSetup then Result := '' else Result := '.SmokeTest';
end;
