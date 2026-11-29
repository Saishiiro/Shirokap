<div align="center">

<img src="assets/logo.png" width="96" alt="Shirokap">

# Shirokap

**A lightweight screenshot tool for Windows, living in the system tray.**
Global hotkeys · animated gallery · annotation editor · 18 themes · command palette · EN / FR / ES / DE / 中文

[![Release](https://img.shields.io/github/v/release/Saishiiro/Shirokap?style=flat-square)](../../releases/latest)
[![GPL-3.0 License](https://img.shields.io/badge/license-GPL--3.0-blue?style=flat-square)](LICENSE)
![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4?style=flat-square)
![Rust](https://img.shields.io/badge/Rust-%23dea584?style=flat-square&logo=rust&logoColor=black)

[English](#english) · [Français](#français)

</div>

## English

A lightweight screenshot tool for Windows, written in Rust. It runs quietly in the notification area (the "tray"), captures with a keyboard shortcut, and offers a gallery, an annotation editor and detailed settings.

### Why Shirokap

- **Light.** The resident process only handles the tray icon and the hotkeys. The gallery opens in its own process and frees its memory when closed; pinned screenshots and the gallery in the background run in Windows' efficiency mode.
- **Everything from the tray.** Capturing, the latest screenshot, folders, everyday settings and hotkeys are all in the tray menu. The gallery is only needed to browse, annotate or fine-tune.
- **Stays on your PC.** No account, no internet connection, no telemetry. Screenshots are plain PNG or JPEG files in a folder you choose, and nothing is captured while a window from your blocklist (password manager, banking…) is active.
- **Careful with your files.** A confirmation is asked before anything goes to the Recycle Bin, and "Undo" in the notification brings the files back.
- **Open and verifiable.** GPL-3.0 source code; releases are built by GitHub from this code and list the SHA-256 of their files; version tags are signed.

### Download

Go to the [**Releases**](../../releases/latest) page and pick one:

- `Shirokap-Setup-x.y.z.exe`: installer (no administrator rights needed, optional launch with Windows);
- `Shirokap-x.y.z-portable.exe` (or `.zip`): portable version, a single file, no installation.

Windows may show a SmartScreen warning because the executable is not signed: click *More info*, then *Run anyway*.

Some browsers or antivirus programs may also warn when downloading an unsigned file from a new project: it is a false positive (Windows Defender finds nothing). The installer, which is a compressed package, is the file most often flagged by a few antivirus engines; the portable version is not. If you are worried, use the portable version. The full source code is in this repository and you can build it yourself with `build.bat`.

To check a download, compare its SHA-256 (PowerShell: `Get-FileHash <file>`) with the one listed in the release notes.

### Features

**Capture**
- Full screen (main screen, screen under the mouse, or all screens), active window, or a region selected with the mouse (on any screen).
- True 4K resolution, with optional resizing (4K, 1440p, 1080p, 720p).
- Region to clipboard (no file), "redo the last region", color picker (copies the color under the cursor).
- Delay before capture, timelapse, blocklist of sensitive windows, automatic cleanup of old screenshots.

**Gallery**
- Modern interface made of floating rounded panels, pill buttons with clear names, and a command bar at the top of every page.
- Grid of rounded thumbnails grouped by day, with search, sorting, folder and favorite filters, multi-selection with a floating action bar, quick access to the folder and drag and drop to import images.
- Viewer with smooth zoom (wheel towards the cursor, drag, double-click, + − 0 1), previous / next buttons, slideshow with adjustable time per image, fullscreen; slider comparison.
- Statistics: totals, last 7 days, folders, an activity calendar with your streaks, and the hours you capture the most.
- Notifications with an "Undo" button after moving to the Recycle Bin, renaming or resetting settings; a confirmation is asked before anything goes to the Recycle Bin.
- Command palette (Ctrl+K): type a few letters to switch tab, theme, folder or sort, or to open a screenshot.
- Smooth animations throughout: thumbnails that lift on hover, screenshots that fly from their thumbnail to the viewer, cascading thumbnails, sliding menus and notifications.
- 18 themes (including Shirokap, in the colors of the logo) with a circular reveal when switching, an accent color per theme ("Auto") or of your choice, Lucide icons, title bar matching the theme. On first launch the theme follows Windows (light or dark).
- Collapsible side menu (Ctrl+B) that shows icons when collapsed.

**Annotation editor**
- Pen, shapes (rectangle, ellipse, line, arrows…), highlighter, blur, text, numbered steps, eraser, from a toolbar where every tool is named.
- Preview faithful to the final result, unlimited undo and redo, zoom (wheel, + − 0 1) and move (middle-click or Space + drag), save as a copy or replace the original.

**Languages**
- English and French, plus Spanish, German and Chinese (unreviewed translations).
- Set from the tray (Settings > Language) or in Settings > System > Language; "Automatic" follows the Windows language (English by default).
- Chinese uses the Windows font (Microsoft YaHei), loaded only when needed.

**Other**
- Screenshot pinned on top of the screen, copy files to the clipboard, export the selection.
- Self-sufficient tray menu: quick tiles (screen, region, gallery, color picker), today's count, a Settings submenu (format, resolution, screen, delay, timelapse, after-capture options, folder, start with Windows, language, menu style) and a Shortcuts submenu to change any hotkey without opening the gallery.
- Launch with Windows, export/import of the configuration.
- Light on resources: pinned screenshots and the gallery in the background run in Windows' efficiency mode (Task Manager leaf) and get full speed back when clicked; the tray process uses power saving (EcoQoS) but keeps normal priority so shortcuts stay instant.

### Default hotkeys

Editable from the tray (Shortcuts submenu) or in Settings > Shortcuts. A combination or a single key (F7, Pause…) both work.

| Action | Hotkey |
|---|---|
| Capture the screen | `F12` |
| Capture a region | `Shift+F12` |
| Capture the active window | `Alt+F12` |
| Redo the last region | `Ctrl+F12` |
| Open the gallery | `Ctrl+Shift+F12` |
| Region to clipboard | `Shift+F11` |
| Color picker | `Alt+F11` |

Tray icon: left click = gallery, middle click = capture, right click = menu (modern style matching the app, or the native Windows menu: choose it in the tray's Settings submenu or in Settings > Appearance).

### Build

Requirements: Windows 10/11, [Rust](https://rustup.rs) and the Visual Studio "Build Tools" (C++ component).

```
build.bat
```

The script builds in release mode and places `shirokap.exe` at the project root. The executable is standalone: it needs no extra DLL. It also replaces the paths of your PC (your user folder, and so your Windows user name) that would otherwise be written into the executable.

Without installing Rust, the GitHub Actions workflow (`.github/workflows/build.yml`) builds the portable exe, the zip and the installer on GitHub's servers, with their SHA-256 (*Actions* tab, then *Artifacts*). Pushing a `vX.Y.Z` tag that matches `Cargo.toml` also creates a draft release with these files.

### Build on Linux (Windows executables)

The app itself only runs on Windows, but you can build the Windows files from Linux. Example on Arch:

```
sudo pacman -S rustup mingw-w64-gcc zip
rustup default stable
rustup target add x86_64-pc-windows-gnu
./build-linux.sh
```

`dist/` then contains `Shirokap-<version>-portable.exe`, `Shirokap-<version>-portable.zip` and `SHA256SUMS.txt`.

For the installer as well, install Wine (`sudo pacman -S wine`), download [Inno Setup 6](https://jrsoftware.org/isdl.php) and install it in Wine once (`wine innosetup-6.x.x.exe`, default options). `./build-linux.sh` then also creates `Shirokap-Setup-<version>.exe`. Use `./build-linux.sh --no-installer` to skip it.

### Customize the logo and the sound

Replace the files in `assets/` (same names), then run `build.bat` again: `logo.png`, `logo.ico`, `beep.wav`. See `assets/README.txt`.

### Installer (optional)

1. Install [Inno Setup 6](https://jrsoftware.org/isinfo.php).
2. Run `build.bat`, then `installer\build-installer.bat`.
3. The installer `Shirokap-Setup-<version>.exe` is created in `dist\`.

### Where is the data?

| Content | Location |
|---|---|
| Screenshots | `Pictures\Shirokap` (editable) |
| Configuration | `%APPDATA%\Shirokap\config\config.toml` |
| Favorites, interface state | `%APPDATA%\Shirokap\config\` |
| Thumbnails (can be deleted) | `%LOCALAPPDATA%\Shirokap\data\thumbs` |
| Log | `%LOCALAPPDATA%\Shirokap\data\logs\shirokap.log` |

### Troubleshooting

Open **Settings > System > Troubleshooting > Open the log**. It contains errors and crashes (capture failed, hotkey already in use, unreadable file…). Attach it when you report a bug.

**A hotkey does nothing while an app running as administrator is in front** (Task Manager, some games or launchers). Windows blocks the keyboard shortcuts of normal apps over administrator windows, for security; every screenshot tool is affected, Microsoft's included. Two workarounds:
- use *Screen in N s* or *Active window in N s* from the tray menu, then click the window before the delay ends;
- for a gaming session, run Shirokap as administrator too (quit it from the tray, right-click the exe > *Run as administrator*). Drag and drop from Explorer into the gallery does not work meanwhile; start it normally afterwards.

**A hotkey does nothing anywhere.** Another program probably uses it (the log then says "hotkey unavailable"): choose another one from the tray (Shortcuts) or in Settings > Shortcuts.

**Portable version:** settings are stored in your user folder (see the table above), not next to the exe.

### Code layout

```
src/
  main.rs        entry point: daemon, gallery, region or pin depending on the arguments
  daemon.rs      tray icon, global hotkeys, captures
  common.rs      configuration, image saving, log
  region.rs      region capture (fullscreen window on the chosen screen)
  pin.rs         screenshot pinned on top
  trayui.rs      modern tray menu (window drawn by the app)
  keydlg.rs      native Windows "Shortcut" window (system-style tray menu)
  editor.rs      annotation editor
  zoom.rs        zoom and move in an image (viewer and editor)
  icons.rs       icons (Lucide font)
  picker.rs      color picker
  i18n.rs        languages: choice, Windows detection, dates, plurals
  i18n_table.rs  translation table (one row per text)
  gallery/
    mod.rs       application state and main loop
    grid.rs      thumbnail grid
    views.rs     viewer, comparison, statistics
    settings.rs  settings page
    ui_kit.rs    themes, palettes and interface components
    palette.rs   command palette (Ctrl+K)
    hotkeys.rs   hotkey recorder
    form.rs      settings rows, switches, fields, buttons
    welcome.rs   welcome screen
    keywin.rs    "Shortcut" window opened from the tray (modern style)
tools/
  build-icons.py rebuilds the icon font (assets/fonts/Lucide-subset.ttf)
```

### Adding an icon

The icon font only holds the Lucide icons listed in `src/icons.rs`. Add a line at the end of that file (next character, icon name from [lucide.dev/icons](https://lucide.dev/icons) as a comment), then rebuild the font with Python 3 and `fonttools`:

```
npm pack lucide-static@1.81.0 && tar xzf lucide-static-1.81.0.tgz
python tools/build-icons.py package
```

### Changelog

See `CHANGELOG.md`.

### Licenses

- Shirokap is free software released under the **GNU General Public License v3.0** (`LICENSE`), © 2026 Saishiiro. You can use, share and modify it freely; any redistributed version, modified or not, must stay under the same license and come with its source code.
- **Inter** font © Rasmus Andersson, SIL Open Font License 1.1 (`assets/fonts/LICENSE-Inter.txt`).
- **Lucide** icons © Lucide Icons and Contributors, ISC license (part derived from Feather, MIT) (`assets/fonts/LICENSE-Lucide.txt`).
- The Rust libraries used (egui, xcap, tray-icon, global-hotkey, image, etc.) have their own licenses, mostly MIT and Apache-2.0.

---

## Français

Outil de capture d'écran léger pour Windows, écrit en Rust. Il tourne discrètement dans la zone de notification
(le « tray »), capture au raccourci clavier, et propose une galerie, un éditeur d'annotations et des réglages détaillés.

### Pourquoi Shirokap

- **Léger.** Le processus résident ne fait que l'icône du tray et les raccourcis. La galerie s'ouvre dans son propre processus et libère sa mémoire à la fermeture ; les captures épinglées et la galerie en arrière-plan passent en mode efficacité de Windows.
- **Tout depuis le tray.** Capturer, la dernière capture, les dossiers, les réglages du quotidien et les raccourcis sont dans le menu du tray. La galerie ne sert qu'à parcourir, annoter ou peaufiner.
- **Reste sur ton PC.** Pas de compte, pas de connexion à Internet, pas de télémétrie. Les captures sont de simples fichiers PNG ou JPEG dans le dossier de ton choix, et rien n'est capturé tant qu'une fenêtre de ta liste noire (gestionnaire de mots de passe, banque…) est active.
- **Prudent avec tes fichiers.** Une confirmation est demandée avant toute mise à la corbeille, et « Annuler » dans la notification fait revenir les fichiers.
- **Ouvert et vérifiable.** Code source sous GPL-3.0 ; les releases sont compilées par GitHub à partir de ce code et donnent le SHA-256 de leurs fichiers ; les tags de version sont signés.

### Télécharger

Va sur la page [**Releases**](../../releases/latest) et choisis :

- `Shirokap-Setup-x.y.z.exe` : installateur (sans droits administrateur, lancement automatique avec Windows en option) ;
- `Shirokap-x.y.z-portable.exe` (ou `.zip`) : version portable, un seul fichier, aucune installation.

Windows peut afficher un avertissement SmartScreen car l'exécutable n'est pas signé : clique sur *Informations complémentaires* puis *Exécuter quand même*.

Certains navigateurs ou antivirus peuvent aussi signaler le téléchargement d'un fichier non signé issu d'un nouveau projet : c'est un faux positif (Windows Defender ne trouve rien). L'installateur, qui est un paquet compressé, est le fichier le plus souvent signalé par quelques antivirus ; la version portable ne l'est pas. Si tu as un doute, utilise la version portable. Tout le code source est dans ce dépôt et tu peux le compiler toi-même avec `build.bat`.

Pour vérifier un téléchargement, compare son SHA-256 (PowerShell : `Get-FileHash <fichier>`) avec celui indiqué dans les notes de la release.

### Fonctionnalités

**Capture**
- Plein écran (écran principal, écran sous la souris ou tous les écrans), fenêtre active, zone à la souris (sur n'importe quel écran).
- Vraie résolution 4K, avec option de redimensionnement (4K, 1440p, 1080p, 720p).
- Zone vers le presse-papiers (sans fichier), « refaire la dernière zone », pipette (copie la couleur sous le curseur).
- Délai avant capture, timelapse, liste noire de fenêtres sensibles, rangement automatique des vieilles captures.

**Galerie**
- Interface moderne en panneaux arrondis flottants, boutons en pilule avec des noms clairs, et barre de commandes en haut de chaque page.
- Grille de miniatures arrondies, regroupées par jour, avec recherche, tri, filtres par dossier et favoris, sélection multiple avec une barre d'actions flottante, accès direct au dossier et glisser-déposer pour importer des images.
- Visionneuse avec zoom fluide (molette vers le curseur, glisser, double-clic, + − 0 1), boutons précédente / suivante, diaporama à durée réglable, plein écran ; comparateur à curseur.
- Statistiques : totaux, 7 derniers jours, dossiers, calendrier d'activité avec tes séries, et les heures où tu captures le plus.
- Notifications avec un bouton « Annuler » après une mise à la corbeille, un renommage ou une réinitialisation des réglages ; une confirmation est demandée avant toute mise à la corbeille.
- Palette de commandes (Ctrl+K) : quelques lettres pour changer d'onglet, de thème, de dossier ou de tri, ou pour ouvrir une capture.
- Des animations partout : miniatures qui se soulèvent au survol, captures qui volent de leur miniature à la visionneuse, apparition en cascade, menus et notifications qui glissent.
- 18 thèmes (dont Shirokap, aux couleurs du logo) avec un cercle qui révèle le nouveau thème, une couleur d'accent par thème (« Auto ») ou au choix, icônes Lucide, barre de titre assortie au thème. Au premier lancement, le thème suit Windows (clair ou sombre).
- Menu latéral réductible (Ctrl+B), avec des icônes une fois réduit.

**Éditeur d'annotations**
- Stylo, formes (rectangle, ellipse, ligne, flèches…), surligneur, flou, texte, étapes numérotées, gomme, dans une barre d'outils où chaque outil porte son nom.
- Aperçu fidèle au résultat final, annulation et rétablissement illimités, zoom (molette, + − 0 1) et déplacement (clic molette ou Espace + glisser), enregistrement en copie ou remplacement de l'original.

**Langues**
- Français et anglais, plus espagnol, allemand et chinois (traductions non vérifiées).
- Réglage depuis le tray (Réglages > Langue) ou dans Paramètres > Système > Langue ; « Automatique » suit la langue de Windows (anglais par défaut).
- Le chinois utilise la police de Windows (Microsoft YaHei), chargée seulement quand elle est nécessaire.

**Autres**
- Capture épinglée au premier plan de l'écran, copie des fichiers dans le presse-papiers, export de la sélection.
- Menu du tray autonome : tuiles rapides (écran, zone, galerie, pipette), nombre de captures du jour, sous-menu Réglages (format, résolution, écran, délai, timelapse, options après une capture, dossier, lancement avec Windows, langue, style du menu) et sous-menu Raccourcis pour changer n'importe quel raccourci sans ouvrir la galerie.
- Lancement automatique avec Windows, export/import de la configuration.
- Léger : les captures épinglées et la galerie en arrière-plan passent en mode efficacité de Windows (la feuille du gestionnaire des tâches) et retrouvent leur vitesse au clic ; le processus du tray économise l'énergie (EcoQoS) mais garde sa priorité normale pour que les raccourcis restent instantanés.

### Raccourcis par défaut

Modifiables depuis le tray (sous-menu Raccourcis) ou dans Paramètres > Raccourcis. Une combinaison ou une touche seule (F7, Pause…) conviennent.

| Action | Raccourci |
|---|---|
| Capturer l'écran | `F12` |
| Capturer une zone | `Shift+F12` |
| Capturer la fenêtre active | `Alt+F12` |
| Refaire la dernière zone | `Ctrl+F12` |
| Ouvrir la galerie | `Ctrl+Shift+F12` |
| Zone vers le presse-papiers | `Shift+F11` |
| Pipette (couleur) | `Alt+F11` |

Icône du tray : clic gauche = galerie, clic molette = capture, clic droit = menu (style moderne aux couleurs de l'appli, ou menu natif de Windows : à choisir dans le sous-menu Réglages du tray ou dans Paramètres > Apparence).

### Compiler

Prérequis : Windows 10/11, [Rust](https://rustup.rs) et les « Build Tools » de Visual Studio (composant C++).

```
build.bat
```

Le script compile en mode release et dépose `shirokap.exe` à la racine du projet. L'exécutable est autonome :
il n'a besoin d'aucune DLL supplémentaire. Il remplace aussi les chemins de ton PC (ton dossier utilisateur, et donc ton nom de session Windows) qui
seraient sinon écrits dans l'exécutable.

Sans installer Rust, le workflow GitHub Actions (`.github/workflows/build.yml`) compile l'exe portable, le zip et l'installateur
sur les serveurs de GitHub, avec leurs SHA-256 (onglet *Actions*, puis *Artifacts*). Envoyer un tag `vX.Y.Z` qui correspond à `Cargo.toml`
crée aussi un brouillon de release avec ces fichiers.

### Compiler sous Linux (exécutables Windows)

L'appli ne fonctionne que sous Windows, mais tu peux construire les fichiers Windows depuis Linux. Exemple sous Arch :

```
sudo pacman -S rustup mingw-w64-gcc zip
rustup default stable
rustup target add x86_64-pc-windows-gnu
./build-linux.sh
```

`dist/` contient alors `Shirokap-<version>-portable.exe`, `Shirokap-<version>-portable.zip` et `SHA256SUMS.txt`.

Pour avoir aussi l'installateur, installe Wine (`sudo pacman -S wine`), télécharge [Inno Setup 6](https://jrsoftware.org/isdl.php) et installe-le une fois dans Wine (`wine innosetup-6.x.x.exe`, options par défaut). `./build-linux.sh` crée alors aussi `Shirokap-Setup-<version>.exe`. Utilise `./build-linux.sh --no-installer` pour t'en passer.

### Personnaliser le logo et le son

Remplace les fichiers de `assets/` (mêmes noms), puis relance `build.bat` : `logo.png`, `logo.ico`, `beep.wav`.
Voir `assets/README.txt`.

### Installateur (optionnel)

1. Installe [Inno Setup 6](https://jrsoftware.org/isinfo.php).
2. Lance `build.bat`, puis `installer\build-installer.bat`.
3. L'installateur `Shirokap-Setup-<version>.exe` est créé dans `dist\`.

### Où sont les données ?

| Contenu | Emplacement |
|---|---|
| Captures | `Images\Shirokap` (modifiable) |
| Configuration | `%APPDATA%\Shirokap\config\config.toml` |
| Favoris, état de l'interface | `%APPDATA%\Shirokap\config\` |
| Miniatures (supprimables) | `%LOCALAPPDATA%\Shirokap\data\thumbs` |
| Journal | `%LOCALAPPDATA%\Shirokap\data\logs\shirokap.log` |

### En cas de problème

Ouvre **Paramètres > Système > Dépannage > Ouvrir le journal**. Il contient les erreurs et les plantages
(capture impossible, raccourci déjà utilisé, fichier illisible…). Joins-le quand tu signales un bug.

**Un raccourci ne fait rien quand une appli lancée en administrateur est au premier plan** (gestionnaire des tâches, certains jeux ou launchers). Windows bloque les raccourcis des applis normales au-dessus des fenêtres administrateur, par sécurité ; tous les outils de capture sont concernés, celui de Microsoft compris. Deux solutions :
- utiliser *Écran dans N s* ou *Fenêtre active dans N s* depuis le menu du tray, puis cliquer sur la fenêtre avant la fin du délai ;
- pour une session de jeu, lancer Shirokap lui aussi en administrateur (le quitter depuis le tray, clic droit sur l'exe > *Exécuter en tant qu'administrateur*). Le glisser-déposer depuis l'Explorateur vers la galerie ne marche pas pendant ce temps ; relance-le normalement ensuite.

**Un raccourci ne fait rien nulle part.** Un autre programme l'utilise sûrement (le journal indique alors « hotkey unavailable ») : choisis-en un autre depuis le tray (Raccourcis) ou dans Paramètres > Raccourcis.

**Version portable :** les réglages sont rangés dans ton dossier utilisateur (voir le tableau ci-dessus), pas à côté de l'exe.

### Organisation du code

```
src/
  main.rs        point d'entrée : démon, galerie, zone ou épingle selon les arguments
  daemon.rs      icône du tray, raccourcis globaux, captures
  common.rs      configuration, enregistrement des images, journal
  region.rs      capture de zone (fenêtre plein écran sur l'écran choisi)
  pin.rs         capture épinglée au premier plan
  trayui.rs      menu moderne de l'icône du tray (fenêtre dessinée par l'appli)
  keydlg.rs      fenêtre Windows « Raccourci » (menu du tray en style système)
  editor.rs      éditeur d'annotations
  zoom.rs        zoom et déplacement dans une image (visionneuse et éditeur)
  icons.rs       icônes (police Lucide)
  picker.rs      sélecteur de couleur
  i18n.rs        langues : choix, détection de Windows, dates, pluriels
  i18n_table.rs  tableau des traductions (une ligne par texte)
  gallery/
    mod.rs       état de l'application et boucle principale
    grid.rs      grille de miniatures
    views.rs     visionneuse, comparateur, statistiques
    settings.rs  page des paramètres
    ui_kit.rs    thèmes, palettes et composants d'interface
    palette.rs   palette de commandes (Ctrl+K)
    hotkeys.rs   enregistreur de raccourci
    form.rs      lignes des paramètres, interrupteurs, champs, boutons
    welcome.rs   écran d'accueil
    keywin.rs    fenêtre « Raccourci » ouverte depuis le tray (style moderne)
tools/
  build-icons.py reconstruit la police d'icônes (assets/fonts/Lucide-subset.ttf)
```

### Ajouter une icône

La police d'icônes ne contient que les icônes Lucide listées dans `src/icons.rs`. Ajoute une ligne à la fin de ce fichier (caractère suivant, nom de l'icône pris sur [lucide.dev/icons](https://lucide.dev/icons) en commentaire), puis reconstruis la police avec Python 3 et `fonttools` :

```
npm pack lucide-static@1.81.0 && tar xzf lucide-static-1.81.0.tgz
python tools/build-icons.py package
```

### Historique

Voir `CHANGELOG.md`.

### Licences

- Shirokap est un logiciel libre publié sous licence **GNU General Public License v3.0** (`LICENSE`), © 2026 Saishiiro. Tu peux l'utiliser, le partager et le modifier librement ; toute version redistribuée, modifiée ou non, doit rester sous la même licence et être fournie avec son code source.
- Police **Inter** © Rasmus Andersson, licence SIL Open Font License 1.1 (`assets/fonts/LICENSE-Inter.txt`).
- Icônes **Lucide** © Lucide Icons and Contributors, licence ISC (en partie issues de Feather, MIT) (`assets/fonts/LICENSE-Lucide.txt`).
- Les bibliothèques Rust utilisées (egui, xcap, tray-icon, global-hotkey, image, etc.) ont leurs propres licences,
  principalement MIT et Apache-2.0.
