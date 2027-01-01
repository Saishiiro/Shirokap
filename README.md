<div align="center">

<img src="assets/logo.png" width="96" alt="Shirokap">

# Shirokap

**A lightweight screenshot tool for Windows, living in the system tray.**
Global hotkeys · animated gallery · annotation, GIF and video editors · 18 themes · command palette · EN / FR / ES / DE / 中文

[![Release](https://img.shields.io/github/v/release/Saishiiro/Shirokap?style=flat-square)](../../releases/latest)
[![Contributing](https://img.shields.io/badge/contributing-guide-2ea44f?style=flat-square)](CONTRIBUTING.md)
[![GPL-3.0 License](https://img.shields.io/badge/license-GPL--3.0-blue?style=flat-square)](LICENSE)
[![Notice: additional terms](https://img.shields.io/badge/notice-additional%20terms-blue?style=flat-square)](NOTICE.md)
[![Changelog](https://img.shields.io/badge/changelog-all%20versions-7c3aed?style=flat-square)](CHANGELOG.md)
![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4?style=flat-square)
![Rust](https://img.shields.io/badge/Rust-%23dea584?style=flat-square&logo=rust&logoColor=black)

[English](#english) · [Français](#français)

</div>

## English

A lightweight screenshot tool for Windows, written in Rust. It runs quietly in the notification area (the "tray"), captures with a keyboard shortcut, and offers a gallery, editors for images, GIFs and videos, and detailed settings.

### Why Shirokap

- **Light.** The resident process only handles the tray icon and the hotkeys. The gallery opens in its own process and frees its memory when closed; pinned screenshots and the gallery in the background run in Windows' efficiency mode. Elements drawn by Shirokap itself use more resources than native Windows ones: for the lightest setup, choose the native tray menu (tray > Settings > Menu > System, or Settings > Appearance > Menu style). Windows then draws the menu and the *Shortcut* window opened from it; in modern style, each of them briefly starts a small window of its own (a few dozen MB while it is open, freed when it closes).
- **Everything from the tray.** Capture, the latest screenshot, folders, everyday settings and hotkeys: it is all in the tray menu. The gallery is only needed to browse, annotate or fine-tune.
- **Stays on your PC.** No account, no telemetry. Shirokap only goes online to download the video engine, if you turn video on. Captures are plain PNG, JPEG, GIF or MP4 files in a folder you choose, and no screenshot is taken while a window from your blocklist (password manager, banking…) is active; in videos and clips, a second list hides the picture (and the sound, if you like) for as long as such a window is active (limits: see [Troubleshooting](#troubleshooting)).
- **Careful with your files.** Shirokap asks for confirmation before anything goes to the Recycle Bin, and "Undo" in the notification brings the files back.
- **Open and verifiable.** GPL-3.0 source code; releases are built by GitHub from this code and list the SHA-256 of their files; version tags are signed.

### Download

Go to the [**Releases**](../../releases/latest) page and pick one:

- `Shirokap-Setup-x.y.z.exe`: installer (no administrator rights needed, optional launch with Windows);
- `Shirokap-x.y.z-portable.exe` (or `.zip`): portable version, a single file, no installation.

Windows may show a SmartScreen warning because the executable is not signed: click *More info*, then *Run anyway*.

Some browsers or antivirus programs may also warn when downloading an unsigned file from a new project: it is a false positive (Windows Defender finds nothing). The installer, which is a compressed package, is the file most often flagged by a few antivirus engines; the portable version is not. If you are worried, use the portable version. The full source code is in this repository and you can build it yourself (see [CONTRIBUTING.md](CONTRIBUTING.md)).

To check a download, compare its SHA-256 (PowerShell: `Get-FileHash <file>`) with the one listed in the release notes.

### Features

- **Capture**: full screen (main screen, screen under the mouse or all screens), active window or region (with a pixel magnifier), in true 4K or resized (1440p, 1080p, 720p), with or without the mouse pointer. File names and subfolders of your choice (window, program, date, month…). Region to clipboard, text from a region (OCR, offline), region to animated GIF (up to 60 s, 10 to 25 frames per second, with or without the mouse pointer, pause, optional countdown), redo the last region, color picker, delay, timelapse, blocklist of sensitive windows, automatic cleanup of old files (captures, GIFs, videos and clips).
- **Video** (optional): a replay buffer that keeps the last seconds of the screen in memory (never on disk) and saves them as a clip with a hotkey, and screen recording, with the OBS Studio engine (downloaded only when you turn video on). PC sound (or only the game's) and microphone with noise reduction, separate tracks as an option. Presets or custom settings, graphics card encoding, optional game capture, normal colors on an HDR screen, countdown and automatic stop for recordings, clip or video copied right away (ready to paste into a message), discreet notification and floating preview, dot on the tray icon, on / off from the tray.
- **Tray menu**: quick tiles (screen, region, OCR, GIF; record and clip once video is on), today's count, the latest screenshot, folders, and *Settings* and *Shortcuts* submenus for the everyday settings and every hotkey, without opening the gallery. Modern style matching the app, or the native Windows menu.
- **Gallery**: tabs All / Captures / GIF / Videos / Clips, each type in its own folder, thumbnails grouped by day with search, sorting, folder and favorite filters, multi-selection. Import of images, GIFs, videos and clips, with a button or by drag and drop (PNG, JPEG, WebP, BMP, GIF, MP4, MOV). Viewer with smooth zoom, slideshow and a fullscreen button, videos with sound (volume, choice of audio track), animated GIFs, playback speed and 5 s back / forward for both, slider comparison, statistics (activity calendar, active hours, folders). Command palette (Ctrl+K) with your last commands and every setting; the mouse's thumb buttons go back and forward.
- **Annotation editor**: pen, shapes, arrows, highlighter, blur, text, numbered steps, eraser, crop; unlimited undo, zoom, save as a copy or replace the original.
- **GIF and video editor**: trim and cut on a timeline with thumbnails, crop (free, 16:9, 9:16, 1:1, 4:3), resize, speed from ×0.25 to ×4, annotations shown on the part you choose (text, arrows, shapes, blur…, with a fade on videos), undo. For videos and clips: the volume of each audio track in the saved file (0 to 200%, or off), export in H.264, HEVC or AV1 by the graphics card when it can, sound copied without loss when it is not changed; the picture on screen kept as a screenshot, or a part exported as a GIF. Save as a copy or replace the original; the editor stays open.
- **Interface**: 18 themes (the first launch follows Windows, light or dark) with an accent color of your choice, smooth animations (can be turned off), a *Quick settings* page with the settings changed most often, notifications with *Undo*, confirmation before the Recycle Bin.
- **Also**: optional floating preview after a capture (copy, annotate, pin, delete), screenshots pinned on top of the screen (resizable by their edges, the wheel or + / −, adjustable opacity, animated GIFs), launch with Windows (optionally as administrator), window opened when you launch the app yourself (optional), export/import of the configuration.
- **Languages**: English and French, plus Spanish, German and Chinese (unreviewed translations). *Automatic* follows the Windows language.

### Default hotkeys

Editable from the tray (Shortcuts submenu) or in Settings > Shortcuts. Both combinations and single keys (F7, Pause…) work.

| Action | Hotkey |
|---|---|
| Capture the screen | `F12` |
| Capture a region | `Shift+F12` |
| Capture the active window | `Alt+F12` |
| Redo the last region | `Ctrl+F12` |
| Open the gallery | `Ctrl+Shift+F12` |
| Region to clipboard | `Shift+F11` |
| Color picker | `Alt+F11` |
| Region → text (OCR) | `Ctrl+F11` |
| Region → GIF (press again to stop) | `Ctrl+Shift+F11` |
| Video: save a clip of the last seconds | `Alt+F10` |
| Video: start / stop recording | `Ctrl+F10` |

The two video hotkeys only work once video is turned on (Settings > Video).

Tray icon: left click = gallery, middle click = capture, right click = menu (modern style matching the app, or the native Windows menu: choose it in the tray's Settings submenu or in Settings > Appearance).

### Where is the data?

| Content | Location |
|---|---|
| Captures, GIFs, videos, clips | `Pictures\Shirokap` (editable), in `Captures`, `GIF`, `Videos` and `Clips` |
| Configuration | `%APPDATA%\Shirokap\config\config.toml` |
| Favorites, interface state | `%APPDATA%\Shirokap\config\` |
| Thumbnails (can be deleted) | `%LOCALAPPDATA%\Shirokap\data\thumbs` |
| Log | `%LOCALAPPDATA%\Shirokap\data\logs\shirokap.log` |
| Video engine (once video is on) | `%LOCALAPPDATA%\Shirokap\data\obs-…` |

**Uninstalling:** the *Uninstall* button of Windows (or *Settings > System*) opens a window that lets you choose what to delete with the program (settings and favorites, thumbnails and logs, video engine). Nothing is ticked at first, and your captures, GIFs, videos and clips are never deleted.

### Troubleshooting

Open **Settings > System > Troubleshooting > Open the log**. It contains errors and crashes (capture failed, hotkey already in use, unreadable file…). Attach it when you report a bug; right after a problem, **Back up the log** keeps those lines aside in a dated copy, with your Windows user name hidden (the folder is also reachable from the tray: Folders > Logs folder).

**A hotkey does nothing while an app running as administrator is in front** (Task Manager, some games or launchers). Windows blocks the keyboard shortcuts of normal apps over administrator windows, for security; every screenshot tool is affected, Microsoft's included. Two workarounds:
- use *Screen in N s* or *Active window in N s* from the tray menu, then click the window before the delay ends;
- turn on **Settings > System > Startup > As administrator** (or tray > Settings > *Start as administrator*). Windows asks for confirmation once; Shirokap then starts with administrator rights at logon, through a scheduled task, without asking again (launching it from the Start menu goes through the same task). To go back, turn the option off (Windows asks for confirmation again). The uninstaller removes the task too; with the portable version, turn the option off before deleting the exe. If you move the exe (or use a new version downloaded elsewhere), the tray and a notice in the gallery offer to update the task in one click.

**A hotkey does nothing anywhere.** Another program probably uses it: Shirokap marks it "already in use" in the tray (Shortcuts) and in Settings > Shortcuts, where you can choose another one.

**A notification says that your graphics card is not responding.** The video still works, but another card or the CPU encodes it, which is heavier for the PC. Click *Try again* in **Settings > Video** (or tray > Video): your settings are kept. If it comes back often, update the driver of the card.

**A fullscreen game looks frozen in screenshots** (always the image from when you switched to it). Some games, often older engines or OpenGL ones, draw straight to the screen in fullscreen without going through Windows' screen composition, which every screen capture reads, so Windows has no fresh image to give. Only tools that inject themselves into the game (game recorders) can see it. The fix is in the game: turn on its compatibility option if it has one (often called "Fix" or "compatibility" in its video options), or use borderless or windowed mode.

**A sensitive window still shows in a screenshot or a video.** The two lists in **Settings > Privacy** help against accidents; they are not a guarantee:
- only the **active** window counts, recognized by the words in its title. A window that is only visible (next to the active one, on the filmed screen while you use another one, in the Alt+Tab thumbnails) is captured or filmed like the rest;
- in a video or a clip, an image or two may get through when the window opens, or when a browser tab changes its title.

For anything truly confidential, stop the recording and turn the replay buffer off first (from the tray).

**Portable version:** settings are stored in your user folder (see the table above), not next to the exe. To remove it, use *Settings > System > Uninstall Shirokap*, then delete the exe.

### Build and contribute

Building from source, the code layout and how to add an icon are explained in [CONTRIBUTING.md](CONTRIBUTING.md).

### Changelog

See `CHANGELOG.md`.

### Licenses

- Shirokap is free software released under the **GNU General Public License v3.0** (`LICENSE`), © 2026 Saishiiro. You can use, share and modify it freely; any redistributed version, modified or not, must stay under the same license and come with its source code.
- **Additional terms** (GPL-3.0 section 7, see [`NOTICE.md`](NOTICE.md)): any copy must keep the credit "original author: Saishiiro" and the link to this repository; a modified version must say so and use another name and logo.
- **Inter** font © Rasmus Andersson, SIL Open Font License 1.1 (`assets/fonts/LICENSE-Inter.txt`).
- **Lucide** icons © Lucide Icons and Contributors, ISC license (part derived from Feather, MIT) (`assets/fonts/LICENSE-Lucide.txt`).
- The Rust libraries used (egui, xcap, tray-icon, global-hotkey, image, etc.) have their own licenses, mostly MIT and Apache-2.0. The OBS bindings [libobs-rs](https://github.com/libobs-rs/libobs-rs) are under GPL-3.0.
- Video uses the engine of **OBS Studio** © OBS Project contributors, GPL-2.0-or-later. It is not included in Shirokap: it is downloaded, only when video is turned on, from the official OBS releases ([source code](https://github.com/obsproject/obs-studio)).

---

## Français

Outil de capture d'écran léger pour Windows, écrit en Rust. Il tourne discrètement dans la zone de notification (le « tray »), capture l'écran d'un simple raccourci clavier, et propose une galerie, des éditeurs pour les images, les GIF et les vidéos, et des réglages détaillés.

### Pourquoi Shirokap

- **Léger.** Le processus résident ne gère que l'icône du tray et les raccourcis. La galerie s'ouvre dans son propre processus et libère sa mémoire à la fermeture ; les captures épinglées et la galerie en arrière-plan passent en mode efficacité de Windows. Les éléments dessinés par Shirokap lui-même consomment plus que les éléments natifs de Windows : pour le plus léger possible, choisis le menu du tray natif (tray > Réglages > Menu > Système, ou Paramètres > Apparence > Style du menu). C'est alors Windows qui dessine le menu et la fenêtre *Raccourci* ouverte depuis celui-ci ; en style moderne, chacun lance brièvement sa propre petite fenêtre (quelques dizaines de Mo tant qu'elle est ouverte, libérés à sa fermeture).
- **Tout depuis le tray.** La capture, la dernière capture, les dossiers, les réglages du quotidien et les raccourcis : tout est dans le menu du tray. La galerie ne sert qu'à parcourir, annoter ou peaufiner.
- **Reste sur ton PC.** Pas de compte, pas de télémétrie. Shirokap ne va sur Internet que pour télécharger le moteur vidéo, si tu actives la vidéo. Les captures sont de simples fichiers PNG, JPEG, GIF ou MP4 dans le dossier de ton choix, et aucune capture n'est prise tant qu'une fenêtre de ta liste noire (gestionnaire de mots de passe, banque…) est active ; dans les vidéos et les clips, une deuxième liste cache l'image (et le son, au choix) aussi longtemps qu'une telle fenêtre est active (limites : voir [En cas de problème](#en-cas-de-problème)).
- **Prudent avec tes fichiers.** Une confirmation est demandée avant toute mise à la corbeille, et « Annuler » dans la notification fait revenir les fichiers.
- **Ouvert et vérifiable.** Code source sous GPL-3.0 ; les releases sont compilées par GitHub à partir de ce code et donnent le SHA-256 de leurs fichiers ; les tags de version sont signés.

### Télécharger

Va sur la page [**Releases**](../../releases/latest) et choisis :

- `Shirokap-Setup-x.y.z.exe` : installateur (aucun droit administrateur requis, lancement avec Windows en option) ;
- `Shirokap-x.y.z-portable.exe` (ou `.zip`) : version portable, un seul fichier, aucune installation.

Windows peut afficher un avertissement SmartScreen car l'exécutable n'est pas signé : clique sur *Informations complémentaires* puis *Exécuter quand même*.

Certains navigateurs ou antivirus peuvent aussi signaler le téléchargement d'un fichier non signé issu d'un nouveau projet : c'est un faux positif (Windows Defender ne trouve rien). L'installateur, qui est un paquet compressé, est le fichier le plus souvent signalé par quelques antivirus ; la version portable ne l'est pas. Si tu as un doute, utilise la version portable. Tout le code source est dans ce dépôt et tu peux le compiler toi-même (voir [CONTRIBUTING.md](CONTRIBUTING.md)).

Pour vérifier un téléchargement, compare son SHA-256 (PowerShell : `Get-FileHash <fichier>`) avec celui indiqué dans les notes de la release.

### Fonctionnalités

- **Capture** : plein écran (écran principal, écran sous la souris ou tous les écrans), fenêtre active ou zone (avec une loupe au pixel près), en vraie 4K ou redimensionnée (1440p, 1080p, 720p), avec ou sans la souris. Noms de fichiers et sous-dossiers au choix (fenêtre, programme, date, mois…). Zone vers le presse-papiers, texte d'une zone (OCR, hors ligne), zone en GIF animé (jusqu'à 60 s, de 10 à 25 images par seconde, avec ou sans la souris, pause, compte à rebours en option), refaire la dernière zone, pipette, délai, timelapse, liste noire de fenêtres sensibles, nettoyage automatique des vieux fichiers (captures, GIF, vidéos et clips).
- **Vidéo** (au choix) : un replay buffer qui garde les dernières secondes de l'écran en mémoire (jamais sur le disque) et les enregistre en clip d'un raccourci, et l'enregistrement de l'écran, avec le moteur d'OBS Studio (téléchargé seulement quand on active la vidéo). Son du PC (ou seulement celui du jeu) et micro avec réduction de bruit, pistes séparées en option. Préréglages ou réglages personnalisés, encodage par la carte graphique, capture de jeu en option, couleurs normales sur un écran HDR, compte à rebours et arrêt automatique pour les enregistrements, clip ou vidéo copié tout de suite (prêt à coller dans un message), notification discrète et aperçu flottant, pastille sur l'icône du tray, activation depuis le tray.
- **Menu du tray** : tuiles rapides (écran, zone, OCR, GIF ; enregistrer et clip une fois la vidéo activée), nombre d'éléments du jour, dernière capture, dossiers, et sous-menus *Réglages* et *Raccourcis* pour les réglages du quotidien et tous les raccourcis, sans ouvrir la galerie. Style moderne assorti à l'appli, ou menu natif de Windows.
- **Galerie** : onglets Tout / Captures / GIF / Vidéos / Clips, chaque type dans son dossier, miniatures regroupées par jour avec recherche, tri, filtres par dossier et favoris, sélection multiple. Import d'images, de GIF, de vidéos et de clips, avec un bouton ou par glisser-déposer (PNG, JPEG, WebP, BMP, GIF, MP4, MOV). Visionneuse avec zoom fluide, diaporama et bouton plein écran, vidéos avec le son (volume, choix de la piste audio), GIF animés, vitesse de lecture et 5 s en arrière / en avant pour les deux, comparateur à curseur, statistiques (calendrier d'activité, heures d'activité, dossiers). Palette de commandes (Ctrl+K) avec tes dernières commandes et tous les réglages ; les boutons du pouce de la souris reviennent en arrière et en avant.
- **Éditeur d'annotations** : stylo, formes, flèches, surligneur, flou, texte, étapes numérotées, gomme, rognage ; annulation illimitée, zoom, enregistrement en copie ou remplacement de l'original.
- **Éditeur de GIF et de vidéo** : rogner et couper sur une frise avec des miniatures, recadrer (libre, 16:9, 9:16, 1:1, 4:3), changer la taille, vitesse de ×0,25 à ×4, annotations sur le passage de ton choix (texte, flèches, formes, flou…, avec un fondu sur les vidéos), annulation. Pour les vidéos et les clips : le volume de chaque piste audio dans le fichier enregistré (de 0 à 200 %, ou coupée), export en H.264, HEVC ou AV1 par la carte graphique quand elle le peut, son recopié sans perte quand il n'est pas modifié ; l'image affichée gardée comme capture, ou un passage exporté en GIF. Enregistrement en copie ou remplacement de l'original ; l'éditeur reste ouvert.
- **Interface** : 18 thèmes (le premier lancement suit Windows, clair ou sombre) avec une couleur d'accent au choix, animations fluides (désactivables), une page *Réglages rapides* avec les réglages les plus utilisés, notifications avec *Annuler*, confirmation avant la corbeille.
- **Aussi** : aperçu flottant après une capture, en option (copier, annoter, épingler, supprimer), captures épinglées au premier plan (redimensionnables par leurs bords, la molette ou + / −, opacité réglable, GIF animés), lancement avec Windows (en tant qu'administrateur si besoin), fenêtre ouverte quand tu lances l'appli toi-même (en option), export/import de la configuration.
- **Langues** : français et anglais, plus espagnol, allemand et chinois (traductions non vérifiées). *Automatique* suit la langue de Windows.

### Raccourcis par défaut

Modifiables depuis le tray (sous-menu Raccourcis) ou dans Paramètres > Raccourcis. Une combinaison comme une touche seule (F7, Pause…) fonctionne.

| Action | Raccourci |
|---|---|
| Capturer l'écran | `F12` |
| Capturer une zone | `Shift+F12` |
| Capturer la fenêtre active | `Alt+F12` |
| Refaire la dernière zone | `Ctrl+F12` |
| Ouvrir la galerie | `Ctrl+Shift+F12` |
| Zone vers le presse-papiers | `Shift+F11` |
| Pipette (couleur) | `Alt+F11` |
| Zone → texte (OCR) | `Ctrl+F11` |
| Zone → GIF (encore une fois pour arrêter) | `Ctrl+Shift+F11` |
| Vidéo : garder un clip des dernières secondes | `Alt+F10` |
| Vidéo : démarrer / arrêter l'enregistrement | `Ctrl+F10` |

Les deux raccourcis de la vidéo ne marchent qu'une fois la vidéo activée (Paramètres > Vidéo).

Icône du tray : clic gauche = galerie, clic molette = capture, clic droit = menu (style moderne aux couleurs de l'appli, ou menu natif de Windows : à choisir dans le sous-menu Réglages du tray ou dans Paramètres > Apparence).

### Où sont les données ?

| Contenu | Emplacement |
|---|---|
| Captures, GIF, vidéos, clips | `Images\Shirokap` (modifiable), dans `Captures`, `GIF`, `Videos` et `Clips` |
| Configuration | `%APPDATA%\Shirokap\config\config.toml` |
| Favoris, état de l'interface | `%APPDATA%\Shirokap\config\` |
| Miniatures (supprimables) | `%LOCALAPPDATA%\Shirokap\data\thumbs` |
| Journal | `%LOCALAPPDATA%\Shirokap\data\logs\shirokap.log` |
| Moteur vidéo (une fois la vidéo activée) | `%LOCALAPPDATA%\Shirokap\data\obs-…` |

**Désinstaller :** le bouton *Désinstaller* de Windows (ou *Paramètres > Système*) ouvre une fenêtre où tu choisis ce que tu supprimes avec le programme (réglages et favoris, miniatures et journaux, moteur vidéo). Rien n'est coché au départ, et tes captures, GIF, vidéos et clips ne sont jamais supprimés.

### En cas de problème

Ouvre **Paramètres > Système > Dépannage > Ouvrir le journal**. Il contient les erreurs et les plantages (capture impossible, raccourci déjà utilisé, fichier illisible…). Joins-le quand tu signales un bug ; juste après un problème, **Sauvegarder le journal** met ces lignes de côté dans une copie datée, où ton nom d'utilisateur Windows est masqué (le dossier est aussi accessible depuis le tray : Dossiers > Dossier des journaux).

**Un raccourci ne fait rien quand une appli lancée en tant qu'administrateur est au premier plan** (Gestionnaire des tâches, certains jeux ou lanceurs). Windows bloque les raccourcis des applis normales au-dessus des fenêtres lancées en tant qu'administrateur, par sécurité ; tous les outils de capture sont concernés, celui de Microsoft compris. Deux solutions :
- utiliser *Écran dans N s* ou *Fenêtre active dans N s* depuis le menu du tray, puis cliquer sur la fenêtre avant la fin du délai ;
- activer **Paramètres > Système > Démarrage > En tant qu'administrateur** (ou tray > Réglages > *Démarrer en tant qu'administrateur*). Windows demande une confirmation une seule fois ; Shirokap démarre ensuite avec les droits administrateur à l'ouverture de session, par une tâche planifiée, sans redemander (le lancer depuis le menu Démarrer passe par la même tâche). Pour revenir en arrière, désactive l'option (Windows redemande une confirmation). Le désinstalleur retire aussi la tâche ; avec la version portable, désactive l'option avant de supprimer l'exe. Si tu déplaces l'exe (ou utilises une nouvelle version téléchargée ailleurs), le tray et un avertissement dans la galerie proposent de mettre la tâche à jour en un clic.

**Un raccourci ne fait rien nulle part.** Un autre programme l'utilise sûrement : Shirokap le marque « déjà pris » dans le tray (Raccourcis) et dans Paramètres > Raccourcis, où tu peux en choisir un autre.

**Une notification dit que ta carte graphique ne répond pas.** La vidéo marche quand même, mais une autre carte ou le CPU l'encode, ce qui est plus lourd pour le PC. Clique sur *Réessayer* dans **Paramètres > Vidéo** (ou tray > Vidéo) : tes réglages sont gardés. Si ça revient souvent, mets à jour le pilote de la carte.

**Un jeu en plein écran apparaît figé sur les captures** (toujours l'image du moment où tu es arrivé dessus). Certains jeux, souvent sur d'anciens moteurs ou en OpenGL, envoient en plein écran leur image directement à l'écran, sans passer par la composition de Windows, que lit toute capture d'écran : Windows n'a donc aucune image à jour à fournir. Seuls les outils qui s'injectent dans le jeu (logiciels d'enregistrement de jeux) la voient. La solution est dans le jeu : active son option de compatibilité s'il en a une (souvent appelée « Fix » ou « compatibilité » dans ses options d'affichage), ou passe en mode sans bordure ou fenêtré.

**Une fenêtre sensible apparaît quand même dans une capture ou une vidéo.** Les deux listes de **Paramètres > Confidentialité** évitent les accidents ; elles ne sont pas une garantie :
- seule la fenêtre **active** compte, reconnue aux mots de son titre. Une fenêtre seulement visible (à côté de celle qui est active, sur l'écran filmé pendant que tu te sers d'un autre, dans les miniatures d'Alt+Tab) est capturée ou filmée comme le reste ;
- dans une vidéo ou un clip, une image ou deux peuvent passer au moment où la fenêtre s'ouvre, ou quand un onglet de navigateur change de titre.

Pour quelque chose de vraiment confidentiel, arrête d'abord l'enregistrement et coupe le replay buffer (depuis le tray).

**Version portable :** les réglages sont rangés dans ton dossier utilisateur (voir le tableau ci-dessus), pas à côté de l'exe. Pour l'enlever, passe par *Paramètres > Système > Désinstaller Shirokap*, puis supprime l'exe.

### Compiler le projet et y contribuer

La compilation depuis le code source, l'organisation du code et l'ajout d'une icône sont expliqués dans [CONTRIBUTING.md](CONTRIBUTING.md#français).

### Historique

Voir `CHANGELOG.md`.

### Licences

- Shirokap est un logiciel libre publié sous licence **GNU General Public License v3.0** (`LICENSE`), © 2026 Saishiiro. Tu peux l'utiliser, le partager et le modifier librement ; toute version redistribuée, modifiée ou non, doit rester sous la même licence et être fournie avec son code source.
- **Conditions supplémentaires** (section 7 de la GPL-3.0, voir [`NOTICE.md`](NOTICE.md#français)) : toute copie doit garder la mention « auteur original : Saishiiro » et le lien vers ce dépôt ; une version modifiée doit le signaler et utiliser un autre nom et un autre logo.
- Police **Inter** © Rasmus Andersson, licence SIL Open Font License 1.1 (`assets/fonts/LICENSE-Inter.txt`).
- Icônes **Lucide** © Lucide Icons and Contributors, licence ISC (en partie issues de Feather, MIT) (`assets/fonts/LICENSE-Lucide.txt`).
- Les bibliothèques Rust utilisées (egui, xcap, tray-icon, global-hotkey, image, etc.) ont leurs propres licences, principalement MIT et Apache-2.0. Les liaisons vers OBS [libobs-rs](https://github.com/libobs-rs/libobs-rs) sont sous GPL-3.0.
- La vidéo utilise le moteur d'**OBS Studio** © contributeurs du projet OBS, GPL-2.0 ou ultérieure. Il n'est pas inclus dans Shirokap : il est téléchargé, seulement quand on active la vidéo, depuis les versions officielles d'OBS ([code source](https://github.com/obsproject/obs-studio)).
