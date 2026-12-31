; The installer of the Windows test build. build.ps1 fills in the values:
;   Name   the product name
;   Build  the number of the test build
;   Files  the folder with everything to install
;   Output the folder for the finished installer

[Setup]
; Never change AppId: it is how a new build finds and replaces an older one,
; also after the product gets another name.
AppId={{0B7C1E52-6B0F-4C58-9C2D-3C1B8B7E5A41}
AppName={#Name} Test
AppVersion=build {#Build}
AppVerName={#Name} test build {#Build}
AppPublisher=The {#Name} contributors
AppPublisherURL=https://github.com/melodia-net/desktop-app
VersionInfoVersion=0.0.{#Build}.0
; For one person, without asking for an administrator.
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#Name} Test
DisableDirPage=yes
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern
ShowLanguageDialog=no
Compression=lzma2
SolidCompression=yes
UninstallDisplayName={#Name} Test
OutputDir={#Output}
OutputBaseFilename={#Name}-Test-Setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[Messages]
en.ReadyLabel1=This is a test build, for trying {#Name} out. It is unfinished, so don't use it for real work yet.
en.ReadyLabel2b=Click Install to continue.
fr.ReadyLabel1=Ceci est une version de test, pour essayer {#Name}. Elle n'est pas terminée : ne l'utilisez pas encore pour de vrais travaux.
fr.ReadyLabel2b=Cliquez sur Installer pour continuer.

[InstallDelete]
; Texts of libraries that an older build had and this one no longer has.
Type: filesandordirs; Name: "{app}\licences"

[Files]
Source: "{#Files}\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Icons]
Name: "{autoprograms}\{#Name} Test"; Filename: "{app}\melodia.exe"
Name: "{autodesktop}\{#Name} Test"; Filename: "{app}\melodia.exe"

[Run]
Filename: "{app}\melodia.exe"; Description: "{cm:LaunchProgram,{#Name} Test}"; Flags: nowait postinstall skipifsilent
