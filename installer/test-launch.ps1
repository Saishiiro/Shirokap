# Option « Ouvrir la fenêtre au lancement », pour de vrai, sur la machine de build (jamais sur la tienne : il
# écrit dans le profil et la clé « Run »). Lancé à la main, la fenêtre s'ouvre ; lancé par Windows, jamais.
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Seulement sur la machine de build : ce test écrit dans le profil.' }
function Check($ok, $what) { if ($ok) { "ok : $what" } else { throw "raté : $what" } }

$Exe = (Resolve-Path $Exe).Path
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$cfg = "$env:APPDATA\Shirokap\config"
$log = "$env:LOCALAPPDATA\Shirokap\data\logs\shirokap.log"

# Lance Shirokap avec ce réglage : le tray est-il prêt, et a-t-il ouvert la fenêtre ? D'après le journal : sans
# carte graphique, la fenêtre se referme aussitôt sur cette machine.
function Launch($open, $arg) {
    New-Item -ItemType Directory -Force $cfg | Out-Null
    Set-Content "$cfg\config.toml" "open_at_launch = $open"
    Remove-Item $log -ErrorAction SilentlyContinue
    if ($arg) { Start-Process $Exe -ArgumentList $arg } else { Start-Process $Exe }
    $ready = $false; $window = $false; $after = 0
    for ($i = 0; $i -lt 100 -and $after -lt 12; $i++) {
        Start-Sleep -Milliseconds 200
        if (-not (Test-Path $log)) { continue }
        if (Select-String -Quiet 'opening the window too' $log) { $window = $true }
        if (Select-String -Quiet 'could not start' $log) { throw 'la fenêtre n''a pas pu être lancée' }
        if (Select-String -Quiet 'daemon ready' $log) { $ready = $true; $after++ }
    }
    # en cas d'échec, de quoi comprendre
    "  tray prêt : $ready · fenêtre : $window" | Out-Host
    if (Test-Path $log) { Get-Content $log | Out-Host }
    Get-Process shirokap -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Milliseconds 500
    @{ ready = $ready; window = $window }
}

$r = Launch 'true' ''
Check ($r.ready -and $r.window) 'option activée, lancé à la main : la fenêtre s''ouvre'
$r = Launch 'true' '--with-windows'
Check ($r.ready -and -not $r.window) 'option activée, lancé par Windows : le tray seulement'
$r = Launch 'false' ''
Check ($r.ready -and -not $r.window) 'option coupée : le tray seulement'

# la clé « Run » d'une version précédente (sans argument) est complétée au premier lancement
if (-not (Test-Path $run)) { New-Item $run | Out-Null }
Set-ItemProperty $run Shirokap "`"$Exe`""
Launch 'false' '' | Out-Null
Check ((Get-ItemProperty $run).Shirokap -eq "`"$Exe`" --with-windows") 'la clé « Run » dit que c''est Windows qui lance'
Remove-ItemProperty $run Shirokap
Remove-Item -Recurse -Force "$env:APPDATA\Shirokap", "$env:LOCALAPPDATA\Shirokap"
