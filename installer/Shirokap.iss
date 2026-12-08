; Script Inno Setup de Shirokap. Lance d'abord build.bat (il crée shirokap.exe à la racine du projet).
#define MyAppName "Shirokap"
#ifndef MyAppVersion
  #define MyAppVersion "0.0.0"
#endif

[Setup]
AppId={{A6B5F0E2-6C57-4C61-9B58-5E0D1B2C7A11}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher=Saishiiro
AppPublisherURL=https://github.com/Saishiiro/Shirokap
VersionInfoVersion={#MyAppVersion}
VersionInfoDescription=Shirokap setup
VersionInfoCompany=Saishiiro
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
OutputDir=..\dist
OutputBaseFilename=Shirokap-Setup-{#MyAppVersion}
Compression=lzma2
SolidCompression=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
UninstallDisplayIcon={app}\shirokap.exe
SetupIconFile=..\assets\logo.ico
WizardStyle=modern
ShowLanguageDialog=auto
CloseApplications=yes

[Languages]
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
french.DesktopIcon=Créer un raccourci sur le Bureau
english.DesktopIcon=Create a desktop shortcut
french.LaunchApp=Lancer Shirokap
english.LaunchApp=Launch Shirokap

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopIcon}"; Flags: unchecked

[Files]
Source: "..\shirokap.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\NOTICE.md"; DestDir: "{app}"; DestName: "NOTICE.txt"; Flags: ignoreversion
Source: "..\assets\fonts\LICENSE-Inter.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\fonts\LICENSE-Lucide.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Shirokap"; Filename: "{app}\shirokap.exe"
Name: "{autodesktop}\Shirokap"; Filename: "{app}\shirokap.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\shirokap.exe"; Description: "{cm:LaunchApp}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; arrête l'appli et retire le lancement automatique avec Windows ; les captures et réglages sont conservés
Filename: "taskkill"; Parameters: "/F /IM shirokap.exe"; Flags: runhidden; RunOnceId: "StopShirokap"
Filename: "reg"; Parameters: "delete HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v Shirokap /f"; Flags: runhidden; RunOnceId: "RemoveAutostart"

[Code]
// Option « En administrateur » de Shirokap : l'appli tourne alors avec les droits administrateur, et une
// tâche planifiée la lance à l'ouverture de session. L'installateur, lui, n'a pas ces droits : pour arrêter
// cette appli ou retirer la tâche, Windows demande une confirmation (seulement si c'est nécessaire).

// Arrête Shirokap ; s'il tourne en administrateur, le refaire avec les droits administrateur.
// Renvoie la commande à lancer en administrateur ('' si rien à faire).
function StopShirokapCmd(): String;
var
  Code: Integer;
begin
  Result := '';
  // 0 : arrêté · 128 : ne tournait pas · autre : refusé (lancé en administrateur)
  if Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM shirokap.exe', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code <> 0) and (Code <> 128) then
    Result := 'taskkill /F /IM shirokap.exe & ';
end;

function AdminTaskExists(): Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{sys}\schtasks.exe'), '/Query /TN Shirokap', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

procedure RunAsAdmin(const Cmd: String);
var
  Code: Integer;
begin
  if Cmd <> '' then
    ShellExec('runas', ExpandConstant('{cmd}'), '/c ' + Cmd + 'exit 0', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

// installation ou mise à jour : Shirokap doit être arrêté pour remplacer shirokap.exe. Sans l'option,
// c'est la fermeture habituelle des applications de l'installateur qui s'en charge.
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if AdminTaskExists() then
    RunAsAdmin(StopShirokapCmd());
  Result := '';
end;

// désinstallation : arrêter Shirokap et retirer la tâche « en administrateur »
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Cmd: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    Cmd := StopShirokapCmd();
    if AdminTaskExists() then
      Cmd := Cmd + 'schtasks /Delete /TN Shirokap /F & ';
    RunAsAdmin(Cmd);
  end;
end;
