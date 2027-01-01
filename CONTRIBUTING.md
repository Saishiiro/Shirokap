# Contributing to Shirokap

[English](#english) · [Français](#français)

## English

Shirokap is written in Rust and only runs on Windows 10/11. Found a bug, or want to suggest some code? Bug reports and pull requests are welcome. Contributions are accepted under the same license as the project (GPL-3.0, with the additional terms of [`NOTICE.md`](NOTICE.md)).

For a bug, please attach the log (Settings > System > Troubleshooting > Open the log). Ideally, click **Back up the log** right after the problem: the useful lines are set aside in a dated copy, in the same folder (`shirokap-backup-<date>.log`), ready to attach.

### Build

Requirements: Windows 10/11, [Rust](https://rustup.rs) and the Visual Studio "Build Tools" (C++ component).

```
build.bat
```

The script builds in release mode and places `shirokap.exe` at the project root. The executable is standalone: it needs no extra DLL. It also keeps the paths of your PC (your user folder, and so your Windows user name) out of the executable.

Don't want to install Rust? The GitHub Actions workflow (`.github/workflows/build.yml`) builds the portable exe, the zip and the installer on GitHub's servers, with their SHA-256 (*Actions* tab, then *Artifacts*). Pushing a `vX.Y.Z` tag that matches the version in `Cargo.toml` also creates a draft release with these files.

### Build on Linux (Windows executables)

The app only runs on Windows, but you can also build its Windows files from Linux. For example, on Arch:

```
sudo pacman -S rustup mingw-w64-gcc zip
rustup default stable
rustup target add x86_64-pc-windows-gnu
./build-linux.sh
```

`dist/` then contains `Shirokap-<version>-portable.exe`, `Shirokap-<version>-portable.zip` and `SHA256SUMS.txt`.

For the installer as well, install Wine (`sudo pacman -S wine`), download [Inno Setup 6](https://jrsoftware.org/isdl.php) and install it in Wine once (`wine innosetup-6.x.x.exe`, default options). `./build-linux.sh` then also creates `Shirokap-Setup-<version>.exe`. Use `./build-linux.sh --no-installer` to skip it.

### Installer (optional)

1. Install [Inno Setup 6](https://jrsoftware.org/isinfo.php).
2. Run `build.bat`, then `installer\build-installer.bat`.
3. The installer `Shirokap-Setup-<version>.exe` is created in `dist\`.

### Customize the logo and the sound

Replace `logo.png`, `logo.ico` or `beep.wav` in `assets/` (keep the same names), then run `build.bat` again. See `assets/README.txt`.

### Code layout

```
src/
  main.rs        entry point: daemon, gallery, region, pin, preview or GIF recording depending on the arguments
  daemon.rs      tray icon, global hotkeys, captures
  common.rs      configuration, image saving, log, hotkey availability check, startup (registry or administrator task)
  capture.rs     screen capture (Windows.Graphics.Capture; desktop duplication first in full-screen games, and as a fallback)
  pointer.rs     mouse pointer drawn on GIFs and on captures that do not have it
  ocr.rs         text recognition of an image (Windows.Media.Ocr, offline)
  region.rs      region capture, to a file, the clipboard, text or a GIF (fullscreen window on the chosen screen)
  gif.rs         GIF recording of a region (bar, red frame, pause, frame grabbing and encoding)
  gifplay.rs     animated GIF playback, one frame at a time (viewer, pin, preview)
  mediaedit.rs   GIF and video editor (cut, speed, crop, size, timeline, playback), opened from the gallery
  mediaedit/
    gifanim.rs   the GIF in the editor: read once, any frame recomposed on demand, the result written as a GIF
    video.rs     the video in the editor: timing of each frame, still frame and timeline thumbnails decoded on demand
    notes.rs     "Annotate" mode of the editor: drawing tools, editable annotations, their bars under the timeline (rows you move them between), final speed
    paint.rs     annotations of a video on screen: one texture each, the blur made again from every image
    sound.rs     "Sound" menu: volume of each track in the saved file
    togif.rs     taken from a video without saving it again: the picture on screen, or a part as a GIF
  montage.rs     edit of an animation or a video, independent of its format: kept pieces, speed, crop, size, annotations, undo
  pin.rs         screenshot pinned on top (move, resize, opacity)
  preview.rs     floating preview after a capture (or a clip, a video)
  toast.rs       small discreet notification (clip saved, recording started or saved, problem)
  obsrt.rs       video engine: download of the official OBS release, fingerprint check, install, removal
  video.rs       video recorder (copy of the exe next to OBS, started by the tray): replay buffer in memory, recording
  vaudio.rs      sound of the videos, in the recorder: PC or game sound, microphone, volumes, noise filter, tracks, levels in the log
  audiodev.rs    Windows sound devices: microphones, default output, output a game plays on, no ducking
  vidctl.rs      tray side of the video: starts and stops the recorder, sends it the commands
  vidcfg.rs      video settings turned into OBS values (presets), size estimates, state shared with the menus
  vdec.rs        video decoding with the Windows decoders (Media Foundation): duration, thumbnail, player of the viewer and the video editor (picture and sound)
  vexport.rs     export of an edited video: kept frames re-encoded by Media Foundation (graphics card encoder if any), sound copied as is (AAC packets, mp4audio.rs) or re-encoded with fades, every audio track
  mp4tracks.rs   index of a saved MP4: only the first audio track (the mix) stays the one players play; duration, bitrate and size of the video (size corrected after an export)
  av1hdr.rs      AV1 headers: reads and corrects the max size announced by the sequence header (some graphics card encoders round it up)
  mp4join.rs     adds the tracks of other MP4 files to an MP4 (Windows' MP4 writer only takes one audio track)
  mp4audio.rs    copies the sound of an MP4 without decoding it: kept AAC packets written as one small MP4 per track, with the original's sample description
  vsound.rs      sound of an exported video when it was set in the editor: each track copied, silent or mixed again
  mixdown.rs     adds audio tracks up at their volumes, with a look-ahead limiter (nothing Windows-specific)
  nv12.rs        crops and shrinks NV12 pictures for a video export (averaging filter, spread over several cores)
  overlay.rs     annotations drawn once, then laid on each image of a video: in color for the preview, in NV12 for the export (fade, blur)
  stretch.rs     changes the speed of a sound without changing its pitch (WSOLA): playback speed of the video editor
  import.rs      files imported into the gallery: copied in the background with their date, WebP and BMP converted
  kinds.rs       the four types of files (capture, GIF, video, clip): how they are recognized, their folders, video to clip and back
  watched.rs     windows never to record: is one of them in front right now?
  motion.rs      "Turn off animations": durations and progress of every animation, instant when turned off
  trayui.rs      modern tray menu (window drawn by the app)
  uninstall.rs   what Shirokap leaves on the PC, and its removal when uninstalling (known files only)
  keydlg.rs      native Windows "Shortcut" window (system-style tray menu)
  editor.rs      annotation editor
  annot.rs       annotations shared by both editors: what is drawn, its rendering on pixels and on screen, tool buttons
  zoom.rs        zoom and pan in an image (viewer and editor)
  icons.rs       icons (Lucide font)
  picker.rs      color picker
  i18n.rs        languages: choice, Windows detection, dates, plurals
  i18n_table.rs  translation table (one row per text)
  gallery/
    mod.rs       application state and main loop
    grid.rs      thumbnail grid
    views.rs     viewer, comparison, statistics
    settings.rs  settings page
    quick.rs     "Quick settings" page (opens first): tiles for the most used settings, a card per section
    ui_kit.rs    themes, palettes and interface components
    palette.rs   command palette (Ctrl+K): recent commands, search in all the settings
    pace.rs      notes in the log when the window stutters, and why
    importer.rs  "Import…" button, files dropped on the window, progress
    dropfiles.rs files dropped on the window when Shirokap runs as administrator
    hotkeys.rs   hotkey recorder
    form.rs      settings rows, switches, fields, buttons
    welcome.rs   welcome screen
    keywin.rs    "Shortcut" window opened from the tray (modern style)
    uninstall_win.rs uninstall window, opened by the uninstaller (installer/Shirokap.iss) or from the settings
    video_set.rs Settings > Video page (engine, replay, quality, capture, notification)
    vplayer.rs   video playback controls in the viewer
    home.rs      "Gallery" page: animated or still logo, a button per tab
tools/
  build-icons.py rebuilds the icon font (assets/fonts/Lucide-subset.ttf)
```

### Texts and translations

Texts are written in French in the code, through `tr("…")` (or `trf("… {0} …", &[&x])` with values). Every new text needs a row in `src/i18n_table.rs`: `[French, English, Spanish, German, Chinese]`, and the size of `TABLE` at the top of that file must be updated (the build fails otherwise). A text missing from the table shows in French; an empty translation falls back to English. French and English are proofread, the other three languages have not been reviewed yet: corrections are welcome.

Before a pull request, `cargo clippy` should give no warning.

### Colors

The app has light and dark themes. For a colored text or icon, use the helpers of `src/gallery/ui_kit.rs` rather than a fixed color: `danger(ui)` for what deletes, `warn(ui)` for warnings (`warn_col(dark)` in the tray menu). They pick a shade that stays readable on both.

### Adding an icon

The icon font only holds the Lucide icons listed in `src/icons.rs`. Add a line at the end of that file (next character, icon name from [lucide.dev/icons](https://lucide.dev/icons) as a comment), then rebuild the font with Python 3 and `fonttools`:

```
npm pack lucide-static@1.81.0 && tar xzf lucide-static-1.81.0.tgz
python tools/build-icons.py package
```

### Releases

Releases are built by GitHub Actions (`.github/workflows/build.yml`): pushing a signed `vX.Y.Z` tag that matches the version in `Cargo.toml` builds the portable exe, the zip and the installer, and creates a draft release with their SHA-256.

---

## Français

Shirokap est écrit en Rust et ne fonctionne que sous Windows 10/11. Tu as trouvé un bug, ou tu veux proposer du code ? Les signalements et les pull requests sont les bienvenus. Les contributions sont acceptées sous la même licence que le projet (GPL-3.0, avec les conditions supplémentaires de [`NOTICE.md`](NOTICE.md#français)).

Pour un bug, pense à joindre le journal (Paramètres > Système > Dépannage > Ouvrir le journal). Le mieux est de cliquer sur **Sauvegarder le journal** juste après le problème : les lignes utiles sont mises de côté dans une copie datée, dans le même dossier (`shirokap-backup-<date>.log`), prête à joindre.

### Compiler

Prérequis : Windows 10/11, [Rust](https://rustup.rs) et les « Build Tools » de Visual Studio (composant C++).

```
build.bat
```

Le script compile en mode release et dépose `shirokap.exe` à la racine du projet. L'exécutable est autonome : il n'a besoin d'aucune DLL supplémentaire. Le script évite aussi que les chemins de ton PC (ton dossier utilisateur, et donc ton nom de session Windows) soient écrits dans l'exécutable.

Tu ne veux pas installer Rust ? Le workflow GitHub Actions (`.github/workflows/build.yml`) compile l'exe portable, le zip et l'installateur sur les serveurs de GitHub, avec leurs SHA-256 (onglet *Actions*, puis *Artifacts*). Pousser un tag `vX.Y.Z` qui correspond à la version de `Cargo.toml` crée aussi un brouillon de release avec ces fichiers.

### Compiler sous Linux (exécutables Windows)

L'appli ne fonctionne que sous Windows, mais tu peux aussi compiler ses fichiers Windows depuis Linux. Par exemple, sous Arch :

```
sudo pacman -S rustup mingw-w64-gcc zip
rustup default stable
rustup target add x86_64-pc-windows-gnu
./build-linux.sh
```

`dist/` contient alors `Shirokap-<version>-portable.exe`, `Shirokap-<version>-portable.zip` et `SHA256SUMS.txt`.

Pour avoir aussi l'installateur, installe Wine (`sudo pacman -S wine`), télécharge [Inno Setup 6](https://jrsoftware.org/isdl.php) et installe-le une fois dans Wine (`wine innosetup-6.x.x.exe`, options par défaut). `./build-linux.sh` crée alors aussi `Shirokap-Setup-<version>.exe`. Utilise `./build-linux.sh --no-installer` pour t'en passer.

### Installateur (optionnel)

1. Installe [Inno Setup 6](https://jrsoftware.org/isinfo.php).
2. Lance `build.bat`, puis `installer\build-installer.bat`.
3. L'installateur `Shirokap-Setup-<version>.exe` est créé dans `dist\`.

### Personnaliser le logo et le son

Remplace `logo.png`, `logo.ico` ou `beep.wav` dans `assets/` (en gardant les mêmes noms), puis relance `build.bat`. Voir `assets/README.txt`.

### Organisation du code

```
src/
  main.rs        point d'entrée : démon, galerie, zone, épingle, aperçu ou enregistrement GIF selon les arguments
  daemon.rs      icône du tray, raccourcis globaux, captures
  common.rs      configuration, enregistrement des images, journal, vérification des raccourcis, démarrage (registre ou tâche administrateur)
  capture.rs     capture d'écran (Windows.Graphics.Capture ; duplication du bureau d'abord dans un jeu en plein écran, et en secours)
  pointer.rs     pointeur de la souris dessiné sur les GIF et sur les captures qui ne l'ont pas
  ocr.rs         reconnaissance du texte d'une image (Windows.Media.Ocr, hors ligne)
  region.rs      capture de zone, vers un fichier, le presse-papiers, du texte ou un GIF (fenêtre plein écran sur l'écran choisi)
  gif.rs         enregistrement d'une zone en GIF (barre, cadre rouge, pause, prise et écriture des images)
  gifplay.rs     lecture d'un GIF animé, image par image (visionneuse, épingle, aperçu)
  mediaedit.rs   éditeur de GIF et de vidéo (couper, vitesse, recadrer, taille, frise, lecture), ouvert depuis la galerie
  mediaedit/
    gifanim.rs   le GIF dans l'éditeur : lu une fois, n'importe quelle image recomposée à la demande, le résultat écrit en GIF
    video.rs     la vidéo dans l'éditeur : moment de chaque image, image à l'arrêt et miniatures de la frise décodées à la demande
    notes.rs     mode « Annoter » de l'éditeur : outils de dessin, annotations modifiables, leurs barres sous la frise (des lignes entre lesquelles on les déplace), vitesse finale
    paint.rs     annotations d'une vidéo à l'écran : une texture chacune, le flou refait à chaque image
    sound.rs     menu « Son » : volume de chaque piste dans le fichier enregistré
    togif.rs     ce qu'on tire d'une vidéo sans la réenregistrer : l'image affichée, ou un passage en GIF
  montage.rs     montage d'une animation ou d'une vidéo, indépendant de son format : morceaux gardés, vitesse, recadrage, taille, annotations, annulation
  pin.rs         capture épinglée au premier plan (déplacer, redimensionner, opacité)
  preview.rs     aperçu flottant après une capture (ou un clip, une vidéo)
  toast.rs       petite notification discrète (clip gardé, enregistrement démarré ou terminé, problème)
  obsrt.rs       moteur vidéo : téléchargement de la version officielle d'OBS, vérification de l'empreinte, installation, suppression
  video.rs       enregistreur vidéo (copie de l'exe à côté d'OBS, lancée par le tray) : replay en mémoire, enregistrement
  vaudio.rs      son des vidéos, dans l'enregistreur : son du PC ou du jeu, micro, volumes, filtre anti-bruit, pistes, niveaux dans le journal
  audiodev.rs    appareils de son de Windows : micros, sortie par défaut, sortie où joue un jeu, pas d'atténuation
  vidctl.rs      côté tray de la vidéo : lance et arrête l'enregistreur, lui passe les commandes
  vidcfg.rs      réglages vidéo traduits pour OBS (presets), estimations de poids, état partagé avec les menus
  vdec.rs        décodage des vidéos par les décodeurs de Windows (Media Foundation) : durée, vignette, lecteur de la visionneuse et de l'éditeur vidéo (image et son)
  vexport.rs     export d'une vidéo modifiée : images gardées réencodées par Media Foundation (encodeur de la carte graphique s'il y en a un), son recopié tel quel (paquets AAC, mp4audio.rs) ou réencodé avec des fondus, toutes les pistes audio
  mp4tracks.rs   index d'un MP4 enregistré : seule la première piste audio (le mélange) reste celle que les lecteurs jouent ; durée, débit et taille de la vidéo (taille corrigée après un export)
  av1hdr.rs      en-têtes AV1 : lit et corrige la taille maximale annoncée par la description de la séquence (certains encodeurs de carte graphique l'arrondissent)
  mp4join.rs     ajoute à un MP4 les pistes d'autres MP4 (celui de Windows n'accepte qu'une piste audio)
  mp4audio.rs    recopie le son d'un MP4 sans le décoder : paquets AAC gardés écrits dans un petit MP4 par piste, avec la description d'origine
  vsound.rs      son d'une vidéo exportée quand on l'a réglé dans l'éditeur : chaque piste recopiée, silencieuse ou remélangée
  mixdown.rs     additionne des pistes audio à leurs volumes, avec une protection qui voit les crêtes d'avance (rien de propre à Windows)
  nv12.rs        recadre et réduit les images NV12 pour l'export d'une vidéo (filtre qui fait la moyenne, réparti sur plusieurs cœurs)
  overlay.rs     annotations dessinées une fois puis posées sur chaque image d'une vidéo : en couleurs pour l'aperçu, en NV12 pour l'export (fondu, flou)
  stretch.rs     change la vitesse d'un son sans changer sa hauteur (WSOLA) : vitesse de lecture de l'éditeur vidéo
  import.rs      fichiers importés dans la galerie : recopiés en arrière-plan avec leur date, WebP et BMP convertis
  kinds.rs       les quatre types de fichiers (capture, GIF, vidéo, clip) : comment on les reconnaît, leurs dossiers, vidéo en clip et inversement
  watched.rs     fenêtres à ne jamais filmer : l'une d'elles est-elle devant en ce moment ?
  motion.rs      « Désactiver les animations » : durées et avancement de chaque animation, immédiats une fois désactivées
  trayui.rs      menu moderne de l'icône du tray (fenêtre dessinée par l'appli)
  uninstall.rs   ce que Shirokap laisse sur le PC, et sa suppression quand on le désinstalle (fichiers connus seulement)
  keydlg.rs      fenêtre Windows « Raccourci » (menu du tray en style système)
  editor.rs      éditeur d'annotations
  annot.rs       annotations communes aux deux éditeurs : ce qu'on dessine, son rendu sur les pixels et à l'écran, boutons d'outils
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
    quick.rs     page « Réglages rapides » (ouverte d'abord) : tuiles des réglages les plus utilisés, une carte par rubrique
    ui_kit.rs    thèmes, palettes et composants d'interface
    palette.rs   palette de commandes (Ctrl+K) : dernières commandes, recherche dans tous les réglages
    pace.rs      note dans le journal quand la fenêtre saccade, et pourquoi
    importer.rs  bouton « Importer… », fichiers déposés sur la fenêtre, avancement
    dropfiles.rs fichiers déposés sur la fenêtre quand Shirokap tourne en tant qu'administrateur
    hotkeys.rs   enregistreur de raccourcis
    form.rs      lignes des paramètres, interrupteurs, champs, boutons
    welcome.rs   écran d'accueil
    keywin.rs    fenêtre « Raccourci » ouverte depuis le tray (style moderne)
    uninstall_win.rs fenêtre de désinstallation, ouverte par le désinstallateur (installer/Shirokap.iss) ou depuis les paramètres
    video_set.rs page Paramètres > Vidéo (moteur, replay, qualité, capture, notification)
    vplayer.rs   commandes de lecture des vidéos dans la visionneuse
    home.rs      page « Galerie » : logo animé ou fixe, un bouton par onglet
tools/
  build-icons.py reconstruit la police d'icônes (assets/fonts/Lucide-subset.ttf)
```

### Textes et traductions

Les textes sont écrits en français dans le code, via `tr("…")` (ou `trf("… {0} …", &[&x])` avec des valeurs). Chaque nouveau texte a besoin d'une ligne dans `src/i18n_table.rs` : `[français, anglais, espagnol, allemand, chinois]`, et la taille de `TABLE` en haut de ce fichier doit être mise à jour (sinon la compilation échoue). Un texte absent du tableau s'affiche en français ; une traduction vide se replie sur l'anglais. Le français et l'anglais sont relus, les trois autres langues n'ont pas encore été vérifiées : les corrections sont les bienvenues.

Avant une pull request, `cargo clippy` ne doit donner aucun avertissement.

### Couleurs

L'appli a des thèmes clairs et sombres. Pour un texte ou une icône en couleur, utilise les fonctions de `src/gallery/ui_kit.rs` plutôt qu'une couleur fixe : `danger(ui)` pour ce qui supprime, `warn(ui)` pour les avertissements (`warn_col(dark)` dans le menu du tray). Elles choisissent une teinte lisible sur les deux types de thème.

### Ajouter une icône

La police d'icônes ne contient que les icônes Lucide listées dans `src/icons.rs`. Ajoute une ligne à la fin de ce fichier (caractère suivant, nom de l'icône pris sur [lucide.dev/icons](https://lucide.dev/icons) en commentaire), puis reconstruis la police avec Python 3 et `fonttools` :

```
npm pack lucide-static@1.81.0 && tar xzf lucide-static-1.81.0.tgz
python tools/build-icons.py package
```

### Releases

Les releases sont compilées par GitHub Actions (`.github/workflows/build.yml`) : pousser un tag signé `vX.Y.Z` qui correspond à la version de `Cargo.toml` compile l'exe portable, le zip et l'installateur, et crée un brouillon de release avec leurs SHA-256.
