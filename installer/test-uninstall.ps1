# Installe puis désinstalle Shirokap pour de vrai, sur la machine de build (jamais sur la tienne : il crée un
# faux profil). Vérifie que rien d'autre que ce qui est demandé n'est supprimé.
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Seulement sur la machine de build : ce test écrit dans le profil.' }
function Check($ok, $what) { if ($ok) { "ok : $what" } else { throw "raté : $what" } }
function Run($exe, $arg) { (Start-Process $exe -ArgumentList $arg -Wait -PassThru).ExitCode }

$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{A6B5F0E2-6C57-4C61-9B58-5E0D1B2C7A11}_is1'
$cfg = "$env:APPDATA\Shirokap\config"
$data = "$env:LOCALAPPDATA\Shirokap\data"

Check ((Run $Setup '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART') -eq 0) 'installation'
$k = Get-ItemProperty $key
$exe = Join-Path $k.InstallLocation 'shirokap.exe'
Check (Test-Path $exe) 'le programme est là'
Check ($k.UninstallString -like '*unins*.exe" /SILENT /MENU') 'le bouton « Désinstaller » ouvre la fenêtre de Shirokap'
Check ($k.QuietUninstallString -notlike '*/MENU*') 'la désinstallation silencieuse ne demande rien'

# un faux profil
New-Item -ItemType Directory -Force $cfg, "$data\thumbs", "$data\obs-1.2.3\bin" | Out-Null
foreach ($f in "$cfg\config.toml", "$cfg\notes.txt", "$data\thumbs\a.jpg", "$data\obs-1.2.3\bin\obs.dll") { Set-Content $f '# test' }

Check ((Run $exe '--uninstall-clean 0') -eq 0) 'rien de coché'
Check ((Test-Path "$cfg\config.toml") -and (Test-Path "$data\thumbs\a.jpg") -and (Test-Path "$data\obs-1.2.3")) '  … rien de supprimé'
Check ((Run $exe '--uninstall-clean 2') -eq 0) 'miniatures et journaux'
Check (-not (Test-Path "$data\thumbs") -and (Test-Path "$cfg\config.toml") -and (Test-Path "$data\obs-1.2.3")) '  … eux seulement'

$u = [regex]::Match($k.QuietUninstallString, '^"([^"]+)"\s*(.*)$')
Run $u.Groups[1].Value $u.Groups[2].Value | Out-Null
for ($i = 0; $i -lt 60 -and ((Test-Path $exe) -or (Test-Path $key)); $i++) { Start-Sleep -Milliseconds 500 }
Check (-not (Test-Path $exe) -and -not (Test-Path $key)) 'désinstallation silencieuse'
Check ((Test-Path "$cfg\config.toml") -and (Test-Path "$data\obs-1.2.3")) '  … réglages et moteur vidéo gardés'
Remove-Item -Recurse -Force "$env:APPDATA\Shirokap", "$env:LOCALAPPDATA\Shirokap"
