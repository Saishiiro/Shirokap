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
french.ConfirmRemove=Désinstaller Shirokap ? Tes réglages et tes captures sont gardés.
english.ConfirmRemove=Uninstall Shirokap? Your settings and captures are kept.
french.Removed=Shirokap a été désinstallé.
english.Removed=Shirokap has been uninstalled.
french.SomeLeft=Certains fichiers étaient encore utilisés et n'ont pas pu être supprimés. Tu peux les supprimer après un redémarrage, dans ces dossiers :%n%n%1
english.SomeLeft=Some files were still in use and could not be deleted. You can delete them after a restart, in these folders:%n%n%1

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
; arrête l'appli et retire le lancement automatique avec Windows. Les captures sont toujours gardées ; les
; réglages, les miniatures et le moteur vidéo aussi, sauf ceux cochés dans la fenêtre de Shirokap (voir [Code])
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

// Le bouton « Désinstaller » de Windows ouvre la fenêtre de Shirokap au lieu de la question d'Inno Setup :
// on ajoute /SILENT (pas de question) et /MENU (notre repère) à la commande que Windows garde.
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    RegWriteStringValue(HKA, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{A6B5F0E2-6C57-4C61-9B58-5E0D1B2C7A11}_is1', 'UninstallString',
      '"' + ExpandConstant('{uninstallexe}') + '" /SILENT /MENU');
end;

const
  IN_FRONT = $50000; // MB_SETFOREGROUND + MB_TOPMOST : devant les Paramètres de Windows, d'où l'on vient

var
  CleanMask: Integer; // ce qui a été coché dans la fenêtre de Shirokap (0 : rien)
  CleanCode: Integer; // 0 : tout a été supprimé

function FromWindows(): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/MENU') = 0 then
      Result := True;
end;

// Avant de désinstaller : la fenêtre de Shirokap, qui répond par son code de sortie (src/uninstall.rs) :
// 2 : annulé · 64 + ce qui est coché : on y va · autre : elle n'a pas pu s'ouvrir, question simple.
function InitializeUninstall(): Boolean;
var
  Code: Integer;
begin
  Result := True;
  // lancé en silence par un autre programme (winget…) : rien à demander, tout est gardé
  if UninstallSilent() and not FromWindows() then
    Exit;
  if Exec(ExpandConstant('{app}\shirokap.exe'), '--uninstall', '', SW_SHOW, ewWaitUntilTerminated, Code) then
  begin
    if Code = 2 then
    begin
      Result := False;
      Exit;
    end;
    if (Code >= 64) and (Code <= 71) then
    begin
      CleanMask := Code - 64;
      Exit;
    end;
  end;
  if FromWindows() then
    Result := MsgBox(CustomMessage('ConfirmRemove'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2 or IN_FRONT) = IDYES;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Cmd: String;
begin
  // arrêter Shirokap, retirer la tâche « en administrateur », puis supprimer ce qui a été coché (tant que
  // shirokap.exe est encore là : c'est lui qui le fait)
  if CurUninstallStep = usUninstall then
  begin
    Cmd := StopShirokapCmd();
    if AdminTaskExists() then
      Cmd := Cmd + 'schtasks /Delete /TN Shirokap /F & ';
    RunAsAdmin(Cmd);
    if CleanMask > 0 then
      if not Exec(ExpandConstant('{app}\shirokap.exe'), '--uninstall-clean ' + IntToStr(CleanMask), '', SW_HIDE, ewWaitUntilTerminated, CleanCode) then
        CleanCode := 1;
  end;
  if (CurUninstallStep = usDone) and FromWindows() then
  begin
    if CleanCode = 0 then
      MsgBox(CustomMessage('Removed'), mbInformation, MB_OK or IN_FRONT)
    else
      MsgBox(CustomMessage('Removed') + #13#10#13#10 + FmtMessage(CustomMessage('SomeLeft'), ['%APPDATA%\Shirokap' + #13#10 + '%LOCALAPPDATA%\Shirokap']), mbInformation, MB_OK or IN_FRONT);
  end;
end;
