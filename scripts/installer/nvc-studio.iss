; The Windows installer, built with Inno Setup by build-installer.sh, which
; passes AppVersion, OsvvmVersion, UvvmVersion, StageDir (the files to
; install) and OutputDir.

#define AppName "NVC Studio"

[Setup]
; Windows recognises an existing installation by this. Never change it.
AppId={{6B0E2B51-6C1C-4B0B-9C55-2B7C5B0B7E31}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppName}
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; Installs for the current user without needing an administrator; the user
; can choose "for all users" instead.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=nvc-studio.ico
UninstallDisplayIcon={app}\nvc-studio.ico
OutputDir={#OutputDir}
OutputBaseFilename=NVC-Studio-{#AppVersion}-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Types]
Name: "full"; Description: "Everything (recommended)"
Name: "minimal"; Description: "Without verification libraries"
Name: "custom"; Description: "Choose"; Flags: iscustom

[Components]
Name: "main"; Description: "NVC Studio and the nvc VHDL simulator"; Types: full minimal custom; Flags: fixed
Name: "osvvm"; Description: "OSVVM verification library ({#OsvvmVersion})"; Types: full custom
Name: "uvvm"; Description: "UVVM verification library ({#UvvmVersion})"; Types: full custom

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

; Updating: remove the old copies first, so nothing from an older nvc or a
; library that is no longer ticked stays behind. The app never puts the
; user's own files in these folders (its own installs go to ~/.nvc/lib).
[InstallDelete]
Type: filesandordirs; Name: "{app}\nvc"
Type: filesandordirs; Name: "{app}\libraries"
Type: filesandordirs; Name: "{app}\tcllib"

[Files]
Source: "{#StageDir}\main\*"; DestDir: "{app}"; Components: main; Flags: recursesubdirs createallsubdirs ignoreversion
; OSVVM's scripts leave an empty library called DEFAULTLIB behind.
Source: "{#StageDir}\osvvm\*"; DestDir: "{app}\libraries"; Excludes: "DEFAULTLIB.*"; Components: osvvm; Flags: recursesubdirs ignoreversion
Source: "{#StageDir}\uvvm\*"; DestDir: "{app}\libraries"; Components: uvvm; Flags: recursesubdirs ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\nvc-studio.exe"; IconFilename: "{app}\nvc-studio.ico"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\nvc-studio.exe"; IconFilename: "{app}\nvc-studio.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\nvc-studio.exe"; Description: "Start NVC Studio"; Flags: nowait postinstall skipifsilent
