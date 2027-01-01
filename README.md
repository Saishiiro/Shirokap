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

Shirokap is a lightweight screenshot tool for Windows, written in Rust. It stays out of the way in the notification area (the "tray") and captures the screen with a simple keyboard shortcut. It also has a gallery, editors for images, GIFs and videos, and detailed settings.

### Why Shirokap

- **Light.** In the background, Shirokap only handles the tray icon and the hotkeys. The gallery opens separately and gives all its memory back when you close it; pinned screenshots and the gallery in the background run in Windows' efficiency mode. What Shirokap draws itself uses more than native Windows elements: for the lightest setup, pick the native tray menu (tray > Settings > Menu > System, or Settings > Appearance > Menu style). Windows then draws that menu and the *Shortcut* window it opens; in modern style, each one briefly opens a small window of its own (a few dozen MB, freed as soon as it closes).
- **Everything from the tray.** Take a capture, find the latest one, open the folders, change everyday settings and hotkeys: you can do it all from the tray menu. The gallery is there when you want to browse, annotate or fine-tune.
- **Stays on your PC.** No account, no telemetry. Shirokap only goes online to download the video engine, and only if you turn video on. Your captures are plain PNG, JPEG, GIF or MP4 files, in the folder you choose. No screenshot is taken while a window from your blocklist (password manager, banking…) is active. For videos and clips, a second list hides the picture (and the sound, if you like) for as long as one of those windows is active. The limits are explained in [Troubleshooting](#troubleshooting).
- **Careful with your files.** Shirokap asks before moving anything to the Recycle Bin, and "Undo" in the notification brings the files back.
- **Open and verifiable.** The source code is under GPL-3.0. Releases are built by GitHub from this code, with the SHA-256 of each file, and version tags are signed.

### Download

Go to the [**Releases**](../../releases/latest) page and pick one:

- `Shirokap-Setup-x.y.z.exe`: installer (no administrator rights needed, optional launch with Windows);
- `Shirokap-x.y.z-portable.exe` (or `.zip`): portable version, a single file, no installation.

Windows may show a SmartScreen warning because the executable is not signed: click *More info*, then *Run anyway*.

Some browsers and antivirus programs are also wary of unsigned files from a recent project: it's a false positive (Windows Defender finds nothing). It's mostly the installer that a few antivirus engines flag, because it's a compressed package; the portable version is not flagged. If in doubt, take the portable version. All the source code is here, and you can also build it yourself (see [CONTRIBUTING.md](CONTRIBUTING.md)).

To check a download, compare its SHA-256 (PowerShell: `Get-FileHash <file>`) with the one listed in the release notes.

### Features

- **Capture**: the full screen (the main one, the one under the mouse, or all of them), the active window or a region, with a magnifier to aim at the exact pixel. In true 4K or smaller (1440p, 1080p, 720p), with or without the mouse pointer. You choose the file names and subfolders (window, program, date, month…). A region can also go to the clipboard, become text (OCR, offline) or an animated GIF (up to 60 s, 10 to 25 frames per second, with or without the mouse pointer, with a pause and an optional countdown). And also: redo the last region, color picker, delay, timelapse, blocklist of sensitive windows and automatic cleanup of old files (captures, GIFs, videos and clips).
- **Video** (if you turn it on): the replay buffer keeps the last seconds of the screen in memory, never on disk, and a hotkey turns them into a clip. You can also record the screen. It all runs on the OBS Studio engine, downloaded only when you turn video on. PC sound (or only the game's) and the microphone, with noise reduction, can go on separate tracks. There are presets or custom settings, graphics card encoding, optional game capture and normal colors on an HDR screen, with a countdown and an automatic stop for recordings. A clip or a video can be copied right away, ready to paste into a message. A discreet notification, a floating preview and a dot on the tray icon keep you posted, and video can be turned on or off from the tray.
- **Tray menu**: quick tiles (screen, region, OCR and GIF; once video is on, record and clip replace the last two), today's count, the latest capture and the folders. The *Settings* and *Shortcuts* submenus give you the everyday settings and every hotkey without opening the gallery. Pick the style you like: modern, matching the app, or the native Windows menu.
- **Gallery**: All / Captures / GIF / Videos / Clips tabs, and a folder for each type. Thumbnails are grouped by day, with search, sorting, folder and favorite filters, and multi-selection. You can import images, GIFs, videos and clips, with a button or by dropping them on the window (PNG, JPEG, WebP, BMP, GIF, MP4, MOV). The viewer has a smooth zoom, a slideshow and a full screen mode; it plays videos with sound (volume, choice of audio track) and animated GIFs, with the playback speed and 5 s back or forward for both. There is also a slider comparison, statistics (activity calendar, active hours, folders) and a command palette (Ctrl+K) with your last commands and every setting. The mouse's thumb buttons go back and forward.
- **Annotation editor**: pen, shapes, arrows, highlighter, blur, text, numbered steps, eraser and crop. Undo is unlimited, you can zoom, and save a copy or replace the original.
- **GIF and video editor**: cut on a timeline with thumbnails, crop (free, 16:9, 9:16, 1:1, 4:3), change the size and the speed (×0.25 to ×4), and place annotations on the part you choose (text, arrows, shapes, blur…, with a fade on videos). Everything can be undone. For videos and clips, you also set the volume of each audio track in the saved file (0 to 200%, or off). The export is in H.264, HEVC or AV1, by the graphics card when it can, and the sound is copied without loss if you don't change it. You can also save the current frame as a screenshot, or export a part as a GIF. Here too, you save a copy or replace the original, and the editor stays open.
- **Interface**: 18 themes (light or dark at first launch, like Windows) with the accent color of your choice, smooth animations that can be turned off, a *Quick settings* page with the most used settings, notifications with *Undo*, and a confirmation before the Recycle Bin.
- **Also**: an optional floating preview after a capture (copy, annotate, pin, delete); screenshots pinned on top of the screen (resized by their edges, with the wheel or with + / −, adjustable opacity, animated GIFs); launch with Windows (as administrator if needed); optionally, the window opens when you launch the app yourself; export and import of the configuration.
- **Languages**: English and French, as well as Spanish, German and Chinese (translations not reviewed yet). *Automatic* follows the Windows language.

### Default hotkeys

You can change them from the tray (Shortcuts submenu) or in Settings > Shortcuts. A single key (F7, Pause…) works as well as a combination.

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

Open **Settings > System > Troubleshooting > Open the log**. It lists errors and crashes (failed capture, hotkey already in use, unreadable file…). Attach it when you report a bug. Ideally, click **Back up the log** right after the problem: the useful lines are set aside in a dated copy, with your Windows user name hidden. You can also open the folder from the tray (Folders > Logs folder).

**A hotkey does nothing while an app running as administrator is in front** (Task Manager, some games or launchers). For security, Windows then blocks the keyboard shortcuts of normal apps; every screenshot tool is affected, even Microsoft's. There are two workarounds:
- use *Screen in N s* or *Active window in N s* from the tray menu, then click the window before the delay ends;
- turn on **Settings > System > Startup > As administrator** (or tray > Settings > *Start as administrator*). Windows asks for confirmation once; Shirokap then starts with administrator rights at logon, through a scheduled task, without asking again (launching it from the Start menu goes through the same task). To go back, turn the option off (Windows asks for confirmation again). The uninstaller removes the task too; with the portable version, turn the option off before deleting the exe. If you move the exe (or use a new version downloaded elsewhere), the tray and a notice in the gallery offer to update the task in one click.

**A hotkey does nothing anywhere.** Another program is probably using it already: Shirokap marks it "already in use" in the tray (Shortcuts) and in Settings > Shortcuts, where you can choose another one.

**A notification says that your graphics card is not responding.** The video still works, but another card or the CPU encodes it, which is heavier for the PC. Click *Try again* in **Settings > Video** (or tray > Video): your settings are kept. If it comes back often, update the driver of the card.

**A fullscreen game looks frozen in screenshots** (always the image from when you switched to it). In fullscreen, some games (often on older engines, or using OpenGL) send their picture straight to the screen. Windows never sees it go by, so it has no fresh image to give to a screenshot tool. Only programs that inject themselves into the game (game recorders) can see it. The fix is in the game: turn on its compatibility option if it has one (often called "Fix" or "compatibility" in its video options), or use borderless or windowed mode.

**A sensitive window still shows in a screenshot or a video.** The two lists in **Settings > Privacy** are there to prevent accidents, but they can't guarantee everything:
- only the **active** window counts, and Shirokap recognizes it by the words in its title. A window that is only visible (next to the one you are using, on the recorded screen while you are on another one, or in the Alt+Tab thumbnails) is captured or recorded like the rest;
- in a video or a clip, an image or two may get through when the window opens, or when a browser tab changes its title.

For anything truly confidential, stop the recording and turn the replay buffer off first (from the tray).

**Portable version:** settings are stored in your user folder (see the table above), not next to the exe. To remove it, use *Settings > System > Uninstall Shirokap*, then delete the exe.

### Build and contribute

Building from source, the code layout and how to add an icon are explained in [CONTRIBUTING.md](CONTRIBUTING.md).

### Changelog

Every version is listed in [`CHANGELOG.md`](CHANGELOG.md).

### Licenses

- Shirokap is free software released under the **GNU General Public License v3.0** (`LICENSE`), © 2026 Saishiiro. You can use, share and modify it freely; any redistributed version, modified or not, must stay under the same license and come with its source code.
- **Additional terms** (GPL-3.0 section 7, see [`NOTICE.md`](NOTICE.md)): any copy must keep the credit "original author: Saishiiro" and the link to this repository; a modified version must say so and use another name and logo.
- **Inter** font © Rasmus Andersson, SIL Open Font License 1.1 (`assets/fonts/LICENSE-Inter.txt`).
- **Lucide** icons © Lucide Icons and Contributors, ISC license (part derived from Feather, MIT) (`assets/fonts/LICENSE-Lucide.txt`).
- The Rust libraries used (egui, xcap, tray-icon, global-hotkey, image, etc.) have their own licenses, mostly MIT and Apache-2.0. The OBS bindings [libobs-rs](https://github.com/libobs-rs/libobs-rs) are under GPL-3.0.
- Video uses the engine of **OBS Studio** © OBS Project contributors, GPL-2.0-or-later. It is not included in Shirokap: it is downloaded from the official OBS releases, and only when video is turned on ([source code](https://github.com/obsproject/obs-studio)).

---

## Français

Shirokap est un outil de capture d'écran léger pour Windows, écrit en Rust. Il reste discret dans la zone de notification (le « tray ») et capture l'écran avec un simple raccourci clavier. Il a aussi une galerie, des éditeurs pour les images, les GIF et les vidéos, et des réglages détaillés.

### Pourquoi Shirokap

- **Léger.** En arrière-plan, Shirokap ne gère que l'icône du tray et les raccourcis. La galerie s'ouvre à part et rend toute sa mémoire quand tu la fermes ; les captures épinglées et la galerie en arrière-plan passent en mode efficacité de Windows. Ce que Shirokap dessine lui-même consomme plus que les éléments natifs de Windows : si tu veux le plus léger possible, choisis le menu du tray natif (tray > Réglages > Menu > Système, ou Paramètres > Apparence > Style du menu). C'est alors Windows qui dessine ce menu et la fenêtre *Raccourci* qu'il ouvre ; en style moderne, chacun ouvre un instant sa propre petite fenêtre (quelques dizaines de Mo, libérés dès qu'elle se ferme).
- **Tout depuis le tray.** Capturer, retrouver la dernière capture, ouvrir les dossiers, changer les réglages du quotidien et les raccourcis : tout se fait depuis le menu du tray. La galerie est là quand tu veux parcourir, annoter ou peaufiner.
- **Reste sur ton PC.** Pas de compte, pas de télémétrie. Shirokap ne va sur Internet que pour télécharger le moteur vidéo, et seulement si tu actives la vidéo. Tes captures sont de simples fichiers PNG, JPEG, GIF ou MP4, dans le dossier de ton choix. Aucune capture n'est prise tant qu'une fenêtre de ta liste noire (gestionnaire de mots de passe, banque…) est active. Pour les vidéos et les clips, une deuxième liste cache l'image (et le son, si tu veux) aussi longtemps qu'une de ces fenêtres est active. Les limites sont expliquées dans [En cas de problème](#en-cas-de-problème).
- **Prudent avec tes fichiers.** Shirokap te demande confirmation avant de mettre quoi que ce soit à la corbeille, et « Annuler », dans la notification, fait revenir les fichiers.
- **Ouvert et vérifiable.** Le code source est sous GPL-3.0. Les releases sont compilées par GitHub à partir de ce code, avec le SHA-256 de chaque fichier, et les tags de version sont signés.

### Télécharger

Va sur la page [**Releases**](../../releases/latest) et choisis :

- `Shirokap-Setup-x.y.z.exe` : installateur (aucun droit administrateur requis, lancement avec Windows en option) ;
- `Shirokap-x.y.z-portable.exe` (ou `.zip`) : version portable, un seul fichier, aucune installation.

Windows peut afficher un avertissement SmartScreen, parce que l'exécutable n'est pas signé : clique sur *Informations complémentaires*, puis sur *Exécuter quand même*.

Certains navigateurs ou antivirus se méfient aussi des fichiers non signés qui viennent d'un projet récent : c'est un faux positif (Windows Defender ne trouve rien). C'est surtout l'installateur que quelques antivirus signalent, parce que c'est un paquet compressé ; la version portable ne l'est pas. En cas de doute, prends la version portable. Tout le code source est ici, et tu peux aussi le compiler toi-même (voir [CONTRIBUTING.md](CONTRIBUTING.md#français)).

Pour vérifier un téléchargement, compare son SHA-256 (PowerShell : `Get-FileHash <fichier>`) avec celui indiqué dans les notes de la release.

### Fonctionnalités

- **Capture** : l'écran entier (le principal, celui sous la souris ou tous), la fenêtre active ou une zone, avec une loupe pour viser au pixel près. En vraie 4K ou en plus petit (1440p, 1080p, 720p), avec ou sans la souris. Tu choisis le nom des fichiers et les sous-dossiers (fenêtre, programme, date, mois…). Une zone peut aussi aller dans le presse-papiers, devenir du texte (OCR, hors ligne) ou un GIF animé (jusqu'à 60 s, de 10 à 25 images par seconde, avec ou sans la souris, avec une pause et un compte à rebours en option). Et aussi : refaire la dernière zone, pipette, délai, timelapse, liste noire de fenêtres sensibles et nettoyage automatique des vieux fichiers (captures, GIF, vidéos et clips).
- **Vidéo** (si tu l'actives) : le replay buffer garde les dernières secondes de l'écran en mémoire, jamais sur le disque, et un raccourci en fait un clip. Tu peux aussi enregistrer l'écran. Tout passe par le moteur d'OBS Studio, téléchargé seulement quand tu actives la vidéo. Le son du PC (ou seulement celui du jeu) et le micro, avec réduction de bruit, peuvent aller sur des pistes séparées. Il y a des préréglages ou des réglages personnalisés, l'encodage par la carte graphique, une capture de jeu en option et des couleurs normales sur un écran HDR, avec un compte à rebours et un arrêt automatique pour les enregistrements. Un clip ou une vidéo peut être copié tout de suite, prêt à coller dans un message. Une notification discrète, un aperçu flottant et une pastille sur l'icône du tray te tiennent au courant, et la vidéo s'active ou se coupe depuis le tray.
- **Menu du tray** : des tuiles rapides (écran, zone, OCR et GIF ; une fois la vidéo activée, enregistrer et clip remplacent les deux dernières), le nombre d'éléments du jour, la dernière capture et les dossiers. Les sous-menus *Réglages* et *Raccourcis* donnent les réglages du quotidien et tous les raccourcis, sans ouvrir la galerie. Le style est au choix : moderne, assorti à l'appli, ou le menu natif de Windows.
- **Galerie** : des onglets Tout / Captures / GIF / Vidéos / Clips, et un dossier par type. Les miniatures sont regroupées par jour, avec une recherche, un tri, des filtres par dossier et par favoris, et la sélection multiple. Tu peux importer des images, des GIF, des vidéos et des clips, avec un bouton ou en les déposant sur la fenêtre (PNG, JPEG, WebP, BMP, GIF, MP4, MOV). La visionneuse a un zoom fluide, un diaporama et un plein écran ; elle lit les vidéos avec le son (volume, choix de la piste audio) et les GIF animés, avec la vitesse de lecture et 5 s en arrière ou en avant pour les deux. Il y a aussi un comparateur à curseur, des statistiques (calendrier d'activité, heures d'activité, dossiers) et une palette de commandes (Ctrl+K) avec tes dernières commandes et tous les réglages. Les boutons du pouce de la souris reviennent en arrière et en avant.
- **Éditeur d'annotations** : stylo, formes, flèches, surligneur, flou, texte, étapes numérotées, gomme et rognage. L'annulation est illimitée, on peut zoomer, et enregistrer une copie ou remplacer l'original.
- **Éditeur de GIF et de vidéo** : on coupe sur une frise avec des miniatures, on recadre (libre, 16:9, 9:16, 1:1, 4:3), on change la taille et la vitesse (de ×0,25 à ×4), et on pose des annotations sur le passage de son choix (texte, flèches, formes, flou…, avec un fondu sur les vidéos). Tout peut s'annuler. Pour les vidéos et les clips, le volume de chaque piste audio se règle dans le fichier enregistré (de 0 à 200 %, ou muette). L'export se fait en H.264, HEVC ou AV1, par la carte graphique quand elle le peut, et le son est recopié sans perte s'il n'est pas modifié. On peut aussi enregistrer l'image affichée comme une capture, ou exporter un passage en GIF. Là aussi, tu enregistres une copie ou tu remplaces l'original, et l'éditeur reste ouvert.
- **Interface** : 18 thèmes (au premier lancement, clair ou sombre selon Windows) avec la couleur d'accent de ton choix, des animations fluides qu'on peut désactiver, une page *Réglages rapides* avec les réglages les plus utilisés, des notifications avec *Annuler*, et une confirmation avant la corbeille.
- **Aussi** : un aperçu flottant après une capture, en option (copier, annoter, épingler, supprimer) ; des captures épinglées au premier plan (à redimensionner par les bords, à la molette ou avec + / −, opacité réglable, GIF animés) ; le lancement avec Windows (en tant qu'administrateur si besoin) ; la fenêtre ouverte quand tu lances l'appli toi-même, en option ; l'export et l'import de la configuration.
- **Langues** : français et anglais, ainsi qu'espagnol, allemand et chinois (traductions pas encore vérifiées). *Automatique* suit la langue de Windows.

### Raccourcis par défaut

Tu peux les changer depuis le tray (sous-menu Raccourcis) ou dans Paramètres > Raccourcis. Une touche seule (F7, Pause…) marche aussi bien qu'une combinaison.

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

Icône du tray : clic gauche = galerie, clic molette = capture, clic droit = menu (style moderne aux couleurs de l'appli, ou menu natif de Windows : ça se choisit dans le sous-menu Réglages du tray ou dans Paramètres > Apparence).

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

Ouvre **Paramètres > Système > Dépannage > Ouvrir le journal**. Tu y trouveras les erreurs et les plantages (capture impossible, raccourci déjà utilisé, fichier illisible…). Joins-le quand tu signales un bug. Le mieux est de cliquer sur **Sauvegarder le journal** juste après le problème : les lignes utiles sont mises de côté dans une copie datée, où ton nom d'utilisateur Windows est masqué. Le dossier s'ouvre aussi depuis le tray (Dossiers > Dossier des journaux).

**Un raccourci ne fait rien quand une appli lancée en tant qu'administrateur est au premier plan** (Gestionnaire des tâches, certains jeux ou lanceurs). Par sécurité, Windows bloque alors les raccourcis des applis normales ; tous les outils de capture sont concernés, même celui de Microsoft. Il y a deux solutions :
- utiliser *Écran dans N s* ou *Fenêtre active dans N s* depuis le menu du tray, puis cliquer sur la fenêtre avant la fin du délai ;
- activer **Paramètres > Système > Démarrage > En tant qu'administrateur** (ou tray > Réglages > *Démarrer en tant qu'administrateur*). Windows demande une confirmation une seule fois ; Shirokap démarre ensuite avec les droits administrateur à l'ouverture de session, par une tâche planifiée, sans redemander (le lancer depuis le menu Démarrer passe par la même tâche). Pour revenir en arrière, désactive l'option (Windows redemande une confirmation). Le désinstallateur retire aussi la tâche ; avec la version portable, désactive l'option avant de supprimer l'exe. Si tu déplaces l'exe (ou utilises une nouvelle version téléchargée ailleurs), le tray et un avertissement dans la galerie proposent de mettre la tâche à jour en un clic.

**Un raccourci ne fait rien nulle part.** Un autre programme l'utilise sûrement déjà : Shirokap indique alors « déjà pris » dans le tray (Raccourcis) et dans Paramètres > Raccourcis, où tu peux en choisir un autre.

**Une notification dit que ta carte graphique ne répond pas.** La vidéo marche quand même, mais une autre carte ou le CPU l'encode, ce qui est plus lourd pour le PC. Clique sur *Réessayer* dans **Paramètres > Vidéo** (ou tray > Vidéo) : tes réglages sont gardés. Si ça revient souvent, mets à jour le pilote de la carte.

**Un jeu en plein écran apparaît figé sur les captures** (toujours l'image du moment où tu es arrivé dessus). En plein écran, certains jeux (souvent sur d'anciens moteurs, ou en OpenGL) envoient leur image directement à l'écran. Windows ne la voit pas passer, et n'a donc aucune image à jour à donner à un outil de capture. Seuls les logiciels qui s'injectent dans le jeu (ceux faits pour enregistrer les jeux) la voient. La solution est dans le jeu : active son option de compatibilité s'il en a une (souvent appelée « Fix » ou « compatibilité » dans ses options d'affichage), ou passe en mode sans bordure ou fenêtré.

**Une fenêtre sensible apparaît quand même dans une capture ou une vidéo.** Les deux listes de **Paramètres > Confidentialité** sont là pour éviter les accidents, mais ne garantissent pas tout :
- seule la fenêtre **active** compte, et Shirokap la reconnaît aux mots de son titre. Une fenêtre seulement visible (à côté de celle dont tu te sers, sur l'écran filmé pendant que tu es sur un autre, ou dans les miniatures d'Alt+Tab) est capturée ou filmée comme le reste ;
- dans une vidéo ou un clip, une image ou deux peuvent passer au moment où la fenêtre s'ouvre, ou quand un onglet de navigateur change de titre.

Pour quelque chose de vraiment confidentiel, arrête d'abord l'enregistrement et coupe le replay buffer (depuis le tray).

**Version portable :** les réglages sont rangés dans ton dossier utilisateur (voir le tableau ci-dessus), pas à côté de l'exe. Pour l'enlever, passe par *Paramètres > Système > Désinstaller Shirokap*, puis supprime l'exe.

### Compiler le projet et y contribuer

La compilation depuis le code source, l'organisation du code et l'ajout d'une icône sont expliqués dans [CONTRIBUTING.md](CONTRIBUTING.md#français).

### Historique

Toutes les versions sont dans [`CHANGELOG.md`](CHANGELOG.md#français).

### Licences

- Shirokap est un logiciel libre publié sous licence **GNU General Public License v3.0** (`LICENSE`), © 2026 Saishiiro. Tu peux l'utiliser, le partager et le modifier librement ; toute version redistribuée, modifiée ou non, doit rester sous la même licence et être fournie avec son code source.
- **Conditions supplémentaires** (section 7 de la GPL-3.0, voir [`NOTICE.md`](NOTICE.md#français)) : toute copie doit garder la mention « auteur original : Saishiiro » et le lien vers ce dépôt ; une version modifiée doit le signaler et utiliser un autre nom et un autre logo.
- Police **Inter** © Rasmus Andersson, licence SIL Open Font License 1.1 (`assets/fonts/LICENSE-Inter.txt`).
- Icônes **Lucide** © Lucide Icons and Contributors, licence ISC (en partie issues de Feather, MIT) (`assets/fonts/LICENSE-Lucide.txt`).
- Les bibliothèques Rust utilisées (egui, xcap, tray-icon, global-hotkey, image, etc.) ont leurs propres licences, principalement MIT et Apache-2.0. Les liaisons vers OBS [libobs-rs](https://github.com/libobs-rs/libobs-rs) sont sous GPL-3.0.
- La vidéo utilise le moteur d'**OBS Studio** © contributeurs du projet OBS, GPL-2.0 ou ultérieure. Il n'est pas inclus dans Shirokap : il est téléchargé depuis les versions officielles d'OBS, et seulement quand on active la vidéo ([code source](https://github.com/obsproject/obs-studio)).
