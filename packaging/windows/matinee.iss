; Inno Setup script for the Matinee Windows installer.
; Built by .github/workflows/release.yml:
;   iscc /DAppVersion=0.1.0 /DSourceDir=<windeployqt folder> /DOutputDir=<out> matinee.iss

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\dist\Matinee"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

[Setup]
AppId={{4A91F3C2-7B5E-4E89-9D14-6C2A8F0E3B51}
AppName=Matinee
AppVersion={#AppVersion}
AppVerName=Matinee {#AppVersion}
AppPublisher=Ben Booth
AppPublisherURL=https://github.com/benwbooth/matinee
AppSupportURL=https://github.com/benwbooth/matinee/issues
DefaultDirName={autopf}\Matinee
DefaultGroupName=Matinee
DisableProgramGroupPage=yes
; Per-user install by default (no admin prompt); user may opt into all users.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=Matinee-{#AppVersion}-windows-x64-setup
SetupIconFile=..\icons\matinee.ico
UninstallDisplayIcon={app}\matinee.ico
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Matinee"; Filename: "{app}\matinee-desktop.exe"; IconFilename: "{app}\matinee.ico"
Name: "{autodesktop}\Matinee"; Filename: "{app}\matinee-desktop.exe"; IconFilename: "{app}\matinee.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\matinee-desktop.exe"; Description: "{cm:LaunchProgram,Matinee}"; Flags: nowait postinstall skipifsilent
