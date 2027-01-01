# Changelog · Historique des versions

[English](#english) · [Français](#français)

## English

### 1.6.4 — January 2027

- All the texts were proofread, in the app (in its five languages) and in the project's documents: simpler, more natural sentences.
- In the video and GIF editor, the annotation tools show their names when the window is wide enough.
- *Quick settings* has three more tiles when video is on: video quality, clip length, and copying the file of a clip or a recording. The tiles are also spread more evenly in a wide window.
- The command palette (Ctrl+K) can start or stop a recording, save a clip and import your settings.
- If a large OBS log is left over from the bug fixed in 1.6.3 and you no longer use video, Shirokap offers once to delete it.
- Fix: icons are properly centered everywhere (they sat slightly too high, like the magnifier in the search field), and in the settings, each text is now level with its control.
- Fix: sliders no longer move sideways when the number next to them gets longer (99 to 100) or when you type it: volumes, JPEG quality, video editing, annotations and color picker.
- Fix: in the gallery, typing in the search field no longer pushes the buttons next to it. The selection bar and the import window also keep their width when their numbers change.
- Fix: the progress bar of the video player no longer moves every second with the elapsed time.
- Fix: in the video and GIF editor, the other buttons no longer shake while you adjust the size, sound or speed from its menu, and the play buttons no longer move when the time reaches 10 minutes.
- Fix: in the editors, the picture no longer changes size when you enter or leave *Annotate*, pick another tool or type a text.
- Fix: in the annotation editors (images, videos and GIFs), choosing a shape no longer pushes the other tools: the button now shows the chosen shape instead of its icon.

### 1.6.3 — December 2026

**Important update, strongly recommended if you use video** (replay buffer or recordings).

- **Major fix, mostly for video: in some specific cases, the logs grew extremely fast, before your eyes.** When the video engine lost access to the screen, it wrote an error for every image, in both logs: about 120 lines per second and more than 100 MB in two hours. Shirokap kept writing to the disk non-stop and could end up filling it, and the useful lines of its log were lost. A line that keeps coming back is now counted instead of written again.
- The OBS log now has a size limit, like Shirokap's: past 512 KB it starts over, and a single older version is kept.
- Fix: the picture could stay frozen in clips and videos, until the next start of the replay buffer or the recording. It could happen after entering or leaving a fullscreen game: Windows took the screen back from the video engine, which never opened it again. Shirokap now notices it and opens the screen again by itself, in about a second.
- Fix: choosing the CPU, then going back to the GPU (*Settings > Video*), no longer changes the HEVC or AV1 format to H.264.
- Fix: on a screen with HDR turned on, clips and videos no longer look darker than the screen. The *Normal colors in HDR (force SDR)* option (*Settings > Video*, on by default) can be turned off to keep the details of very bright lights instead.
- Renaming a file now selects its whole name: just type the new one.

### 1.6.2 — December 2026

- **Fix: video could run on another graphics card than the chosen one**, without a word and until the next restart, when the NVIDIA card was not ready yet at PC startup. Shirokap now waits for it, one minute at most. If another card or the CPU has to be used anyway, a notification says so. *Settings > Video* now shows what is really encoding, not only what was chosen, with a *Try again* button (also in the tray menu, only when it is needed).
- Clips now show their real length. When the replay memory is full, a clip is shorter than the chosen length: the notification tells you.
- New option, off by default: *Copy file* after a clip or a recording, ready to paste into a message (*Settings > Video*).
- A notification warns when less than 5 GB are left on the disk at the start of a recording; after a clip or a recording, it is added to the usual one. A recording stops and is saved before the disk is full (1 GB left). *Settings > Files* shows the free space and the size of the disk of the chosen folder.
- Three settings for recordings (*Settings > Video*): a 3, 2, 1 countdown and an automatic stop after a chosen time, both off by default; and the PC and its screen stay awake during a recording, on by default.
- New option, off by default (*Settings > System*): *Open the window at launch*. When you launch Shirokap yourself, its window opens along with the tray icon. When Windows starts, nothing changes.
- The gallery shows the total size of the selected items.
- Fix: in a small window, a long microphone name made the settings under it wider than the others.

### 1.6.1 — December 2026

- **Fix: part of the desktop was missing in clips and videos** when the screen switched to a higher resolution while the replay buffer or a recording was running. The whole screen is now always recorded. The clip or video keeps the size it had at the start: to get the new one, turn the replay buffer off and on again, or start a new recording.
- **The logs no longer show your Windows user name**, so that they can be sent as they are. *Back up the log* also hides it in the lines written by an older version.
- Two new buttons in *Settings > System*: *Report a bug* and *See the versions*. They only open a page in your browser: Shirokap still never looks for updates by itself.
- The *As administrator* option says to turn it on only if you need it.
- The gallery no longer runs a small Windows program each time it opens.

### 1.6.0 — December 2026

- **A real uninstall window**, in the colors of the app. It shows what Shirokap leaves on the PC, with its size, and lets you delete it too: settings and favorites, thumbnails and logs, video engine. Nothing is ticked at first, *Cancel* changes nothing, a last question comes before anything is removed, and captures, GIFs, videos and clips are never deleted. The *Uninstall* button of Windows opens it, and so does Settings > System > *Uninstall Shirokap*. For the portable version, this is the way to go: the window also removes the launch with Windows, and only the exe is left to delete.
- Uninstalling now closes Shirokap the way *Quit* does: a recording in progress is saved.
- **Fix: when Windows itself is in light mode**, every window of Shirokap lost its own colors and sizes; with a dark theme, titles were almost invisible.

### 1.5.6 — December 2026

- **Video presets are always sharp**: Light, Standard and Quality now only differ by picture size and frames per second; the sharpness is always "High" at least (Light and Standard were lower). Files are larger in return. Custom settings already chosen do not change.
- **Full screen really fills the screen**: in the viewer, a picture, a GIF or a video smaller than the screen (720p on a 1080p screen, for example) is enlarged instead of staying small with black borders. Nothing is distorted, and the "1" key still shows the real size.
- **New starting settings**, for a first installation and for the "Restore this section's defaults" buttons:
  - files named after the program and the date, sound after a capture, no magnifier, slideshow of 5 seconds per picture;
  - GIFs at 20 frames per second, with a countdown; their estimated size is calculated on demand;
  - videos (still off until you turn them on) with the PC sound and the microphone, each also on its own track, and no notification after a clip. The page that turns videos on now says that the microphone is recorded.
  - If you already use Shirokap, your settings do not change, and a setting missing from an older file keeps its former value: an update never turns the microphone on by itself.
- **The mouse pointer now shows in captures** of the screen, the active window and the last region (and in the timelapse). Settings > Capture > "Show the mouse pointer in captures" turns it off. It is on for everyone, also after an update. A region you select with the mouse never shows it.
- **Captures in a full-screen game are faster**, and the game's mouse pointer no longer disappears for a moment.
- **Captures in a burst no longer wait for each other**: each press takes the screen right away. Before, the next ones waited until the previous one was finished, so they came later and later. The beeps no longer queue either: a new one replaces the one playing.
- **Captures in a burst are all kept**: two captures of the same program almost at the same moment could get the same file name and overwrite each other when the name does not contain the time (which is now the default).
- **Timelapse pictures stay in order**: they are named by date and time when your file name has neither the time nor a number.
- **"Remove old items"** (Settings > Files, off by default) now says clearly that it also concerns GIFs, videos and clips. It already did; only the text changes.
- **Ctrl+R refreshes the gallery**, like the button of the same name.
- **Small details**: the Statistics page and the tray's daily counter now say "items" instead of "captures", since they count every type of file, and the tray's tooltip and counter now also take region captures, GIFs, videos and clips into account right away.

### 1.5.5 — December 2026

Small fixes only.

- **Nothing starts again when quitting**: with the replay on, "Quit" (and restarting as administrator) started a second video recorder at the last moment, which kept running for a few seconds.
- **Settings can no longer be read half-written**: they are written next to the file, then put in place at once. Another part of Shirokap reading them at that very moment could see an empty file and go back to the default settings. Same for the favorites.
- **"Quit" lets the gallery finish** a GIF or a picture being saved, and stop a video export cleanly (10 seconds at most, instead of being cut after 2).
- **A capture taken just before quitting is no longer lost**: Shirokap waits until it is saved.

### 1.5.4 — December 2026

- **One folder per type**: captures, GIFs, videos and clips now each go into their own folder (`Captures`, `GIF`, `Videos`, `Clips`) inside the captures folder; subfolders by window or by month are made inside. The files already in the main folder are sorted the first time the gallery opens, with their date, favorites and thumbnails; nothing is replaced and existing subfolders are left alone. If you chose another folder than Shirokap's own, it may hold files of yours: nothing moves by itself, a "Sort" button is offered. Settings > Files > "One folder per type" turns it off.
- **Turn a video into a clip, or a clip into a video**: right-click in the gallery, or the selection bar for several files at once. The file goes to the other tab (and folder); nothing is encoded again, its date does not change, and "Undo" puts it back.
- **The "Photos" tab is now "Captures"**, like the rest of the app.
- **Thumbnails are no longer stretched**: a vertical video, a square or a long region shows whole, on a blurred background; pictures close to 16:9 fill the card.
- **Import everything into the gallery**: images, GIFs, videos and clips, with the new "Import…" button (also in the command palette) or by dropping the files on the window, whatever page is open. Until now only PNG, JPEG and GIF files could be dropped, and only on the gallery. WebP and BMP images are converted to PNG, an animated WebP to a GIF. A clip stays a clip.
  - The files are copied in the background, with the progress and "Cancel" for large ones; the originals stay where they are. Each copy keeps the date of its original: the gallery selects the imported files and scrolls to them. A file already imported is not copied twice.
  - Dropping files on the window now also works when Shirokap runs as administrator (Windows blocked it).
  - "Remove old captures" now counts from the day a file arrived in the folder: an old image just imported is not moved to the Recycle Bin the next day.
- **Video editor: "Keep the picture shown"** ("…" menu) saves the picture on screen as a screenshot, in the video's resolution, with the crop and the annotations.
- **Video editor: "Export as GIF…"** ("…" menu): the piece selected on the timeline, or the whole edit, up to 60 seconds, with the crop, the annotations and the final speed. You choose the width (up to that of the video) and the frames per second, and the window shows roughly how big the file will be. The colors are chosen with care (a red arrow stays red on a green landscape). The editor stays open in both cases, with your edit.
- **No more leftover `.shirokap-export-….part` files** in the captures folder: work files of a video export that was cut short (gallery closed in the middle, crash, PC turned off). Closing the gallery now stops an export properly, and the leftovers are removed when Shirokap or the gallery starts.
- **Videos filmed with a phone held upright show upright** (viewer, thumbnails, editor, export): they carry a rotation that was not taken into account.
- **Task Manager shows "Shirokap"**, without the description after it.
- **Messages about the Recycle Bin say "items"** instead of "captures": a selection can hold several types of files.

### 1.5.3 — December 2026

- **Video editor**, for videos and clips: "Edit" in the viewer, or "Edit video" in the gallery's right-click menu. It works like the GIF editor: the whole video on a timeline with thumbnails, cut at the playhead (S), remove the chosen piece (Del), drag its edges, removed parts stay visible to get them back, zoom (Ctrl + wheel, + / −), frame by frame (← →), 5 seconds back or forward in the edit, from one kept piece to the next (« » buttons, J / L), undo / redo. Playback with sound skips the removed parts, and keeps going when you jump to the start or click / drag the playhead on the timeline (it pauses while dragging and plays on from where you let go). No estimated size for a video: the size of a re-encoded video depends too much on the encoder to be guessed well, so the editor only shows the size of the video being edited.
  - **Saving**: "Save" writes an edited copy next to the original (name_edit.mp4), "More > Replace the original" replaces it after confirmation. Only the kept frames are written, to the frame, at the same quality as the original (same bitrate), with the graphics card's encoder when there is one; the sound is cut to the sample with a short fade at each cut. All the audio tracks are kept (mix, PC sound, mic), and an edited clip stays a clip. If the original is in HEVC or AV1 and this PC can encode it, a window offers that format or H.264 (plays everywhere). A progress window shows the time left, with "Cancel"; the original is never touched if the export fails or is canceled.
  - **Crop, size and final speed**: "Crop" and "Size" in the video editor's bar, "Final speed" in "Annotate" as for GIFs. Size: 1080p, 720p or 480p (those smaller than the cropped picture), 100/75/50/25 % or a width in pixels. Final speed from ×0.25 to ×4: slowed down, each image stays longer; sped up, the video keeps its frame rate (60 frames per second stay 60, the others are skipped); the sound keeps its pitch (no high or deep voices), and the speed menu warns that it gets choppy above ×2 or below ×0.5. The preview plays at the final speed (until the playback speed is changed, see below). The playback bar also has the audio tracks button, as in the viewer: mix, PC sound and microphone with separate tracks, each with its volume, to listen while editing (the file keeps all its tracks). The exported picture is cut and shrunk by Shirokap (an averaging filter, no jagged edges or flicker), always in even sizes as encoders want, and the bitrate follows the size of the picture and the speed (a 720p export is smaller).
  - **Annotations on videos**: "Annotate" has the same tools as for GIFs (pen, shapes, highlighter, blur, text, numbered steps), each annotation staying an object you can pick, move and change. A new one shows for 3 seconds from the image on screen; its bar under the timeline changes when. **Fade** (a button, off at first) makes the chosen annotation appear and disappear smoothly, in a quarter of a second; a blur never fades, it would show what it hides. The preview is what gets written: lines are smoothed, what is behind a blur is blurred with it, and the blur's squares grow with videos larger than 1080p so that text stays unreadable.
  - **Sound of the saved file** ("Sound" in the bar): the volume of each track from 0 to 200%, or off. With separate tracks, you set the PC sound and the microphone: the mix (the track played everywhere) is made again from them, and the separate tracks stay in the file, at the same volumes; a muted track becomes silent there. Above 100%, a protection lowers the loudest moments just in time so that nothing distorts. Only what changes is encoded again: muting the microphone copies the PC sound as is. You hear the result right away; the headphones in the playback bar stay a choice of what to listen to, and whichever was set last counts. A track muted this way is shown as "muted on export" when the saved file is opened again (viewer and editor), and a video left without any sound says so.
- **Ready-made formats for cropping** (GIF and video editors): "Free", 16:9, 9:16 (vertical, for phones), 1:1 and 4:3 above the picture. A format gives the largest rectangle of that shape where the rectangle was; dragging a corner then keeps the shape (the opposite corner stays put), dragging an edge makes the other side follow, centered. A handle is now picked where the button was pressed (it was sometimes missed and the rectangle moved instead).
- **Playback speed in the viewer** for videos, clips and animated GIFs: a "×1" button in the playback bar (×0.25 to ×2), kept from one file to the next while the viewer stays open (it is back to ×1 the next time). The file keeps its speed; the sound follows without getting higher or lower.
- **Picture and sound stay together at high playback speeds** (viewer and editors): when decoding could not keep up (a video with many frames per second played at ×2 or more), the picture fell further and further behind the sound until a pause. Images already overtaken are now skipped, and a picture more than a second late jumps ahead. The sound also started late after a speed change (the time taken to restart it, plus the sound card's delay, multiplied by the speed); it now starts in step, and a burst of speed changes restarts it only once. After a move during playback (or a resume), the clock and the sound now wait for the first image: they used to run on while it was being decoded from the keyframe before, and the picture then froze to catch up, the longer the faster the speed. In the editor, resuming on the image where playback stopped continues from there, without going back to the keyframe.
- **Smoother playback** (viewer and editors), mostly for videos at 120 frames per second: any image arriving slightly late was dropped, which made a small jerk several times per video. A slightly late image is now shown, more images are decoded ahead, and when decoding really falls behind it catches up by showing every other image. Played faster than a screen can show, a video is thinned out evenly.
- **No more small move after a click in the playback bar while paused**: with a video at 120 frames per second, the two or three images around the click were shown one after the other. Only the image at the click shows now. In the video editor, pausing also stays exactly on the image you see (it could go back by one).
- **Text keeps its size while you type or move it** (images, GIFs and videos): the preview was a quarter smaller than the result, and had no shadow; the numbers of steps too. The result itself does not change.
- **Clearer playback speed menu**: a real title with its icon, and the current speed always in the list, even one set by the final speed (×0.9…).
- **Browsers and Windows' own snipping tool are no longer targeted by game capture** when they are fullscreen: it tried to attach to them over and over. They are recorded by the screen capture, as before. Browsers are the ones declared to Windows.
- **The log says why the window stutters**, when it does: the app's own work, its drawing, or the wait for the display (graphics driver, screen).
- **A recording starts when you press the button** (or the shortcut): with the replay buffer on, it shared the replay's encoder and waited for its next keyframe (one every 2 seconds), so up to 2 s were missing at the start. With an encoder on the graphics card, the recording now gets its own, which starts at once (the replay is not touched, the quality is the same). With the CPU encoder, it still shares the replay's: two encodings at once would double the processor's work.
- **A clip has the length you chose**: 2 minutes gave 1:58 to 2:00, because a video can only start on a keyframe (one every 2 seconds) and the replay buffer dropped the whole block that went past. The replay now makes one every second and keeps one more block: a clip lasts the chosen length and less than a second more, for clips a few percent larger. Recordings do not change.
- **Windows never to record or clip** (Privacy): the list of sensitive windows only applied to screenshots, text, timelapse and the start of a GIF; recordings and clips ignored it. They now have their own list: as long as the title of the active window contains one of its words, the picture of the video is black; the sound goes on, unless you choose to mute it too (off by default). The replay buffer hides it as it goes, so a clip saved a minute later does not show the window either, and its title is not used to name the file. The picture comes back when another window takes over, not under Alt+Tab or the taskbar. Only the active window counts, and an image or two may get through when it opens (see the README). If you already had a list, its words are copied to the new one.
- **A GIF no longer shows a window from the list** opened while it is being recorded: the picture stays frozen meanwhile. Before, only the start of the GIF was checked.
- **The gallery keeps its size when the tray opens a page in it**: maximized, or snapped to a side of the screen, it went back to its starting size.
- **Examples in the settings' text fields are gray**: in the color of real text, they looked already filled in.
- **All the app's texts reread, in its five languages**: a few mistakes, unclear sentences and words that changed from one page to another are fixed.
- **The right duration on a recording's thumbnail**: a recording that took the name of one renamed in the meantime showed the old one's duration until it was renamed. The gallery now reads the thumbnail and the duration again when a file under the same name changes.
- **Same duration everywhere for a video**: the thumbnail, the header, the viewer's playback bar and the floating preview count it like Windows, without the second under way (2:00 for 120.8 s; some rounded it up, others not).
- **Undo and redo easier to see** in the editor: a larger icon that stands out on every theme, still visible when there is nothing to undo.
- **"Annotate" starts with the "Select" tool** (GIF and video editors), to pick and move what is there, instead of the arrow.
- **"Cut" above the timeline cuts at the playhead**: clicking the bubble also moved the playhead under it first, so the cut landed a little further (GIF editor too).
- **Annotation bars you place yourself** (GIF and video editors): each annotation keeps its own row under the timeline. Drag a bar left or right to change when it shows, up or down to change its row; dropped on a row where it would overlap another one, a new row is inserted there and the others move down. Rows never rearrange themselves, an empty row disappears, and all the rows are shown (past four, a scroll bar on the right, or the wheel). The place of four rows is always kept under the timeline, so the picture no longer shrinks and the bottom no longer moves when a row is added (empty, it says that the annotations will show there). The rows are layers: the top one is drawn in front. A new annotation goes on top, in front of the others. Until now the rows were rebuilt after every change, and past four of them some were hidden.
- **More room for the picture in the GIF and video editors**: the duration, number of images and size of the result now sit left of the playback buttons, and the size right of them (GIF: original → estimated, with "Calculate"; video: the size of the video being edited), instead of on a line of their own below. Shorter when the window is narrow (the details on hover); the result of the last save, or its failure, shows under the duration.
- **Playback speed in the editor** (×0.25 to ×2, button next to the time): to watch faster or slower without changing the file; for a video, the sound follows without getting higher or lower. The speed of the saved GIF moves to "Annotate", as "Final speed", with what it changes. Changing the final speed also sets the playback speed (the preview plays at it); the playback speed chosen afterwards replaces it: whichever of the two was set last counts. The time in the playback bar follows that speed, so it moves like a clock (a 2-minute clip at ×1 shows 2:00, at final speed ×3 0:40); the length of the saved file stays on the left.
- **The custom accent color button arrives with the other colors** on the Appearance page (it was there straight away), grows when hovered and gets a ring when it is the chosen color.
- **Saved edits of a clip or a video: a sharp first image, the right size, lighter sound**: the graphics card's encoder starts "cold": when the original had a low average bitrate (still desktop recorded at constant quality), it gave the very first image a handful of bytes (3.8 KB instead of about 50), so it showed very blurry for a dozen images, while the following keyframes were fine. For that first image only, the encoder now gets the bitrate of a sharp video of that size, then the aimed bitrate again (checked; if an encoder kept the higher one, the export runs again without it). Same at each cut: the picture changes at once there, and the first image after it was very blurry for a moment; it is now a keyframe with the same higher bitrate. The aimed bitrate also follows the original more closely for very still videos (no longer raised to 500 kb/s). The file announces the real size of its pictures again: the graphics card's AV1 encoder wrote a rounded size (1920 × 1088) in the file and in the video's headers, while each picture is 1920 × 1080, so the file's properties showed 1088 and some players stretched the picture slightly. Both are corrected after the export (a few bytes; only when every picture gives its own size, the pictures themselves are untouched). And the sound is no longer re-encoded at 192 kb/s per track (which made the edited clip larger than the original).
- **The sound of an edited clip or video is copied as is**: when it is not changed (normal speed), its AAC packets (about 21 ms each) are kept or removed without being decoded, like FFmpeg's stream copy. No quality loss at all, and the same size as the original. Each track is written by Shirokap itself, with the original's description of the sound byte for byte (going through Windows' MP4 writer gave an unreadable sound on some PCs: the export then ran a second time, with the sound re-encoded). The sound is cut to the nearest packet (at most about 10 ms from the picture, without drifting from cut to cut). When it has to be re-encoded (or if Windows cannot play the result's sound, checked after writing; a check that also fails on the original says nothing and is ignored), each track gets a bitrate close to the original's (96 kb/s for a usual clip) and a 5 ms fade at each cut, as before.
- **The capture you leave in the viewer flies back to its thumbnail every time**: after a save in an editor (one more file in the list) or after moving to a capture further away, it faded out on the spot; the grid now scrolls to its thumbnail if needed and the image lands there (photos, GIFs, videos and clips).
- **Canceling a video export can no longer stay stuck**: if Windows does not hand back within 4 seconds, the editor stops waiting, and the export, if it finishes later, sees that it was canceled and changes nothing (the original stays in place). The log also notes each step of the end of an export.
- **A recording stopped right after it started is no longer broken**: it now lasts at least 2 seconds (before that, the encoder had not written anything yet and the file could not be read: no thumbnail, an error in the viewer and the editor). If a short recording still cannot be read, it is not kept and a notification says so.
- **"Pause shortcuts" really pauses all of them** (tray menu, both styles, and command palette): the keys are released, so other programs (a game…) get them back, until shortcuts are resumed. Until now they stayed taken by Shirokap, which just ignored them.
- **"中文" shows in the language list of the welcome page** even when another language is chosen (it showed as squares: the Chinese font was not loaded there).
- **The right edge of a piece no longer jitters** while you drag it with the mouse still: it snapped to the playhead, which follows it one frame behind.
- **"Quick settings" page**, the first one when you open the settings (from the menu, the tray or the command palette): the settings changed most often as tiles you click (clipboard, floating preview, beep, icon flash, magnifier, format, delay, screen, subfolders; replay buffer, PC sound, mic, video preview and notification, noise reduction; theme and language), then a card for each section. Hovering a tile shows the full name of the setting and where it lives. As on the other pages, "Save" applies the changes.
- **Command palette (Ctrl+K) reorganized**: the last commands you ran come first ("Recent", kept from one opening to the next), then the groups by use: Go to, Settings, Gallery, Display, Captures. Every setting can now be searched ("magnifier", "mic", "fps", "hevc"…): its section opens and its row lights up. The recent commands can be turned off (Appearance › Gallery): they are then no longer shown or remembered, and the list is erased. New commands, in their groups: the latest capture, GIF, video and clip (open, edit, copy, show in its folder, pin for a capture or a GIF, add to or remove from favorites, copy its path, recycle bin after the usual confirmation), the video settings (video, replay buffer, mic, floating preview, discreet notification), start the slideshow, show everything (no filter), and system (pause shortcuts, export settings, settings and logs folders, log, source code, quit). Commands show their icon only.
- **Turn off animations** (Appearance › Animations, also a tile in Quick settings; off by default): everything appears and changes at once, everywhere (pages, thumbnails, themes, menus, notifications, viewer zoom, the logo of the "Gallery" page), for a little less work for the processor and the graphics card.
- **"Still logo" is now the default** of the "Gallery" page (and comes first in its choice). The page itself is less empty: a bigger logo, bigger and more spaced buttons, and a breathing you can actually see (its halo stays above the buttons).
- **Mouse thumb buttons** go back and forward between the pages you visited (gallery tabs, "Gallery" page, statistics, settings sections), like in a web browser; in the viewer, "back" returns to the grid. They do nothing while a capture is being edited, a confirmation or a list is open, or a shortcut is being recorded.
- **The editors stay open after saving** (images, GIFs, videos and clips), with your changes: "Save" and "Replace the original" say what was written ("Saved: name_edit.mp4", "Original replaced") and you can carry on, or save again (another copy, another format). Until now, saving closed the editor and showed the file in the viewer; closing the editor now brings you back where you were (the viewer of the same capture, or the grid), without asking for confirmation if everything is saved. After "Replace the original", the editor keeps working from the original: for a video, it is set aside, hidden, next to it while the editor is open (it can still be cut differently and replaced again), then deleted when the editor closes.
- **The GIF and video editors no longer go blank after saving** until the mouse moves.

### 1.5.2 — December 2026

- **Clips no longer depend on their name**: a new clip is named like any other capture (no more ".clip" in the name) and recognized by a small mark at the end of the file (an MP4 "free" box, which players and editors ignore), which follows it when it is renamed, moved or copied. Renaming a clip, from the right-click menu or the viewer, keeps it a clip whatever the new name; older clips (name.clip.mp4) are still recognized and get the mark when renamed. Until now, a renamed clip usually lost its ".clip", became a plain video and moved from the Clips filter to the Videos one.
- **Enter confirms the rename** in the window opened from the gallery's right-click menu (it did nothing there).
- **Wording reviewed in every language**: in English, what the gallery keeps (images, GIFs, videos) is now a "capture" rather than a "screenshot" (Captures folder, Rename capture…); German uses "Design" for themes everywhere and "Betrachter" for the viewer, which also plays videos; Spanish says "replay" everywhere, like the "Replay buffer" setting; Chinese counts items rather than pictures where videos can be among them, says "split" for cutting on the timeline, and uses full-width brackets everywhere. A few phrasings are clearer (default microphone, OBS's log, floating preview of videos).

### 1.5.1 — December 2026

- **Sound in clips and videos** (Settings > Video > Sound), set live: the replay buffer carries on without starting over.
  - **PC sound**, on by default, with its volume. Option **"Game sound only"**: while a game is fullscreen on the recorded screen, only its sound is kept (no calls, music or notifications); without a game, the sound of the whole PC.
  - **Microphone**, off by default: Windows' default one or a specific microphone, its volume, and **noise reduction** (OBS's filter, on by default, can be turned off). "Microphone" is also in the tray's Settings, in the Video section (both menu styles). Opening the microphone no longer makes Windows lower or mute the other sounds (it took it for a call), neither in the recording nor in videos played meanwhile.
  - **Separate tracks** (option): on top of the mix (track 1, played everywhere), PC sound on track 2 and the microphone on track 3, to adjust them separately when editing. Only track 1 is marked as the one to play (as FFmpeg does): with every track marked, Windows' players (Media Player, Films & TV, the gallery) played the last one, the microphone alone.
  - A fullscreen game that plays on another output than Windows' default one (its own audio setting, or Windows' "App volume and device preferences") is heard anyway: that output is listened to as well while the game is there.
  - The log notes what each source picks up (15 s and 1 min after starting or after a change) and the output where the game plays, to see at once a source that only brings silence.
  - A video engine installed by 1.5.0 fetches by itself the few files added since (the noise filter, OBS's license): a few hundred KB read from the same official OBS file, each checked against its fingerprint.
- **Sound in the gallery player**: volume slider and mute button in the playback bar (M), remembered.
  - **Audio tracks**: with separate tracks, a headphones button in the playback bar picks what to hear: the mix (by default), PC sound, the microphone, or both, each with its own volume (kept from one video to the next while the gallery is open). Choosing a separate track replaces the mix; the mix comes back when none is chosen any more.
- **Start beep of a recording**: it now sounds just before the recording starts, so it no longer ends up at the beginning of the video (PC sound is recorded).
- **Game capture only hooks the game**: it now targets the fullscreen program Shirokap detects, never Shirokap itself or Windows' screens. In "any fullscreen application" mode, OBS also hooked the gallery when it was fullscreen, and its code injected into the gallery's OpenGL made it crash (in particular when jumping far in a video).
- **Viewer**: a **fullscreen** button for every capture (at the end of the zoom bar or the playback bar), and **5 s back / forward** buttons for videos, clips and animated GIFs (J / L). The bottom bar stays visible in the window; in fullscreen it hides with the pointer and the previous / next arrows when the mouse stops moving, and they come back as soon as it moves.
- **Lighter playback**: videos and animated GIFs copy each frame into the same image on the graphics card instead of creating a new one every frame (up to 60 times a second for an 8 MB image), which strained the graphics driver.
- **Tray icon**: with video on but nothing running (replay turned off), a light ring now stays on the icon; it becomes the light dot while the replay runs, and the red dot while recording. Until now, the dot disappeared as soon as the replay was turned off, as if video were off.
- **Game detection** (game capture, game sound): Windows' own fullscreen screens (Alt+Tab, Start menu…) and Shirokap are no longer taken for a game.
- **Crash log**: a crash outside Rust (in a driver, a decoder…) is now written to the log with its module, the thread and the call stack, to find the cause; prepared in advance, the report is written even when memory is damaged, and stays in place if a graphics driver installs its own crash handler.
- **Faster big jumps in videos**: after a jump far back or forward, the frames decoded only to reach the new position are no longer copied (several hundred 8 MB images for a far jump).
- **Settings > Video > Troubleshooting**, laid out like Shirokap's log in System: **OBS's log** can be opened, its folder too, saved to a dated copy (obs-backup-date.log) or cleared (with its size); the **recording test video** can be opened or deleted. Clearing and deleting ask for confirmation.
- **Licenses**: an "OBS · GPL-2.0" tab (OBS's license now comes with the video engine).

### 1.5.0 — December 2026

- **Video** (optional, Settings > Video): clips of the last few seconds and screen recordings, with the OBS Studio engine.
  - The engine is downloaded once, when you turn video on, from the official OBS releases (about 185 MB, checked against its fingerprint; about 56 MB stays on disk). It only runs during replay or a recording: the tray stays as light as before. "Remove" frees the space.
  - **Replay buffer**: the last seconds of the screen stay in memory, never on disk (15 s to 5 min, 30 s by default, with a memory limit). **Alt+F10** saves them as a clip (name.clip.mp4, in the captures folder). After a clip, the replay starts fresh (can be turned off).
  - **Recording**: **Ctrl+F10** starts and stops it. The file stays readable even if the PC stops while recording.
  - **Presets** Light (720p, 30 fps), Standard (720p, 60 fps) and Quality (1080p, 60 fps, sharper), **Custom**: encoder (GPU or CPU, and which graphics card when the PC has several), format (H.264, HEVC, AV1), sharpness, frame rate, resolution.
  - The graphics card encodes (NVIDIA, AMD or Intel), otherwise the processor. On NVIDIA, the encoder skips its extra passes so a game that keeps the graphics card busy doesn't make frames skip.
  - No sound yet: videos and clips have a silent audio track for now. Sound (PC audio, and the microphone if you want) comes in 1.5.1.
  - Optional **game capture** (injection), for fullscreen or borderless games that come out black or frozen when the screen is recorded. It only takes over while the game is fullscreen in the foreground; the rest of the time (desktop, another window, game in a window) the screen is recorded as is. With a warning: some anti-cheats may block or flag it.
  - **Screen to record**: the main one, the one under the mouse, or a specific screen picked by its name. With game capture, a 4:3 game is **stretched to 16:9** instead of getting black bars (can be turned off).
  - Tray icon: a small dot while the replay runs, a red dot while recording. "Video" menu in the tray (both styles): save a clip, start / stop recording, replay buffer. "Video capture" in the tray's Settings turns video on or off, and "Floating preview for videos" and "Discreet notification" are there too. In the modern menu, the big tiles are Screen, Region, **Record** (red **Stop** with the time while recording) and **Clip** with video on, Screen, Region, **OCR** and **GIF** without.
  - **Discreet notification** at the top of the screen after a clip or a recording (can be turned off), and an optional **floating preview** for clips and videos, separate from the one for captures and GIFs (Copy, Play, Folder, Delete). With "Sound" on, clips and the start and end of a recording have their own sounds, distinct from the screenshot beep.
- **Gallery tabs**: the side menu shows, under "Gallery", one tab per type, each with its count: All, Photos, GIF, Videos, Clips (in place of the type menu). A small arrow button folds or unfolds them. The tab is remembered.
- **"Gallery" page**: clicking "Gallery" itself shows the Shirokap logo in the theme colors, **gently breathing** or **still** (Settings > Appearance), with a button for each tab below it. The animation only runs while the window is in front, at 30 frames per second at most. An empty tab explains how to fill it, with a button to do it (Region → GIF, start recording, video settings). Also in the command palette (Ctrl+K).
  - **In the gallery**: clips and recordings show with their duration (and a "Clip" tag for clips). The viewer plays them (Windows decoders, nothing to download): play / pause (Space or a click on the video), progress bar to drag, time. Copy, rename, favorite, Recycle Bin as for a screenshot.
- Two new shortcuts in Settings > Shortcuts > Video, only taken once video is turned on.

### 1.4.6 — December 2026

- **Annotations on GIFs**: "Annotate" in the GIF editor swaps the toolbar for the tools of the annotation editor (pen, shapes and arrows, highlighter, blur, text, numbered steps), with their color and size; "Done" (or Esc) goes back.
  - Each annotation stays editable: with "Select", click it to move it, drag its handles (corners of a rectangle, ends of an arrow), change its color or size, double-click a text to edit it, Del to remove it. Undo / Redo work as for the rest of the edit.
  - An annotation is shown on the whole GIF by default. Under the timeline, each one has its bar: drag its ends to choose the part where it is shown (they snap to the playhead and the cuts), or drag the bar to move that part. Clicking a bar selects the annotation. As in any app, a click on empty space (around the image, in the toolbar, next to the bars…) deselects it and validates a text being typed. Hovering a bar shows what it is and when it is shown, even when the bar is too short for its name.
  - During playback, the selected annotation loses its frame and handles: you see the result as it will be saved.
  - The preview shows the annotations exactly as they will be saved, blur included.
- **Lighter in memory**: the GIF editor keeps the frames compressed, as in the file, and only decompresses the one it shows: about 5 to 10 times less memory, and large GIFs that used to be refused now open. The annotation editor keeps one copy less of the image.
- **Closing with unsaved changes asks first**: "Close" in the GIF editor and the annotation editor now asks for confirmation when there are changes that haven't been saved, instead of losing them in one click.
- **Gallery**: the type menu (All / Images / GIF) shows, next to its name, the number of captures of the chosen type.
- **Estimated size on demand**: new setting "Automatic estimated size" (Settings > Capture > Animated GIF, on by default). Off, the GIF editor shows a "Calculate" button instead of recalculating the size in the background after each change.

### 1.4.5 — December 2026

- **GIF editor** (replaces the cut tool of 1.4.4): "Edit" in the viewer, "Edit the GIF" in the right-click menu, or "Edit" in the floating preview right after a recording. A toolbar at the top, like the annotation editor:
  - **Trim and cut, like a video editor**: the timeline shows the whole GIF. The selected piece has two handles: drag them to trim its start or end. "Cut", next to the playhead, (or S) splits the piece there; each cut shows as a clear bar between the two pieces. "Delete" (Del) removes the selected piece. Removed parts stay visible on the timeline, grayed and hatched: drag a handle back over them to recover them. The saved GIF goes straight from one kept piece to the next.
  - **Speed** from ×0.25 to ×4, with a slider or an exact value.
  - **Crop**: draw the part to keep on the image and adjust it with its handles; "Apply" (Enter) or "Cancel" (Esc).
  - **Size**: 100, 75, 50 or 25 %, or a width in pixels (the height follows).
  - **Undo / Redo** (Ctrl+Z, Ctrl+Y), for every change.
  - Under the GIF: playback buttons, then the duration, number of frames and output size, and the **file size**: original → estimated after the changes.
  - **Timeline with thumbnails** and, under it, a ruler with one mark per frame and the time. Click or drag to move the playhead, or grab its handle above the timeline (it snaps to the edges of the pieces, and handles snap to the playhead), Ctrl + wheel or + / − to zoom, the wheel to scroll. Space plays or pauses (removed parts are skipped), ← and → move frame by frame, Home and End go to the first and last kept frames.
  - "Save" writes a copy (name_edit.gif); "More… > Replace the original" overwrites it after confirmation.
- **Gallery filter by type**: a single "All / Images / GIF" menu next to the folders, with the number of each. It combines with the folder, favorites and search, and is remembered. It only shows when the gallery has both images and GIFs.
- **Slideshow**: a GIF stays on screen until its animation has finished, even if it lasts longer than the slideshow delay. Can be turned off: "Let GIFs finish" in Settings > Appearance > Viewer.

### 1.4.4 — December 2026

- **Cut a GIF**: keep only part of a GIF, for example to remove the click on "Stop" at the end. In the gallery: "Cut" in the viewer (in place of "Annotate"), "Cut the GIF" in the right-click menu, or "Cut" in the floating preview right after a recording. Under the GIF, playback buttons: start of the kept part, previous frame, play/pause (loops the kept part, Space), next frame (← →), end of the kept part, with the current time. Below, a timeline shows the kept part between two handles to drag; "Start here" and "End here" set them at the frame shown. "Save" writes a copy (name_edit.gif), "More… > Replace the original" overwrites it after confirmation.
- **Pause during a GIF recording**: a pause button in the recording bar; paused time is not recorded and does not count in the 60 seconds.
- **Countdown before a GIF recording** (Settings > Capture > Animated GIF, off by default): 3 seconds to get ready, shown in the bar.
- **Moving the exe while Shirokap is running** (portable version): the tray and the gallery kept failing to open, because Shirokap kept relaunching its parts from the old location. It now follows the exe where it is. Starting the exe again while Shirokap is running opens its gallery.
- **Notice when the administrator task starts another Shirokap** (exe moved, or another version kept elsewhere): instead of opening Settings > System, Shirokap starts in the tray as usual, and a notice appears at the top right of the gallery when it is opened, whatever the page, once per location of the exe. "Update and restart" points the task to this exe (Windows asks for confirmation) and restarts Shirokap as administrator; the cross closes it, and the setting stays in Settings > System > Startup. It does not block anything. In the tray (both menu styles), "Start as administrator" is then unchecked and marked as needing an update: checking it updates the task and restarts Shirokap as administrator; the modern menu also shows "Update and restart" with an "exe moved" tag.
- Fix: the message shown when the administrator task starts another Shirokap, and the setting that points the task to this exe, showed "{}" instead of the exe's path.

### 1.4.3 — December 2026

- **Region → GIF**: record a region of the screen as an animated GIF (hotkey Ctrl+Shift+F11, or the tray: Capture > Region → GIF). A small bar next to the region shows the duration, with Stop and ✕ (cancel); a red frame shows what is recorded. Neither appears in the GIF. Pressing the same hotkey again also stops, and the tray entry becomes "Stop the GIF and save it" during a recording. A recording lasts 60 seconds at most. The GIF is saved like a screenshot (folder, name, thumbnail, beep, preview); "Copy to clipboard" copies it as a file, so it stays animated when pasted in a chat or an email. Settings > Capture > Animated GIF: frames per second (10, 15, 20 or 25) and whether the mouse pointer appears. Only the parts that change are stored, so a GIF of an interface stays small.
- **GIFs everywhere**: the gallery lists GIFs with a "GIF" tag, and plays them in the viewer and the slideshow. A pinned GIF and the floating preview of a GIF are animated too. Copy (button, menu, Ctrl+C on a pin, last screenshot from the tray) copies a GIF as a file. The built-in annotation editor is not offered for GIFs (the animation would be lost). GIFs dropped onto the gallery are imported.
- **Pinned screenshot**: Ctrl + wheel changes its opacity (20 % to 100 %), to lay it over another app like a tracing sheet. The wheel now zooms around the mouse pointer, like a double-click. Ctrl+C copies the pinned image.
- **Start as administrator with the portable version**: if the scheduled task starts another Shirokap (the exe was moved, or a new version was downloaded elsewhere), Shirokap no longer hands over to it. It runs without administrator rights and opens Settings > System once, where "Update" points the task to this exe (Windows asks for confirmation). If the other Shirokap is already running as administrator, a message says so instead of silently doing nothing. After "Restart as administrator", the settings reopen on the System page.

### 1.4.2 — December 2026

- **Start as administrator** (Settings > System > Startup, under "Start with Windows"): hotkeys then also work over apps running as administrator (Task Manager, some games). Shirokap starts at logon through a scheduled task: Windows asks for confirmation once, when you turn it on, then no longer at startup. Launching Shirokap from the Start menu goes through the same task. A button restarts Shirokap as administrator right away. Also in the tray (Settings > Start as administrator, both menu styles): turning it on there restarts Shirokap as administrator once Windows has confirmed. Drag and drop from Explorer into the gallery does not work in this mode (Windows protection). Turning the option off, or uninstalling, removes the task (Windows asks for confirmation).
- **Resize a pinned screenshot** by dragging its edges or corners (it keeps its proportions), with the wheel as before, or with + and − in steps (Ctrl works too). Double-click: actual size (100 %), again: back to the starting size; 1 and 0 do the same. The size in % shows for a moment, and a small grip appears in the corner on hover.
- The size limits of a pinned screenshot now follow its actual size (10 % to 400 %), whatever the Windows display scale.

### 1.4.1 — December 2026

- **Magnifier while selecting a region**: the pixels around the mouse, magnified, with the position and the color of the pixel under it. The arrow keys move the mouse by one pixel (Shift: 10) for a pixel-perfect selection. Can be turned off in Settings > Capture or from the tray (Settings > Magnifier while selecting).
- The size of the selection is shown on a dark label, readable on any background.
- **File names**: new variables {app} (program of the active window, e.g. "chrome"), {year}, {month} and {day}.
- **Subfolders by month** ("2026-12"), next to the existing subfolders by window: Settings > Files > Subfolders, or the tray (Settings > Subfolders: None / Window / Month).

### 1.4.0 — December 2026

- **Text from a region (OCR)**: select a region, its text is copied to the clipboard. It uses the text recognition built into Windows: offline, nothing is sent anywhere. New hotkey (Ctrl+F11 by default), also in the tray (Capture > Region → text) and in Settings > Shortcuts.
- **Crop in the editor**: new Crop tool, undone with Ctrl+Z like the rest; what you draw afterwards stays in place.
- **Floating preview after a capture** (off by default, Settings > Capture or tray > Settings): a thumbnail shows for a few seconds in the bottom-right corner, with Copy, Annotate, Pin and Delete. It does not take the focus, pauses while the mouse is over it, and is left out of the following screenshots.

### 1.3.5 — December 2026

- New `NOTICE.md`: additional terms allowed by section 7 of the GPL-3.0. Copies must keep the credit "original author: Saishiiro" and the link to the original project; modified versions must say so and use another name and logo. The license is still the GPL-3.0. The About section and the licenses window show it, and the installer includes it.

### 1.3.4 — December 2026

- Screenshots over fullscreen games: Shirokap uses its own screen capture, which skips the first image Windows hands over when a fullscreen app is in front and falls back to desktop duplication if needed. Some fullscreen OpenGL games can still show a frozen image: turn on their compatibility option if they have one, or switch them to borderless or windowed mode.
- Fix: a screenshot could appear in the gallery with a gray thumbnail if the gallery read it while it was still being written. Images are now written under a temporary name and renamed once complete; their thumbnail is created first.
- The background program gives the memory used by a capture back to Windows right after it, instead of keeping that peak.
- Everything that deletes (Recycle Bin in the selection bar, on thumbnails and in the tray menu) is now shown in red, in a shade that stays readable on light and dark themes. Warnings (hotkey already in use, single key, "Paused"), notification icons and the viewer's favorite star get the same treatment.

### 1.3.3 — December 2026

- A hotkey taken by another program is now flagged: "already in use" in the tray Shortcuts submenu (both menu styles), a warning in Settings > Shortcuts and in the shortcut window, checked as you type. The log gives the exact reason.
- Settings > Shortcuts explains why hotkeys don't work while an app running as administrator is in front.
- Modern tray menu: changing a setting (format, resolution, screen, delay, timelapse interval, after-capture switches, start with Windows, pause shortcuts, timelapse on/off) no longer closes the menu, so several can be changed in a row. Language and menu style still close it, like actions.
- The highlight of one-row choices (tray menu and Settings) slides smoothly to the new choice, and the text color follows it. Tray menu switches now slide too.
- The tray icon tooltip shows when the last screenshot was taken ("Last screenshot: 5 min ago").
- Settings > System > Troubleshooting: "Back up the log" moves the current log into a dated copy in the same folder (only one kept) and starts a fresh one, handy for bug reports; "Clear the log" (red, with a confirmation) shows its current size.
- Tray menu > Folders: new "Logs folder" entry (both menu styles).
- Settings > Capture: the timelapse interval − / + buttons now go 1 s at a time (Shift: 10 s) instead of 5 s; any value from 5 s to 1 h can still be typed.

### 1.3.2 — November 2026

The tray now works on its own, without opening the gallery.

- "Quick settings" becomes "Settings": format, resolution, screen, delay and timelapse interval as one-row choices, the after-capture switches, changing the screenshots folder, start with Windows, language and menu style (modern or system).
- New "Shortcuts" submenu: click a shortcut to change it in a small window that listens for keys right away (a plain Windows window when the menu uses the system style).
- The delayed captures of the menu use the chosen delay.
- Windows opened from the tray (gallery, settings, shortcut) now come up in front of the others; "Open gallery" goes back to the Gallery tab of an open window.
- An open gallery picks up the settings changed from the tray, without losing its own unsaved changes.

### 1.3.1 — November 2026

- Real efficiency mode: pinned screenshots and the gallery in the background now show the Task Manager leaf (low priority + power saving), and get full speed back as soon as you click them. The tray process stays at normal priority so hotkeys remain instant during games.
- The GitHub build now makes the portable exe, the zip and the installer with their SHA-256, and prepares a draft release when a version tag is pushed.
- `tools/build-icons.py` rebuilds the icon font; the README explains how to add an icon.
- Code cleanup (no visible change).

### 1.3.0 — November 2026

A redesign of the whole interface: floating panels, named buttons, more information and fewer mistakes.

**New look**
- Floating rounded panels, pill navigation with the logo, a command bar ("Search for a command… Ctrl K") at the top of every page, and a "Save" pill that stays at the bottom of the window when settings change.
- New Shirokap theme, in the mauve of the logo with a white accent (18 themes).
- On first launch the theme follows Windows: Light or Dark.
- Narrow windows: the side menu folds by itself and toolbars wrap instead of overflowing.

**Gallery**
- New toolbar (search, sort, thumbnail size, folder and favorite chips) and a floating bar for the selection (compare, copy, export, favorite, Recycle Bin).
- Viewer: file name and details at the top, named buttons, round previous / next buttons, image in an inset panel, rename field validated with Enter.
- Slideshow: progress pill in the top bar (in full screen it shows when the mouse moves, like the zoom bar), and an adjustable time per image (Settings > Appearance > Viewer).
- Comparison: divider with a round handle, A and B labels, swap button.

**Statistics**
- Tiles for captures, space used, favorites, oldest and largest screenshot.
- Panels that fill the page: last 7 days, folders, an activity calendar with the current and best streaks, and capture hours.

**Safer**
- Shirokap asks for confirmation before anything goes to the Recycle Bin (selection, thumbnail button, right-click, viewer).
- Notifications stay a little longer and offer "Undo" after a move to the Recycle Bin (the files come back from the Windows Recycle Bin), a rename or a settings reset.

**Settings**
- Grouped rows, switches, pill selectors, steppers with − and +.
- Shortcuts can be typed or recorded, and a single key (F7, Pause…) works as well as a combination.
- About: copyright, GPL-3.0 license, link to the source code, and a window with the full license texts.

**Editor**
- Toolbar with named tools, a Shapes menu with a small drawing of each shape, tool settings on their own row.
- The zoom bar no longer hides the cursor or lets a stroke start under it.

**Menus**
- Command palette with groups, colored icons, theme swatches and screenshot thumbnails.
- Tray menu with a header, quick tiles (screen, region, gallery, color picker) and switches; "Settings…" now also works when the gallery is already open.
- Dropdowns stay inside the window and every menu row has an icon.
- Welcome screen redone: language and theme pickers, shortcuts, tray gestures, captures folder.

**Other**
- Clipboard copy after a capture is now off by default.
- Sizes use a decimal comma in French, Spanish and German.
- The installer also includes the GPL-3.0 and Lucide license files.

### 1.2.0 — November 2026

A big visual update of the gallery: more modern, animated, with icons.

**Animations**
- Thumbnails fade in as they load, appear in cascade, and lift with a soft shadow on hover.
- Opening a screenshot: it flies from its thumbnail to the viewer, and back when closing.
- Sliding side menu, notifications, selection bar; tab and settings changes with a fade.
- Statistics bars that grow, theme cards and accent dots with bounces and ripples.

**Viewer and editor**
- New zoom: wheel towards the cursor, drag to move, double-click (fit / actual size), + − 0 1, floating zoom bar.
- Zoom in the built-in editor too (move with middle-click or Space + drag).

**Look**
- 5 new themes (Glacier, Mocha, Neon, Sakura, Sky): 17 in total.
- Switching theme: a circle grows from the click and reveals the new theme.
- Each theme has its own accent color, with an "Auto" button to follow it.
- Lucide icons everywhere (menus, toolbars, editor, tray menu, notifications); the collapsed side menu shows the tab icons.
- Title bar matching the theme (Windows 11), soft shadows, themed scrollbars.

**Comfort**
- Command palette (Ctrl+K): tabs, settings sections, themes, folders, sorting, actions, and opening a screenshot by name or date.
- Empty states for an empty gallery, a search without results, no favorites, an empty folder and statistics.
- Shimmer while thumbnails load.

**Performance**
- Windows 11 power-saving mode (EcoQoS) for the tray process (except during a capture) and for the gallery in the background. The priority stays normal, so Task Manager does not show its "Efficiency mode" leaf.
- The list of displayed screenshots is cached instead of being recomputed every frame.

### 1.1.0 — November 2026

**Gallery**
- "Select all" button (becomes "Deselect all" when everything shown is selected).
- "Open folder" button: opens the screenshots folder (or the filtered subfolder) in File Explorer.

**Editor**
- "Redo" button next to "Undo", also with Ctrl+Y or Ctrl+Shift+Z.
- The "Undo" button was labeled "Cancel" in English and is now correct.

**Tray**
- "Quit" now closes the whole app: gallery, region capture and pinned screenshots too.

### 1.0.0 — November 2026

First stable release.

**Languages**
- Interface in English and French, plus Spanish, German and Chinese (unreviewed translations).
- "Automatic" mode following the Windows language (English by default), set in Settings > System.
- Dates, file sizes and plurals adapted to each language; Windows Chinese font loaded only when needed.
- Bilingual installer (French / English); log in English.

**Other**
- New, quieter capture sound.
- Slideshow order of your choice (oldest to newest by default).

### 0.12 — tray menu
- Modern tray icon menu: Inter font, rounded corners, theme colors, side submenus.
- Native Windows menu still available (Settings > Appearance).

### 0.11 — stability
- Error and crash log, available from Settings > System > Troubleshooting.
- Backup copy of an unreadable configuration.
- Gallery code split into several files, complete README.
- Inno Setup installer and automatic build on GitHub.

### 0.10 — settings and appearance
- Settings organized in categories, with an explanation for each option.
- Welcome screen on first launch.
- 12 themes, quick accent colors (including white and black), custom color picker.
- Reset per category or everything.

### 0.9 — editor
- Eraser, size circle under the cursor, blinking caret for text.
- "Shapes" menu: rectangle, ellipse (outlined or filled), line, arrow, double arrow.
- Confirmation before replacing the original.

### 0.6 to 0.8 — interface overhaul
- Collapsible sidebar (Ctrl+B), Inter font, restrained palette.
- Gallery: rounded thumbnails, hover buttons, file names, renaming, notifications.
- Viewer: grouped toolbar, fullscreen on the image only (F11).

### 0.5 — capture
- Region capture on any screen, text tool and numbered steps, hotkey recorder.
- Improved capture of fullscreen games (Windows Graphics Capture method).

### 0.4 — tools
- Annotation editor, pinned screenshot, region to clipboard, color picker, comparison, drag and drop, export.

### 0.3 — gallery and tray
- Timelapse, window blocklist, automatic cleanup, statistics, slideshow, new tray menu.

### 0.2 — first advanced features
- 4K capture, region and window capture, favorites, search, sorting, light and dark themes.

### 0.1 — first version
- Capture with a hotkey, notification-area icon, gallery and settings.

---

## Français

### 1.6.4 — janvier 2027

- Tous les textes ont été relus, dans l'appli (dans ses cinq langues) et dans les documents du projet : des phrases plus simples et plus naturelles.
- Dans l'éditeur de vidéos et de GIF, les outils d'annotation affichent leur nom quand la fenêtre est assez large.
- Les *Réglages rapides* ont trois tuiles de plus quand la vidéo est activée : la qualité des vidéos, la durée des clips, et la copie du fichier d'un clip ou d'un enregistrement. Les tuiles sont aussi mieux réparties dans une grande fenêtre.
- La palette de commandes (Ctrl+K) peut démarrer ou arrêter un enregistrement, garder un clip et importer tes réglages.
- S'il reste un gros journal d'OBS à cause du bug corrigé dans la 1.6.3 et que tu ne te sers plus de la vidéo, Shirokap propose une fois de le supprimer.
- Correction : les icônes sont bien centrées partout (elles étaient un peu trop hautes, comme la loupe du champ de recherche), et dans les paramètres, chaque texte est maintenant à la hauteur de son réglage.
- Correction : les barres de réglage ne se décalent plus quand le nombre à côté s'allonge (de 99 à 100) ou quand on l'écrit : volumes, qualité JPEG, montage vidéo, annotations et choix de couleur.
- Correction : dans la galerie, écrire dans la recherche ne pousse plus les boutons d'à côté. La barre de sélection et la fenêtre d'import gardent aussi leur largeur quand leurs nombres changent.
- Correction : la barre de progression du lecteur vidéo ne bouge plus à chaque seconde avec le temps écoulé.
- Correction : dans l'éditeur de vidéos et de GIF, les autres boutons ne tremblent plus pendant qu'on règle la taille, le son ou la vitesse depuis son menu, et les boutons de lecture ne bougent plus quand le temps atteint 10 minutes.
- Correction : dans les éditeurs, l'image ne change plus de taille quand on entre dans *Annoter* ou qu'on en sort, qu'on change d'outil ou qu'on écrit un texte.
- Correction : dans les éditeurs d'annotations (images, vidéos et GIF), choisir une forme ne pousse plus les autres outils : le bouton montre maintenant la forme choisie à la place de son icône.

### 1.6.3 — décembre 2026

**Mise à jour importante, fortement conseillée si tu te sers de la vidéo** (replay buffer ou enregistrements).

- **Correction majeure, surtout pour la vidéo : dans certains cas précis, les journaux grossissaient à toute vitesse, à vue d'œil.** Quand le moteur vidéo perdait l'accès à l'écran, il écrivait une erreur à chaque image, dans les deux journaux : environ 120 lignes par seconde et plus de 100 Mo en deux heures. Shirokap écrivait sur le disque sans arrêt et pouvait finir par le remplir, et les lignes utiles de son journal étaient perdues. Une ligne qui revient sans cesse est maintenant comptée au lieu d'être réécrite.
- Le journal d'OBS a maintenant une taille limite, comme celui de Shirokap : au-delà de 512 Ko il repart de zéro, et une seule ancienne version est gardée.
- Correction : l'image pouvait rester figée dans les clips et les vidéos, jusqu'au prochain démarrage du replay buffer ou de l'enregistrement. Ça pouvait arriver en entrant dans un jeu en plein écran ou en le quittant : Windows retirait l'écran au moteur vidéo, qui ne le rouvrait jamais. Shirokap le remarque maintenant et rouvre l'écran tout seul, en une seconde environ.
- Correction : choisir le CPU, puis revenir au GPU (*Paramètres > Vidéo*), ne fait plus passer le format HEVC ou AV1 en H.264.
- Correction : sur un écran avec le HDR activé, les clips et les vidéos ne sortent plus assombris. L'option *Couleurs normales en HDR (forcer le SDR)* (*Paramètres > Vidéo*, activée par défaut) peut être désactivée si tu préfères garder les détails des lumières très fortes.
- Renommer un fichier sélectionne maintenant tout son nom : il suffit de taper le nouveau.

### 1.6.2 — décembre 2026

- **Correction : la vidéo pouvait tourner sur une autre carte graphique que celle choisie**, sans rien dire et jusqu'au prochain lancement, quand la carte NVIDIA n'était pas encore prête au démarrage du PC. Shirokap l'attend maintenant, une minute au plus. S'il doit quand même passer par une autre carte ou par le CPU, une notification le dit. *Paramètres > Vidéo* montre maintenant ce qui encode vraiment, pas seulement ce qui est choisi, avec un bouton *Réessayer* (aussi dans le menu du tray, seulement quand il sert).
- Les clips affichent maintenant leur vraie durée. Quand la mémoire du replay est pleine, un clip est plus court que la durée choisie : la notification te le dit.
- Nouvelle option, désactivée par défaut : *Copier le fichier* après un clip ou un enregistrement, prêt à coller dans un message (*Paramètres > Vidéo*).
- Une notification prévient s'il reste moins de 5 Go sur le disque au début d'un enregistrement ; après un clip ou un enregistrement, c'est ajouté à la notification habituelle. Un enregistrement s'arrête et se sauvegarde avant que le disque soit plein (1 Go restant). *Paramètres > Fichiers* montre la place libre et la taille du disque du dossier choisi.
- Trois réglages pour les enregistrements (*Paramètres > Vidéo*) : un compte à rebours 3, 2, 1 et un arrêt automatique après un temps choisi, désactivés par défaut ; et le PC et son écran restent éveillés pendant un enregistrement, activé par défaut.
- Nouvelle option, désactivée par défaut (*Paramètres > Système*) : *Ouvrir la fenêtre au lancement*. Quand tu lances Shirokap toi-même, sa fenêtre s'ouvre en plus de l'icône du tray. Au démarrage de Windows, rien ne change.
- La galerie montre le poids total des éléments sélectionnés.
- Correction : dans une petite fenêtre, un nom de micro très long rendait les réglages du dessous plus larges que les autres.

### 1.6.1 — décembre 2026

- **Correction : il manquait une partie du bureau dans les clips et les vidéos** quand l'écran passait à une résolution plus élevée pendant que le replay buffer ou un enregistrement tournait. L'écran est maintenant toujours filmé en entier. Le clip ou la vidéo garde la taille du départ : pour avoir la nouvelle, coupe puis réactive le replay buffer, ou relance l'enregistrement.
- **Les journaux ne montrent plus ton nom d'utilisateur Windows**, pour pouvoir les envoyer tels quels. *Sauvegarder le journal* le masque aussi dans les lignes écrites par une ancienne version.
- Deux nouveaux boutons dans *Paramètres > Système* : *Signaler un bug* et *Voir les versions*. Ils ouvrent seulement une page dans ton navigateur : Shirokap ne cherche toujours pas de mises à jour tout seul.
- L'option *En administrateur* précise de ne l'activer que si tu en as besoin.
- La galerie ne lance plus un petit programme de Windows à chaque ouverture.

### 1.6.0 — décembre 2026

- **Une vraie fenêtre de désinstallation**, aux couleurs de l'appli. Elle montre ce que Shirokap laisse sur le PC, avec la place prise, et permet de le supprimer aussi : réglages et favoris, miniatures et journaux, moteur vidéo. Rien n'est coché au départ, *Annuler* ne change rien, Shirokap pose une dernière question avant de supprimer quoi que ce soit, et les captures, GIF, vidéos et clips ne sont jamais supprimés. Le bouton *Désinstaller* de Windows l'ouvre, et Paramètres > Système > *Désinstaller Shirokap* aussi. Pour la version portable, c'est par là qu'il faut passer : la fenêtre retire aussi le lancement avec Windows, et il ne reste que l'exe à supprimer.
- La désinstallation ferme maintenant Shirokap comme avec *Quitter* : un enregistrement en cours est gardé.
- **Correction : quand Windows lui-même est en thème clair**, toutes les fenêtres de Shirokap perdaient leurs couleurs et leurs tailles ; avec un thème sombre, les titres étaient presque invisibles.

### 1.5.6 — décembre 2026

- **Les préréglages vidéo sont toujours nets** : Léger, Standard et Qualité ne se distinguent plus que par la taille de l'image et les images par seconde ; la netteté est toujours au moins « Haute » (Léger et Standard étaient en dessous). Les fichiers sont plus lourds en échange. Les réglages personnalisés déjà choisis ne changent pas.
- **Le plein écran remplit vraiment l'écran** : dans la visionneuse, une image, un GIF ou une vidéo plus petits que l'écran (du 720p sur un écran 1080p, par exemple) sont agrandis au lieu de rester petits avec des bords noirs. Rien n'est déformé, et la touche « 1 » montre toujours la taille réelle.
- **Nouveaux réglages de départ**, pour une première installation et pour les boutons « Rétablir les valeurs par défaut de cette rubrique » :
  - fichiers nommés d'après le programme et la date, son après une capture, pas de loupe, diaporama à 5 secondes par image ;
  - GIF à 20 images par seconde, avec un compte à rebours ; leur poids estimé se calcule à la demande ;
  - vidéos (toujours désactivées tant qu'on ne les active pas) avec le son du PC et le micro, chacun aussi sur sa piste, et sans notification après un clip. La page qui active les vidéos dit maintenant que le micro est enregistré.
  - Si tu utilises déjà Shirokap, tes réglages ne changent pas, et un réglage absent d'un ancien fichier garde sa valeur d'avant : une mise à jour n'active jamais le micro toute seule.
- **La souris apparaît maintenant sur les captures** de l'écran, de la fenêtre active et de la dernière zone (et dans le timelapse). Paramètres > Capture > « Montrer la souris sur les captures » permet de l'enlever. C'est activé pour tout le monde, même après une mise à jour. Une zone choisie à la souris ne la montre jamais.
- **Les captures dans un jeu en plein écran sont plus rapides**, et la souris du jeu ne disparaît plus un instant.
- **Les captures en rafale ne s'attendent plus** : chaque appui prend l'écran tout de suite. Avant, les suivantes attendaient que la précédente soit terminée, et arrivaient de plus en plus tard. Les bips ne font plus la queue non plus : un nouveau remplace celui en cours.
- **Les captures en rafale sont toutes gardées** : deux captures du même programme presque au même moment pouvaient recevoir le même nom et s'écraser quand le nom ne contient pas l'heure (ce qui est maintenant le cas par défaut).
- **Les images du timelapse restent dans l'ordre** : elles sont nommées avec la date et l'heure quand ton nom de fichier n'a ni l'heure ni un numéro.
- **« Vider les vieux éléments »** (Paramètres > Fichiers, désactivé par défaut) dit maintenant clairement qu'il concerne aussi les GIF, les vidéos et les clips. C'était déjà le cas, seul le texte change.
- **Ctrl+R actualise la galerie**, comme le bouton du même nom.
- **Petits détails** : la page Statistiques et le compteur du jour dans le tray parlent maintenant d'« éléments » au lieu de « captures », puisqu'ils comptent tous les types de fichiers, et l'infobulle et le compteur du tray tiennent aussi compte tout de suite des zones, des GIF, des vidéos et des clips.

### 1.5.5 — décembre 2026

Seulement de petites corrections.

- **Plus rien ne repart quand on quitte** : avec le replay actif, « Quitter » (et le redémarrage en tant qu'administrateur) lançait un deuxième enregistreur vidéo au dernier moment, qui tournait encore quelques secondes.
- **Les réglages ne peuvent plus être lus à moitié écrits** : ils sont écrits à côté du fichier, puis mis en place d'un coup. Une autre partie de Shirokap qui les lisait à cet instant précis pouvait voir un fichier vide et reprendre les réglages de départ. Pareil pour les favoris.
- **« Quitter » laisse la galerie finir** un GIF ou une image en cours d'enregistrement, et arrêter proprement un export vidéo (10 secondes au plus, au lieu d'être coupée après 2).
- **Une capture faite juste avant de quitter n'est plus perdue** : Shirokap attend qu'elle soit enregistrée.

### 1.5.4 — décembre 2026

- **Un dossier par type** : les captures, les GIF, les vidéos et les clips vont maintenant chacun dans leur dossier (`Captures`, `GIF`, `Videos`, `Clips`), dans le dossier des captures ; les sous-dossiers par fenêtre ou par mois se font à l'intérieur. Les fichiers déjà dans le dossier principal sont rangés à la première ouverture de la galerie, avec leur date, leurs favoris et leurs miniatures ; rien n'est remplacé, et les sous-dossiers existants ne sont pas touchés. Si tu as choisi un autre dossier que celui de Shirokap, il peut contenir tes propres fichiers : rien ne bouge tout seul, un bouton « Ranger » est proposé. Paramètres > Fichiers > « Un dossier par type » le désactive.
- **Passer une vidéo en clip, ou un clip en vidéo** : clic droit dans la galerie, ou barre de sélection pour plusieurs fichiers à la fois. Le fichier passe dans l'autre onglet (et l'autre dossier) ; rien n'est réencodé, sa date ne change pas, et « Annuler » le remet comme avant.
- **L'onglet « Photos » s'appelle maintenant « Captures »**, comme dans le reste de l'appli.
- **Les miniatures ne sont plus étirées** : une vidéo verticale, un carré ou une zone en longueur se montrent en entier, sur un fond flou ; les images proches du 16:9 remplissent la carte.
- **Tout s'importe dans la galerie** : images, GIF, vidéos et clips, avec le nouveau bouton « Importer… » (aussi dans la palette de commandes) ou en déposant les fichiers sur la fenêtre, quelle que soit la page ouverte. Jusqu'ici, seuls les PNG, JPEG et GIF pouvaient être déposés, et seulement sur la galerie. Les images WebP et BMP sont converties en PNG, une WebP animée en GIF. Un clip reste un clip.
  - Les fichiers sont recopiés en arrière-plan, avec l'avancement et « Annuler » pour les gros ; les originaux restent où ils sont. Chaque copie garde la date de l'original : la galerie sélectionne les fichiers importés et défile jusqu'à eux. Un fichier déjà importé n'est pas copié deux fois.
  - Déposer des fichiers sur la fenêtre marche maintenant aussi quand Shirokap tourne en tant qu'administrateur (Windows le bloquait).
  - « Vider les vieilles captures » compte maintenant à partir du jour où un fichier est arrivé dans le dossier : une vieille image qu'on vient d'importer ne part pas à la corbeille le lendemain.
- **Éditeur vidéo : « Garder l'image affichée »** (menu « … ») enregistre l'image à l'écran comme une capture, dans la résolution de la vidéo, avec le recadrage et les annotations.
- **Éditeur vidéo : « Exporter en GIF… »** (menu « … ») : le morceau choisi sur la frise, ou tout le montage, 60 secondes au plus, avec le recadrage, les annotations et la vitesse finale. On choisit la largeur (jusqu'à celle de la vidéo) et le nombre d'images par seconde, et la fenêtre montre à peu près combien pèsera le fichier. Les couleurs sont choisies avec soin (une flèche rouge reste rouge sur un paysage vert). Dans les deux cas, l'éditeur reste ouvert, avec le montage.
- **Plus de fichiers `.shirokap-export-….part` oubliés** dans le dossier des captures : ce sont les fichiers de travail d'un export vidéo interrompu (galerie fermée au milieu, plantage, PC éteint). Fermer la galerie arrête maintenant un export proprement, et les restes sont effacés au démarrage de Shirokap ou de la galerie.
- **Les vidéos filmées avec un téléphone tenu debout s'affichent droites** (visionneuse, miniatures, éditeur, export) : elles portent une rotation qui n'était pas prise en compte.
- **Le gestionnaire des tâches affiche « Shirokap »**, sans la description à la suite.
- **Les messages de la corbeille disent « éléments »** au lieu de « captures » : une sélection peut contenir plusieurs types de fichiers.

### 1.5.3 — décembre 2026

- **Éditeur vidéo**, pour les vidéos et les clips : « Modifier » dans la visionneuse, ou « Modifier la vidéo » dans le clic droit de la galerie. Il marche comme l'éditeur de GIF : toute la vidéo sur une frise avec des miniatures, couper à la tête de lecture (S), enlever le morceau choisi (Suppr), tirer ses bords, les passages enlevés restent visibles pour les récupérer, zoom (Ctrl + molette, + / −), image par image (← →), 5 secondes en arrière ou en avant dans le montage, d'un morceau gardé à l'autre (boutons « », J / L), annuler / rétablir. La lecture, avec le son, saute les passages enlevés, et continue quand on revient au début ou qu'on clique / fait glisser la tête de lecture sur la frise (elle s'arrête le temps du glisser et repart d'où on lâche). Pas de poids estimé pour une vidéo : le poids d'une vidéo réencodée dépend trop de l'encodeur pour être bien deviné ; l'éditeur montre seulement le poids de la vidéo qu'on modifie.
  - **Enregistrement** : « Enregistrer » écrit une copie modifiée à côté de l'original (nom_edit.mp4), « Plus > Remplacer l'original » le remplace après confirmation. Seules les images gardées sont écrites, à l'image près, dans la même qualité que l'original (même débit), avec l'encodeur de la carte graphique s'il y en a un ; le son est coupé à l'échantillon près, avec un petit fondu à chaque coupe. Toutes les pistes audio sont gardées (mélange, son du PC, micro), et un clip modifié reste un clip. Si l'original est en HEVC ou AV1 et que ce PC sait l'encoder, une fenêtre propose ce format ou H.264 (lisible partout). Une fenêtre de progression donne le temps restant, avec « Annuler » ; l'original n'est jamais touché si l'export échoue ou est annulé.
  - **Recadrage, taille et vitesse finale** : « Recadrer » et « Taille » dans la barre de l'éditeur vidéo, « Vitesse finale » dans « Annoter » comme pour les GIF. Taille : 1080p, 720p ou 480p (celles plus petites que l'image recadrée), 100/75/50/25 % ou une largeur en pixels. Vitesse finale de ×0,25 à ×4 : au ralenti, chaque image reste plus longtemps ; en accéléré, la vidéo garde sa cadence (60 images par seconde restent 60, les autres sont sautées) ; le son garde sa hauteur (pas de voix aiguë ni grave), et le menu de la vitesse prévient qu'il devient haché au-delà de ×2 ou en dessous de ×0,5. L'aperçu se lit à la vitesse finale (jusqu'à ce que la vitesse de lecture change, voir plus bas). La barre de lecture a aussi le bouton des pistes audio, comme la visionneuse : mélange, son du PC et micro avec les pistes séparées, chacune avec son volume, pour écouter pendant le montage (le fichier garde toutes ses pistes). L'image exportée est recadrée et réduite par Shirokap (un filtre qui fait la moyenne, sans crénelage ni scintillement), toujours en tailles paires comme les encodeurs le demandent, et le débit suit la taille de l'image et la vitesse (un export en 720p est plus léger).
  - **Annotations sur les vidéos** : « Annoter » a les mêmes outils que pour les GIF (stylo, formes, surligneur, flou, texte, étapes numérotées), et chaque annotation reste un objet qu'on peut choisir, déplacer et modifier. Une nouvelle se voit 3 secondes à partir de l'image affichée ; sa barre sous la frise change quand. **Fondu** (un bouton, désactivé au départ) fait apparaître et disparaître l'annotation choisie en douceur, en un quart de seconde ; un flou n'a jamais de fondu, il laisserait voir ce qu'il cache. L'aperçu est ce qui sera écrit : les traits sont lissés, ce qui est derrière un flou est flouté avec lui, et les carrés du flou grandissent dans une vidéo plus grande que le 1080p pour qu'un texte reste illisible.
  - **Son du fichier enregistré** (« Son » dans la barre) : le volume de chaque piste de 0 à 200 %, ou coupée. Avec les pistes séparées, on règle le son du PC et le micro : le mélange (la piste lue partout) est refait à partir d'eux, et les pistes séparées restent dans le fichier, aux mêmes volumes ; une piste coupée y devient silencieuse. Au-delà de 100 %, une protection baisse juste à temps les moments trop forts pour que rien ne sature. Seul ce qui change est réencodé : couper le micro recopie le son du PC tel quel. On entend le résultat tout de suite ; le casque de la barre de lecture reste un choix de ce qu'on écoute, et le dernier réglé des deux compte. Une piste coupée ainsi est indiquée « coupée à l'export » quand on rouvre le fichier enregistré (visionneuse et éditeur), et une vidéo qui n'a plus aucun son le dit.
- **Des formats tout prêts pour recadrer** (éditeurs de GIF et de vidéo) : « Libre », 16:9, 9:16 (vertical, pour les téléphones), 1:1 et 4:3 au-dessus de l'image. Un format donne le plus grand rectangle de cette forme là où était le rectangle ; tirer un coin garde ensuite la forme (le coin opposé ne bouge pas), tirer un bord fait suivre l'autre côté, centré. Une poignée est maintenant prise là où le bouton a été enfoncé (elle était parfois manquée et le rectangle se déplaçait à la place).
- **Vitesse de lecture dans la visionneuse** pour les vidéos, les clips et les GIF animés : un bouton « ×1 » dans la barre de lecture (×0,25 à ×2), gardé d'un fichier à l'autre tant que la visionneuse reste ouverte (elle revient à ×1 la fois suivante). Le fichier garde sa vitesse ; le son suit sans devenir plus aigu ni plus grave.
- **L'image et le son restent ensemble aux vitesses de lecture élevées** (visionneuse et éditeurs) : quand le décodage ne suivait plus (une vidéo à beaucoup d'images par seconde lue à ×2 ou plus), l'image prenait de plus en plus de retard sur le son, jusqu'à une pause. Les images déjà dépassées sont maintenant passées, et une image en retard de plus d'une seconde saute en avant. Le son partait aussi en retard après un changement de vitesse (le temps de le relancer, plus le délai de la carte son, multipliés par la vitesse) ; il part maintenant au bon moment, et une rafale de changements de vitesse ne le relance qu'une fois. Après un déplacement pendant la lecture (ou une reprise), l'horloge et le son attendent maintenant la première image : ils continuaient pendant qu'elle était décodée depuis l'image clé d'avant, et l'image gelait ensuite pour rattraper, d'autant plus longtemps que la vitesse était grande. Dans l'éditeur, reprendre sur l'image où la lecture s'est arrêtée continue de là, sans revenir à l'image clé.
- **Lecture plus fluide** (visionneuse et éditeurs), surtout pour les vidéos à 120 images par seconde : la moindre image arrivée un peu en retard était sautée, ce qui faisait un petit à-coup plusieurs fois par vidéo. Une image un peu en retard est maintenant montrée, plus d'images sont décodées d'avance, et quand le décodage prend vraiment du retard, il le rattrape en montrant une image sur deux. Lue plus vite que ce qu'un écran peut montrer, une vidéo est allégée régulièrement.
- **Plus de petit mouvement après un clic dans la barre de lecture en pause** : avec une vidéo à 120 images par seconde, les deux ou trois images autour du clic se montraient l'une après l'autre. Seule l'image du clic se montre maintenant. Dans l'éditeur vidéo, la pause reste aussi exactement sur l'image qu'on voit (elle pouvait reculer d'une).
- **Un texte garde sa taille pendant qu'on le tape ou le déplace** (images, GIF et vidéos) : l'aperçu était un quart plus petit que le résultat, et sans ombre ; les numéros des étapes aussi. Le résultat, lui, ne change pas.
- **Menu de la vitesse de lecture plus clair** : un vrai titre avec son icône, et la vitesse en cours toujours dans la liste, même réglée par la vitesse finale (×0,9…).
- **Les navigateurs et l'outil de capture de Windows ne sont plus visés par la capture de jeu** quand ils sont en plein écran : elle essayait sans fin de s'y accrocher. Ils sont filmés par la capture d'écran, comme avant. Les navigateurs sont ceux déclarés à Windows.
- **Le journal dit pourquoi la fenêtre saccade**, quand ça arrive : le calcul de l'app, son dessin, ou l'attente de l'affichage (pilote graphique, écran).
- **Un enregistrement commence quand on appuie** (bouton ou raccourci) : avec le replay activé, il partageait l'encodeur du replay et attendait sa prochaine image clé (une toutes les 2 secondes), donc jusqu'à 2 s manquaient au début. Avec un encodeur de la carte graphique, l'enregistrement a maintenant le sien, qui démarre tout de suite (le replay n'est pas touché, la qualité est la même). Avec l'encodeur du processeur, il partage toujours celui du replay : deux encodages à la fois doubleraient le travail du processeur.
- **Un clip fait la durée choisie** : 2 minutes donnaient entre 1:58 et 2:00, parce qu'une vidéo ne peut commencer que par une image clé (une toutes les 2 secondes) et que le replay jetait tout le bloc qui dépassait. Le replay en fait maintenant une toutes les secondes et garde un bloc de plus : un clip fait la durée choisie et moins d'une seconde de plus, pour des clips quelques pour cent plus lourds. Les enregistrements ne changent pas.
- **Fenêtres à ne jamais enregistrer/clipper** (Confidentialité) : la liste des fenêtres sensibles ne valait que pour les captures d'écran, les textes, le timelapse et le début d'un GIF ; les enregistrements et les clips l'ignoraient. Ils ont maintenant leur propre liste : tant que le titre de la fenêtre active contient un de ses mots, l'image de la vidéo est noire ; le son continue, sauf si tu choisis de le couper aussi (désactivé par défaut). Le replay la cache au fur et à mesure : un clip gardé une minute plus tard ne montre pas non plus la fenêtre, et son titre ne sert pas à nommer le fichier. L'image revient quand une autre fenêtre prend la place, pas sous Alt+Tab ou la barre des tâches. Seule la fenêtre active compte, et une image ou deux peuvent passer au moment où elle s'ouvre (voir le README). Si tu avais déjà une liste, ses mots sont repris dans la nouvelle.
- **Un GIF ne montre plus une fenêtre de la liste** ouverte pendant qu'on l'enregistre : l'image reste figée pendant ce temps. Jusqu'ici, seul le début du GIF était vérifié.
- **La galerie garde sa taille quand le tray y ouvre une page** : agrandie, ou calée sur un bord de l'écran, elle revenait à sa taille de départ.
- **Les exemples des champs de texte des paramètres sont en gris** : de la couleur d'un vrai texte, ils avaient l'air déjà remplis.
- **Tous les textes de l'appli relus, dans ses cinq langues** : quelques fautes, des phrases peu claires et des mots qui changeaient d'une page à l'autre sont corrigés.
- **La bonne durée sur la vignette d'un enregistrement** : un enregistrement qui reprenait le nom d'un autre, renommé entre-temps, affichait la durée de l'ancien jusqu'à ce qu'on le renomme. La galerie relit maintenant la vignette et la durée quand un fichier du même nom change.
- **La même durée partout pour une vidéo** : la vignette, l'en-tête, la barre de lecture de la visionneuse et l'aperçu flottant la comptent comme Windows, sans la seconde entamée (2:00 pour 120,8 s ; certains l'arrondissaient au-dessus, d'autres non).
- **Annuler et rétablir plus visibles** dans l'éditeur : une icône plus grande, bien lisible sur tous les thèmes, et qui se voit encore quand il n'y a rien à annuler.
- **« Annoter » commence avec l'outil « Choisir »** (éditeurs de GIF et de vidéo), pour choisir et déplacer ce qui est là, au lieu de la flèche.
- **« Couper » au-dessus de la frise coupe à la tête de lecture** : un clic sur la bulle déplaçait d'abord la tête de lecture sous elle, et la coupe tombait un peu plus loin (dans l'éditeur de GIF aussi).
- **Des barres d'annotations qu'on place soi-même** (éditeurs de GIF et de vidéo) : chaque annotation garde sa ligne sous la frise. On fait glisser une barre à gauche ou à droite pour changer quand elle se voit, en haut ou en bas pour changer de ligne ; lâchée sur une ligne où elle en chevaucherait une autre, une nouvelle ligne s'insère là et les autres descendent. Les lignes ne se réarrangent jamais toutes seules, une ligne vide disparaît, et toutes les lignes sont montrées (au-delà de quatre, une barre de défilement à droite, ou la molette). La place de quatre lignes est toujours gardée sous la frise : l'image ne rétrécit plus et le bas ne bouge plus quand une ligne s'ajoute (vide, elle dit que les annotations apparaîtront là). Les lignes sont des calques : celle du haut est dessinée devant. Une nouvelle annotation va en haut, devant les autres. Jusqu'ici les lignes étaient refaites à chaque changement, et au-delà de quatre certaines étaient cachées.
- **Plus de place pour l'image dans les éditeurs de GIF et de vidéo** : la durée, le nombre d'images et la taille du résultat sont maintenant à gauche des boutons de lecture, et le poids à leur droite (GIF : original → estimé, avec « Calculer » ; vidéo : celui de la vidéo qu'on modifie), au lieu d'une ligne à eux en dessous. Plus courts quand la fenêtre est étroite (le détail au survol) ; le résultat du dernier enregistrement, ou son échec, s'affiche sous la durée.
- **Vitesse de lecture dans l'éditeur** (×0,25 à ×2, bouton à côté du temps) : pour regarder plus vite ou plus lentement sans changer le fichier ; pour une vidéo, le son suit sans devenir plus aigu ni plus grave. La vitesse du GIF enregistré passe dans « Annoter », sous le nom « Vitesse finale », avec ce qu'elle change. Changer la vitesse finale règle aussi la vitesse de lecture (l'aperçu passe à cette vitesse) ; la vitesse de lecture choisie ensuite la remplace : la dernière réglée des deux compte. Le temps de la barre de lecture suit cette vitesse, il avance donc comme une montre (un clip de 2 minutes affiche 2:00 à ×1, 0:40 à la vitesse finale ×3) ; la durée du fichier enregistré reste à gauche.
- **Le bouton de la couleur d'accent libre arrive avec les autres couleurs** sur la page Apparence (il était là d'emblée), grossit au survol et s'entoure d'un anneau quand c'est sa couleur qui est choisie.
- **Modifications d'un clip ou d'une vidéo enregistrées : une première image nette, la bonne taille, un son plus léger** : l'encodeur de la carte graphique démarre « à froid » : quand l'original avait un débit moyen faible (bureau immobile enregistré en qualité constante), il donnait à la toute première image une poignée d'octets (3,8 Ko au lieu d'environ 50), elle restait très floue pendant une dizaine d'images, alors que les images clés suivantes étaient normales. Pour cette première image seulement, l'encodeur reçoit maintenant le débit d'une vidéo nette de cette taille, puis de nouveau le débit visé (vérifié ; si un encodeur gardait le plus haut, l'export recommence sans). Même chose à chaque coupe : l'image y change d'un coup, et la première après était très floue un instant ; c'est maintenant une image clé, avec le même débit plus haut. Le débit visé suit aussi de plus près l'original pour les vidéos très immobiles (il n'est plus relevé à 500 kb/s). Le fichier annonce de nouveau la vraie taille de ses images : l'encodeur AV1 de la carte graphique écrivait une taille arrondie (1920 × 1088) dans le fichier et dans les en-têtes de la vidéo, alors que chaque image fait 1920 × 1080 ; les propriétés du fichier montraient 1088 et certains lecteurs étiraient un peu l'image. Les deux sont corrigés après l'export (quelques octets ; seulement si chaque image donne sa propre taille, les images elles-mêmes ne sont pas touchées). Et le son n'est plus réencodé à 192 kb/s par piste (ce qui rendait le clip modifié plus lourd que l'original).
- **Le son d'un clip ou d'une vidéo modifié est recopié tel quel** : quand il n'est pas modifié (vitesse normale), ses paquets AAC (21 ms environ chacun) sont gardés ou enlevés sans être décodés, comme la « copie de flux » de FFmpeg. Aucune perte de qualité, et le même poids que dans l'original. Chaque piste est écrite par Shirokap lui-même, avec la description d'origine du son octet pour octet (passer par l'écriture MP4 de Windows donnait chez certains un son illisible : l'export recommençait alors une deuxième fois, son réencodé). Le son est coupé au paquet le plus proche (10 ms au plus de l'image, sans décalage qui s'accumule d'une coupe à l'autre). Quand il doit être réencodé (ou si Windows ne relit pas le son du résultat, vérifié après l'écriture ; un test qui échoue aussi sur l'original ne dit rien et n'est pas pris en compte), chaque piste reçoit un débit proche de celui de l'original (96 kb/s pour un clip habituel) et un fondu de 5 ms à chaque coupe, comme avant.
- **La capture qu'on quitte dans la visionneuse rejoint sa miniature à chaque fois** : après un enregistrement dans un éditeur (un fichier de plus dans la liste) ou après être allé sur une capture plus loin, elle s'effaçait sur place ; la grille défile maintenant jusqu'à sa miniature si besoin et l'image s'y pose (photos, GIF, vidéos et clips).
- **Annuler l'export d'une vidéo ne peut plus rester bloqué** : si Windows ne rend pas la main au bout de 4 secondes, l'éditeur n'attend plus, et l'export, s'il se termine plus tard, voit qu'il est annulé et ne change rien (l'original reste en place). Le journal note aussi chaque étape de la fin d'un export.
- **Un enregistrement arrêté juste après son départ n'est plus abîmé** : il dure maintenant au moins 2 secondes (avant, l'encodeur n'avait encore rien écrit et le fichier était illisible : pas de vignette, une erreur dans la visionneuse et l'éditeur). Si un enregistrement court reste illisible, il n'est pas gardé et une notification le dit.
- **« Suspendre les raccourcis » suspend vraiment tous les raccourcis** (menu du tray, dans ses deux styles, et palette de commandes) : les touches sont libérées, les autres programmes (un jeu…) les retrouvent, jusqu'à la reprise. Jusqu'ici elles restaient prises par Shirokap, qui les ignorait seulement.
- **« 中文 » s'affiche dans la liste des langues de la page de bienvenue** même quand une autre langue est choisie (des carrés à la place : la police chinoise n'y était pas chargée).
- **Le bord droit d'un morceau ne tremble plus** quand on le tire, souris immobile : il s'aimantait à la tête de lecture, qui le suit une image derrière.
- **Page « Réglages rapides »**, la première quand on ouvre les paramètres (depuis le menu, le tray ou la palette de commandes) : les réglages qu'on change le plus souvent en tuiles à cliquer (presse-papiers, aperçu flottant, bip, clignotement, loupe, format, délai, écran, sous-dossiers ; replay buffer, son du PC, micro, aperçu et notification des vidéos, réduction de bruit ; thème et langue), puis une carte par rubrique. Au survol, une tuile montre le nom complet du réglage et où il se trouve. Comme sur les autres pages, « Enregistrer » applique les changements.
- **Palette de commandes (Ctrl+K) réorganisée** : les dernières commandes lancées viennent en premier (« Récents », gardées d'une ouverture à l'autre), puis les groupes par usage : Aller à, Réglages, Galerie, Affichage, Captures. Chaque réglage peut maintenant être cherché (« loupe », « micro », « fps », « hevc »…) : sa rubrique s'ouvre et sa ligne s'illumine. Les commandes récentes peuvent être désactivées (Apparence › Galerie) : elles ne sont alors plus montrées ni retenues, et la liste est effacée. Nouvelles commandes, chacune dans son groupe : la dernière capture, le dernier GIF, la dernière vidéo et le dernier clip (ouvrir, modifier, copier, afficher dans son dossier, épingler pour une capture ou un GIF, ajouter aux favoris ou en retirer, copier le chemin, corbeille après la confirmation habituelle), les réglages de la vidéo (vidéo, replay buffer, micro, aperçu flottant, notification discrète), lancer le diaporama, tout afficher (sans filtre), et système (suspendre les raccourcis, exporter les réglages, dossiers des réglages et des journaux, journal, code source, quitter). Les commandes ne montrent que leur icône.
- **Désactiver les animations** (Apparence › Animations, aussi une tuile des Réglages rapides ; désactivé par défaut) : tout apparaît et change d'un coup, partout (pages, miniatures, thèmes, menus, notifications, zoom de la visionneuse, logo de la page « Galerie »), pour un peu moins de travail pour le processeur et la carte graphique.
- **« Logo fixe » est maintenant le choix par défaut** de la page « Galerie » (et vient en premier). La page elle-même paraît moins vide : un logo plus grand, des boutons plus grands et plus espacés, et une respiration qu'on voit vraiment (son halo reste au-dessus des boutons).
- **Les boutons pouce de la souris** reviennent en arrière et en avant entre les pages visitées (onglets de la galerie, page « Galerie », statistiques, rubriques des paramètres), comme dans un navigateur ; dans la visionneuse, « précédent » revient à la grille. Ils ne font rien pendant l'édition d'une capture, quand une confirmation ou une liste est ouverte, ou pendant l'enregistrement d'un raccourci.
- **Les éditeurs restent ouverts après un enregistrement** (images, GIF, vidéos et clips), avec les modifications : « Enregistrer » et « Remplacer l'original » disent ce qui a été écrit (« Enregistré : nom_edit.mp4 », « Original remplacé ») et on peut continuer, ou enregistrer encore (une autre copie, un autre format). Jusqu'ici, enregistrer fermait l'éditeur et montrait le fichier dans la visionneuse ; fermer l'éditeur ramène maintenant là où on était (la visionneuse de la même capture, ou la grille), sans demander de confirmation si tout est enregistré. Après « Remplacer l'original », l'éditeur continue de travailler sur l'original : pour une vidéo, il est mis de côté, caché, à côté d'elle tant que l'éditeur est ouvert (on peut encore la couper autrement et la remplacer à nouveau), puis effacé à la fermeture de l'éditeur.
- **Les éditeurs de GIF et de vidéo ne se vident plus après un enregistrement** jusqu'à ce que la souris bouge.

### 1.5.2 — décembre 2026

- **Les clips ne dépendent plus de leur nom** : un nouveau clip est nommé comme les autres captures (plus de « .clip » dans le nom) et reconnu à une petite marque à la fin du fichier (une boîte MP4 « free », que les lecteurs et les logiciels de montage ignorent), qui le suit quand il est renommé, déplacé ou copié. Renommer un clip, depuis le menu clic droit ou la visionneuse, le garde clip quel que soit le nouveau nom ; les clips d'avant (nom.clip.mp4) sont toujours reconnus et reçoivent la marque quand on les renomme. Jusqu'ici, un clip renommé perdait le plus souvent son « .clip », devenait une simple vidéo et passait du filtre Clips au filtre Vidéos.
- **Entrée valide le renommage** dans la fenêtre ouverte depuis le menu clic droit de la galerie (elle n'y faisait rien).
- **Textes relus dans toutes les langues** : en anglais, ce que garde la galerie (images, GIF, vidéos) est maintenant une « capture » plutôt qu'un « screenshot » (Captures folder, Rename capture…) ; l'allemand dit « Design » pour les thèmes partout et « Betrachter » pour la visionneuse, qui lit aussi les vidéos ; l'espagnol dit « replay » partout, comme le réglage « Replay buffer » ; le chinois compte des éléments plutôt que des images quand il peut s'agir de vidéos, dit « diviser » pour couper sur la frise, et met partout des parenthèses pleine chasse. Quelques formulations sont plus claires (micro par défaut, journal d'OBS, aperçu flottant des vidéos).

### 1.5.1 — décembre 2026

- **Le son dans les clips et les vidéos** (Paramètres > Vidéo > Son), réglé en direct : le replay buffer continue sans repartir de zéro.
  - **Son du PC**, activé par défaut, avec son volume. Option **« Seulement le son du jeu »** : quand un jeu est en plein écran sur l'écran filmé, seul son son est gardé (pas les appels, la musique ni les notifications) ; sans jeu, le son de tout le PC.
  - **Micro**, coupé par défaut : celui de Windows ou un micro précis, son volume, et la **réduction de bruit** (le filtre d'OBS, activé par défaut, désactivable). « Micro » est aussi dans les Réglages du tray, section Vidéo (les deux styles de menu). Ouvrir le micro ne fait plus baisser ou couper les autres sons par Windows (il le prenait pour un appel), ni dans l'enregistrement ni dans les vidéos lues pendant ce temps.
  - **Pistes séparées** (option) : en plus du mélange (piste 1, lue partout), le son du PC sur la piste 2 et le micro sur la piste 3, pour les régler à part au montage. Seule la piste 1 est marquée comme celle à lire (comme le fait FFmpeg) : avec toutes les pistes marquées, les lecteurs de Windows (Lecteur multimédia, Films et TV, la galerie) jouaient la dernière, le micro seul.
  - Un jeu en plein écran qui joue sur une autre sortie que celle par défaut de Windows (son propre réglage du son, ou « Volume des applications et préférences des appareils » de Windows) est quand même entendu : cette sortie est écoutée en plus tant que le jeu est là.
  - Le journal note ce que capte chaque source (15 s et 1 min après la mise en route ou un changement) et la sortie où joue le jeu, pour voir tout de suite une source qui n'apporte que du silence.
  - Un moteur vidéo installé par la 1.5.0 récupère seul les quelques fichiers ajoutés depuis (le filtre anti-bruit, la licence d'OBS) : quelques centaines de Ko lus dans le même fichier officiel d'OBS, chacun vérifié par son empreinte.
- **Le son dans le lecteur de la galerie** : curseur de volume et bouton muet dans la barre de lecture (M), retenus.
  - **Pistes audio** : avec les pistes séparées, un bouton casque dans la barre de lecture choisit ce qu'on écoute : le mélange (par défaut), le son du PC, le micro, ou les deux, chacun avec son volume (gardé d'une vidéo à l'autre tant que la galerie est ouverte). Choisir une piste séparée remplace le mélange ; il revient quand plus aucune n'est choisie.
- **Bip de début d'un enregistrement** : il sonne maintenant juste avant le lancement de l'enregistrement, et ne finit donc plus au début de la vidéo (le son du PC est enregistré).
- **La capture de jeu ne s'accroche plus qu'au jeu** : elle vise maintenant le programme en plein écran que Shirokap détecte, jamais Shirokap lui-même ni les écrans de Windows. En mode « n'importe quelle application en plein écran », OBS s'accrochait aussi à la galerie en plein écran, et son code injecté dans l'OpenGL de la galerie la faisait planter (en particulier lors des grands sauts dans une vidéo).
- **Visionneuse** : un bouton **plein écran** pour toutes les captures (au bout de la barre de zoom ou de la barre de lecture), et des boutons **5 s en arrière / en avant** pour les vidéos, les clips et les GIF animés (J / L). La barre du bas reste affichée dans la fenêtre ; en plein écran, elle se cache avec le pointeur et les flèches précédente / suivante quand la souris ne bouge plus, et tout revient dès qu'elle bouge.
- **Lecture plus légère** : les vidéos et les GIF animés recopient chaque image dans la même image de la carte graphique au lieu d'en créer une nouvelle à chaque fois (jusqu'à 60 fois par seconde pour une image de 8 Mo), ce qui malmenait le pilote graphique.
- **Icône du tray** : avec la vidéo activée mais rien qui tourne (replay coupé), un anneau clair reste maintenant sur l'icône ; il devient la pastille claire pendant le replay, et la pastille rouge pendant un enregistrement. Jusqu'ici, la pastille disparaissait dès que le replay était coupé, comme si la vidéo l'était.
- **Détection des jeux** (capture de jeu, son du jeu) : les écrans de Windows en plein écran (Alt+Tab, menu Démarrer…) et Shirokap ne sont plus pris pour un jeu.
- **Journal des plantages** : un plantage hors de Rust (dans un pilote, un décodeur…) est maintenant écrit dans le journal avec le module en cause, le fil et la pile d'appels, pour en trouver la raison ; préparé d'avance, le rapport s'écrit même quand la mémoire est abîmée, et reste en place si un pilote graphique pose son propre gestionnaire de plantage.
- **Grands sauts plus rapides dans les vidéos** : après un saut loin en arrière ou en avant, les images décodées seulement pour atteindre la nouvelle position ne sont plus recopiées (plusieurs centaines d'images de 8 Mo pour un saut lointain).
- **Paramètres > Vidéo > Dépannage**, disposé comme le journal de Shirokap dans Système : le **journal d'OBS** s'ouvre, son dossier aussi, il se sauvegarde dans une copie datée (obs-backup-date.log) ou se vide (avec sa taille) ; la **vidéo du test d'enregistrement** s'ouvre ou se supprime. Vider et supprimer demandent confirmation.
- **Licences** : un onglet « OBS · GPL-2.0 » (la licence d'OBS est maintenant fournie avec le moteur vidéo).

### 1.5.0 — décembre 2026

- **Vidéo** (au choix, Paramètres > Vidéo) : des clips des dernières secondes et des enregistrements de l'écran, avec le moteur d'OBS Studio.
  - Le moteur se télécharge une seule fois, quand on active la vidéo, depuis les versions officielles d'OBS (environ 185 Mo, vérifié par son empreinte ; environ 56 Mo restent sur le disque). Il ne tourne que pendant le replay ou un enregistrement : le tray reste aussi léger qu'avant. « Supprimer » libère la place.
  - **Replay buffer** : les dernières secondes de l'écran restent en mémoire, jamais sur le disque (de 15 s à 5 min, 30 s par défaut, avec une mémoire maximale). **Alt+F10** les garde dans un clip (nom.clip.mp4, dans le dossier des captures). Après un clip, le replay repart de zéro (désactivable).
  - **Enregistrement** : **Ctrl+F10** le démarre et l'arrête. Le fichier reste lisible même si le PC s'arrête pendant l'enregistrement.
  - **Préréglages** Léger (720p, 30 i/s), Standard (720p, 60 i/s) et Qualité (1080p, 60 i/s, plus net) ; **Personnalisé** : encodeur (GPU ou CPU, et quelle carte graphique quand le PC en a plusieurs), format (H.264, HEVC, AV1), netteté, images par seconde, définition.
  - La carte graphique encode (NVIDIA, AMD ou Intel), sinon le processeur. Sur NVIDIA, l'encodeur se passe de ses passes en plus, pour qu'un jeu qui occupe la carte graphique à fond ne fasse pas sauter d'images.
  - Pas encore de son : pour l'instant, vidéos et clips ont une piste audio muette. Le son (celui du PC, et le micro si on veut) arrive en 1.5.1.
  - **Capture de jeu** (injection) au choix, pour les jeux en plein écran ou sans bordure qui sortent noirs ou figés quand l'écran est filmé. Elle ne prend la place que quand le jeu est en plein écran au premier plan ; le reste du temps (bureau, autre fenêtre, jeu en fenêtre), l'écran est filmé tel quel. Avec un avertissement : certains anti-triches peuvent la bloquer ou la signaler.
  - **Écran filmé** : le principal, celui sous la souris, ou un écran précis choisi par son nom. Avec la capture de jeu, un jeu en 4:3 est **étiré en 16:9** au lieu d'avoir des bandes noires (désactivable).
  - Icône du tray : une petite pastille pendant le replay, une pastille rouge pendant un enregistrement. Menu « Vidéo » dans le tray (les deux styles) : garder un clip, démarrer / arrêter l'enregistrement, replay buffer. « Capture vidéo » dans les Réglages du tray active ou coupe la vidéo, et « Aperçu flottant des vidéos » et « Notification discrète » s'y trouvent aussi. Dans le menu moderne, les grandes tuiles sont Écran, Zone, **Enregistrer** (**Arrêter** en rouge avec la durée pendant un enregistrement) et **Clip** avec la vidéo, Écran, Zone, **OCR** et **GIF** sans.
  - **Notification discrète** en haut de l'écran après un clip ou un enregistrement (désactivable), et un **aperçu flottant** au choix pour les clips et les vidéos, à part de celui des captures et des GIF (Copier, Lire, Dossier, Supprimer). Avec « Bip sonore », un clip et le début et la fin d'un enregistrement ont leurs propres sons, différents du bip des captures.
- **Onglets de la galerie** : le menu latéral montre, sous « Galerie », un onglet par type, chacun avec son nombre : Tout, Photos, GIF, Vidéos, Clips (à la place du menu des types). Un petit bouton à flèche les plie ou les déplie. L'onglet est retenu.
- **Page « Galerie »** : un clic sur « Galerie » montre le logo de Shirokap aux couleurs du thème, qui **respire doucement** ou reste **fixe** (Paramètres > Apparence), avec dessous un bouton pour chaque onglet. L'animation ne tourne que quand la fenêtre est au premier plan, à 30 images par seconde au plus. Un onglet vide explique comment le remplir, avec un bouton pour le faire (Zone → GIF, démarrer un enregistrement, réglages vidéo). Aussi dans la palette de commandes (Ctrl+K).
  - **Dans la galerie** : clips et enregistrements apparaissent avec leur durée (et une étiquette « Clip » pour les clips). La visionneuse les lit (décodeurs de Windows, rien à télécharger) : lecture / pause (Espace ou un clic sur la vidéo), barre de progression à glisser, temps. Copier, renommer, favori, corbeille comme pour une capture.
- Deux nouveaux raccourcis dans Paramètres > Raccourcis > Vidéo, pris seulement une fois la vidéo activée.

### 1.4.6 — décembre 2026

- **Annotations sur les GIF** : « Annoter » dans l'éditeur de GIF remplace la barre d'outils par les outils de l'éditeur d'annotations (stylo, formes et flèches, surligneur, flou, texte, étapes numérotées), avec leur couleur et leur taille ; « Terminé » (ou Échap) revient au montage.
  - Chaque annotation reste modifiable : avec « Choisir », un clic la choisit pour la déplacer, tirer ses poignées (coins d'un rectangle, bouts d'une flèche), changer sa couleur ou sa taille ; double-clic sur un texte pour le modifier, Suppr pour l'enlever. Annuler / Rétablir marchent comme pour le reste du montage.
  - Une annotation est visible sur tout le GIF par défaut. Sous la frise, chacune a sa barre : tirer ses bouts choisit le passage où on la voit (aimantés à la tête de lecture et aux coupes), glisser la barre déplace ce passage. Un clic sur une barre choisit l'annotation. Comme dans n'importe quelle application, un clic dans le vide (autour de l'image, dans la barre d'outils, à côté des barres…) ne choisit plus rien et valide un texte en cours de saisie. Le survol d'une barre dit ce que c'est et quand on la voit, même si la barre est trop courte pour son nom.
  - Pendant la lecture, l'annotation choisie perd son cadre et ses poignées : on voit le rendu tel qu'il sera enregistré.
  - L'aperçu montre les annotations exactement comme elles seront enregistrées, flou compris.
- **Plus léger en mémoire** : l'éditeur de GIF garde les images compressées, comme dans le fichier, et ne décompresse que celle qu'il affiche : environ 5 à 10 fois moins de mémoire, et les gros GIF refusés jusqu'ici s'ouvrent. L'éditeur d'annotations garde une copie de l'image en moins.
- **Fermer avec des modifications demande d'abord** : « Fermer » dans l'éditeur de GIF et dans l'éditeur d'annotations demande confirmation s'il y a des modifications pas encore enregistrées, au lieu de tout perdre en un clic.
- **Galerie** : le menu des types (Tout / Images / GIF) affiche, à côté de son nom, le nombre de captures du type choisi.
- **Poids estimé à la demande** : nouveau réglage « Poids estimé automatique » (Paramètres > Capture > GIF animé, activé par défaut). Désactivé, l'éditeur de GIF affiche un bouton « Calculer » au lieu de recalculer le poids en arrière-plan après chaque changement.

### 1.4.5 — décembre 2026

- **Éditeur de GIF** (remplace l'outil de coupe de la 1.4.4) : « Modifier » dans la visionneuse, « Modifier le GIF » dans le menu du clic droit, ou « Modifier » dans l'aperçu flottant juste après un enregistrement. Une barre d'outils en haut, comme l'éditeur d'annotations :
  - **Rogner et couper, comme dans un logiciel de montage** : la frise montre tout le GIF. Le morceau choisi a deux poignées : les tirer rogne son début ou sa fin. « Couper », à côté de la tête de lecture, (ou S) coupe le morceau à cet endroit ; chaque coupe se voit par une barre nette entre les deux morceaux. « Supprimer » (Suppr) enlève le morceau choisi. Les passages enlevés restent visibles sur la frise, grisés et hachurés : tirer une poignée par-dessus les récupère. Le GIF enregistré passe directement d'un morceau gardé au suivant.
  - **Vitesse** de ×0,25 à ×4, au curseur ou à la valeur près.
  - **Recadrer** : tracer sur l'image la partie à garder et l'ajuster avec ses poignées ; « Valider » (Entrée) ou « Annuler » (Échap).
  - **Taille** : 100, 75, 50 ou 25 %, ou une largeur en pixels (la hauteur suit).
  - **Annuler / Rétablir** (Ctrl+Z, Ctrl+Y), pour chaque changement.
  - Sous le GIF : les boutons de lecture, puis la durée, le nombre d'images et la taille de sortie, et le **poids** : d'origine → estimé après les changements.
  - **Frise avec miniatures** et, en dessous, une règle avec un trait par image et le temps. Un clic ou un glisser déplace la tête de lecture, qu'on peut aussi attraper par sa poignée au-dessus de la frise (aimantée aux bords des morceaux, et les poignées à la tête de lecture), Ctrl + molette ou + / − zoome, la molette fait défiler. Espace lance ou met en pause (les passages enlevés sont sautés), ← et → avancent image par image, Début et Fin vont à la première et à la dernière image gardées.
  - « Enregistrer » écrit une copie (nom_edit.gif) ; « Plus… > Remplacer l'original » l'écrase après confirmation.
- **Filtre par type dans la galerie** : un seul menu « Tout / Images / GIF » à côté des dossiers, avec le nombre de chacun. Il se combine avec le dossier, les favoris et la recherche, et il est retenu. Il n'apparaît que si la galerie contient à la fois des images et des GIF.
- **Diaporama** : un GIF reste affiché jusqu'à la fin de son animation, même s'il dure plus longtemps que la durée du diaporama. Désactivable : « Laisser les GIF se finir » dans Paramètres > Apparence > Visionneuse.

### 1.4.4 — décembre 2026

- **Couper un GIF** : garder seulement un passage d'un GIF, par exemple pour enlever le clic sur « Arrêter » à la fin. Dans la galerie : « Couper » dans la visionneuse (à la place d'« Annoter »), « Couper le GIF » dans le menu du clic droit, ou « Couper » dans l'aperçu flottant juste après un enregistrement. Sous le GIF, des boutons de lecture : début du passage, image précédente, lecture/pause (le passage en boucle, Espace), image suivante (← →), fin du passage, avec le moment affiché. En dessous, une frise montre le passage gardé entre deux poignées à tirer ; « Début ici » et « Fin ici » les placent sur l'image affichée. « Enregistrer » écrit une copie (nom_edit.gif), « Plus… > Remplacer l'original » l'écrase après confirmation.
- **Pause pendant un enregistrement GIF** : un bouton pause dans la barre d'enregistrement ; le temps en pause n'est pas enregistré et ne compte pas dans les 60 secondes.
- **Compte à rebours avant un enregistrement GIF** (Paramètres > Capture > GIF animé, désactivé par défaut) : 3 secondes pour se préparer, affichées dans la barre.
- **Exe déplacé pendant que Shirokap tourne** (version portable) : le tray et la galerie ne s'ouvraient plus, car Shirokap relançait ses fenêtres depuis l'ancien emplacement. Il suit maintenant l'exe là où il est. Relancer l'exe pendant que Shirokap tourne ouvre sa galerie.
- **Avertissement quand la tâche administrateur lance un autre Shirokap** (exe déplacé, ou autre version gardée ailleurs) : au lieu d'ouvrir Paramètres > Système, Shirokap démarre dans le tray comme d'habitude, et un avertissement apparaît en haut à droite de la galerie quand on l'ouvre, quelle que soit la page, une fois par emplacement de l'exe. « Mettre à jour et redémarrer » fait pointer la tâche vers cet exe (Windows demande une confirmation) et relance Shirokap en tant qu'administrateur ; la croix le ferme, et le réglage reste dans Paramètres > Système > Démarrage. Il ne bloque rien. Dans le tray (les deux styles de menu), « Démarrer en administrateur » est alors décoché et signalé à mettre à jour : le cocher met la tâche à jour et relance Shirokap en tant qu'administrateur ; le menu moderne affiche aussi « Mettre à jour et redémarrer » avec une étiquette « exe déplacé ».
- Correction : le message affiché quand la tâche administrateur lance un autre Shirokap, et le réglage qui la fait pointer vers cet exe, montraient « {} » au lieu du chemin de l'exe.

### 1.4.3 — décembre 2026

- **Zone → GIF** : enregistre une zone de l'écran en GIF animé (raccourci Ctrl+Shift+F11, ou le tray : Capturer > Zone → GIF). Une petite barre à côté de la zone montre la durée, avec Arrêter et ✕ (annuler) ; un cadre rouge montre ce qui est enregistré. Ni l'une ni l'autre n'apparaissent dans le GIF. Le même raccourci arrête aussi, et l'entrée du tray devient « Arrêter le GIF et l'enregistrer » pendant un enregistrement. Un enregistrement dure au plus 60 secondes. Le GIF est rangé comme une capture (dossier, nom, miniature, bip, aperçu) ; « Copier dans le presse-papiers » le copie en fichier, pour qu'il reste animé une fois collé dans une discussion ou un mail. Paramètres > Capture > GIF animé : images par seconde (10, 15, 20 ou 25) et pointeur de la souris visible ou non. Seules les parties qui changent sont enregistrées : un GIF d'interface reste léger.
- **Les GIF partout** : la galerie montre les GIF avec une étiquette « GIF » et les anime dans la visionneuse et le diaporama. Un GIF épinglé et l'aperçu flottant d'un GIF sont animés aussi. Copier (bouton, menu, Ctrl+C sur une épingle, dernière capture depuis le tray) copie un GIF en fichier. L'éditeur d'annotations intégré n'est pas proposé pour les GIF (l'animation serait perdue). Les GIF glissés sur la galerie sont importés.
- **Capture épinglée** : Ctrl + molette change son opacité (de 20 % à 100 %), pour la poser sur une autre appli comme un calque. La molette zoome maintenant autour de la souris, comme le double-clic. Ctrl+C copie l'image épinglée.
- **Démarrer en administrateur avec la version portable** : si la tâche planifiée lance un autre Shirokap (exe déplacé, ou nouvelle version téléchargée ailleurs), Shirokap ne lui passe plus la main. Il tourne sans droits administrateur et ouvre une fois Paramètres > Système, où « Mettre à jour » fait pointer la tâche vers cet exe (Windows demande une confirmation). Si l'autre Shirokap tourne déjà en tant qu'administrateur, un message le dit au lieu de ne rien faire. Après « Redémarrer en administrateur », les paramètres se rouvrent sur la page Système.

### 1.4.2 — décembre 2026

- **Démarrer en administrateur** (Paramètres > Système > Démarrage, sous « Lancer avec Windows ») : les raccourcis marchent alors aussi au-dessus des applications lancées en tant qu'administrateur (Gestionnaire des tâches, certains jeux). Shirokap démarre à l'ouverture de session par une tâche planifiée : Windows demande une confirmation une seule fois, à l'activation, puis plus au démarrage. Lancer Shirokap depuis le menu Démarrer passe par la même tâche. Un bouton redémarre Shirokap en tant qu'administrateur tout de suite. Aussi dans le tray (Réglages > Démarrer en administrateur, dans les deux styles de menu) : l'activer de là redémarre Shirokap en tant qu'administrateur une fois la confirmation de Windows donnée. Le glisser-déposer depuis l'Explorateur vers la galerie ne marche pas dans ce mode (protection de Windows). Désactiver l'option, ou désinstaller, retire la tâche (Windows demande une confirmation).
- **Redimensionner une capture épinglée** en tirant ses bords ou ses coins (elle garde ses proportions), avec la molette comme avant, ou avec + et − par paliers (Ctrl marche aussi). Double-clic : taille réelle (100 %), encore une fois : retour à la taille de départ ; 1 et 0 font pareil. La taille en % s'affiche un instant, et une petite poignée apparaît dans le coin au survol.
- Les limites de taille d'une capture épinglée suivent maintenant sa taille réelle (de 10 % à 400 %), quelle que soit la mise à l'échelle de Windows.

### 1.4.1 — décembre 2026

- **Loupe pendant la sélection d'une zone** : les pixels autour de la souris, agrandis, avec la position et la couleur du pixel visé. Les flèches du clavier déplacent la souris d'un pixel (Maj : 10) pour une sélection au pixel près. Désactivable dans Paramètres > Capture ou depuis le tray (Réglages > Loupe pendant la sélection).
- La taille de la sélection s'affiche sur une étiquette sombre, lisible sur tous les fonds.
- **Noms de fichiers** : nouvelles variables {app} (programme de la fenêtre active, par exemple « chrome »), {year}, {month} et {day}.
- **Sous-dossiers par mois** (« 2026-12 »), en plus des sous-dossiers par fenêtre : Paramètres > Fichiers > Sous-dossiers, ou le tray (Réglages > Sous-dossiers : Aucun / Fenêtre / Mois).

### 1.4.0 — décembre 2026

- **Texte d'une zone (OCR)** : sélectionne une zone, son texte est copié dans le presse-papiers. Shirokap utilise la reconnaissance de texte intégrée à Windows : hors ligne, rien n'est envoyé nulle part. Nouveau raccourci (Ctrl+F11 par défaut), aussi dans le tray (Capturer > Zone → texte) et dans Paramètres > Raccourcis.
- **Rogner dans l'éditeur** : nouvel outil Rogner, annulable avec Ctrl+Z comme le reste ; ce qu'on dessine ensuite reste au bon endroit.
- **Aperçu flottant après une capture** (désactivé par défaut, Paramètres > Capture ou tray > Réglages) : une vignette s'affiche quelques secondes en bas à droite, avec Copier, Annoter, Épingler et Supprimer. Elle ne prend pas le focus, se met en pause quand la souris passe dessus et n'apparaît pas dans les captures suivantes.

### 1.3.5 — décembre 2026

- Nouveau `NOTICE.md` : conditions supplémentaires permises par la section 7 de la GPL-3.0. Les copies doivent garder la mention « auteur original : Saishiiro » et le lien vers le projet original ; les versions modifiées doivent le signaler et utiliser un autre nom et un autre logo. La licence reste la GPL-3.0. La rubrique À propos et la fenêtre des licences l'affichent, et l'installateur l'inclut.

### 1.3.4 — décembre 2026

- Captures au-dessus des jeux en plein écran : Shirokap utilise sa propre capture d'écran, qui écarte la première image fournie par Windows quand une appli en plein écran est au premier plan et passe par la duplication du bureau si besoin. Certains jeux OpenGL en plein écran peuvent encore donner une image figée : active leur option de compatibilité s'ils en ont une, ou passe-les en mode sans bordure ou fenêtré.
- Correctif : une capture pouvait apparaître dans la galerie avec une miniature grise si la galerie la lisait pendant son écriture. Les images sont maintenant écrites sous un nom provisoire, puis renommées une fois complètes ; leur miniature est créée avant.
- Le programme de fond rend à Windows la mémoire utilisée par une capture juste après, au lieu de garder ce pic.
- Tout ce qui supprime (corbeille dans la barre de sélection, sur les miniatures et dans le menu du tray) est maintenant en rouge, dans une teinte lisible sur les thèmes clairs comme sombres. Les avertissements (raccourci déjà pris, touche seule, « En pause »), les icônes des notifications et l'étoile des favoris de la visionneuse ont le même traitement.

### 1.3.3 — décembre 2026

- Un raccourci pris par un autre programme est maintenant signalé : « déjà pris » dans le sous-menu Raccourcis du tray (les deux styles de menu), un avertissement dans Paramètres > Raccourcis et dans la fenêtre de raccourci, vérifié pendant la saisie. Le journal donne la raison exacte.
- Paramètres > Raccourcis explique pourquoi les raccourcis ne marchent pas quand une appli lancée en tant qu'administrateur est au premier plan.
- Menu moderne du tray : changer un réglage (format, résolution, écran, délai, intervalle du timelapse, interrupteurs après capture, lancement avec Windows, suspendre les raccourcis, timelapse marche/arrêt) ne ferme plus le menu : on peut en changer plusieurs d'affilée. La langue et le style du menu le ferment toujours, comme les actions.
- La pastille des choix en ligne (menu du tray et Paramètres) glisse jusqu'au nouveau choix en douceur, et la couleur du texte la suit. Les interrupteurs du menu du tray glissent aussi.
- L'infobulle de l'icône du tray indique quand la dernière capture a été prise (« Dernière capture : il y a 5 min »).
- Paramètres > Système > Dépannage : « Sauvegarder le journal » range le journal actuel dans une copie datée du même dossier (une seule gardée) et repart d'un journal vide, pratique pour signaler un bug ; « Vider le journal » (en rouge, avec confirmation) indique sa taille actuelle.
- Menu du tray > Dossiers : nouvelle entrée « Dossier des journaux » (les deux styles de menu).
- Paramètres > Capture : les boutons − / + de l'intervalle du timelapse avancent de 1 s (Maj : 10 s) au lieu de 5 s ; on peut toujours taper n'importe quelle valeur de 5 s à 1 h.

### 1.3.2 — novembre 2026

Le tray fonctionne maintenant tout seul, sans ouvrir la galerie.

- « Réglages rapides » devient « Réglages » : format, résolution, écran, délai et intervalle du timelapse en choix sur une ligne, les interrupteurs « Après une capture », changement du dossier des captures, lancement avec Windows, langue et style du menu (moderne ou système).
- Nouveau sous-menu « Raccourcis » : un clic sur un raccourci le change dans une petite fenêtre qui écoute les touches tout de suite (simple fenêtre Windows quand le menu est en style système).
- Les captures différées du menu utilisent le délai choisi.
- Les fenêtres ouvertes depuis le tray (galerie, paramètres, raccourci) s'ouvrent maintenant devant les autres ; « Ouvrir la galerie » revient sur l'onglet Galerie d'une fenêtre déjà ouverte.
- Une galerie ouverte reprend les réglages changés depuis le tray, sans perdre ses propres modifications non enregistrées.

### 1.3.1 — novembre 2026

- Vrai mode efficacité : les captures épinglées et la galerie en arrière-plan affichent maintenant la feuille du Gestionnaire des tâches (priorité basse + économie d'énergie), et retrouvent toute leur vitesse dès qu'on clique dessus. Le processus du tray reste en priorité normale pour que les raccourcis restent instantanés en jeu.
- Le build sur GitHub crée maintenant l'exe portable, le zip et l'installateur avec leurs SHA-256, et prépare un brouillon de release quand un tag de version est poussé.
- `tools/build-icons.py` reconstruit la police d'icônes ; le README explique comment ajouter une icône.
- Nettoyage du code (aucun changement visible).

### 1.3.0 — novembre 2026

Une refonte de toute l'interface : des panneaux flottants, des boutons qui disent ce qu'ils font, plus d'informations et moins de fausses manœuvres.

**Nouveau look**
- Panneaux arrondis flottants, navigation en pilules avec le logo, barre « Rechercher une commande… Ctrl K » en haut de chaque page, et pilule « Enregistrer » qui reste en bas de la fenêtre quand des réglages changent.
- Nouveau thème Shirokap, au mauve du logo avec un accent blanc (18 thèmes).
- Au premier lancement, le thème suit Windows : Clair ou Sombre.
- Fenêtre étroite : le menu latéral se replie tout seul et les barres d'outils passent à la ligne au lieu de déborder.

**Galerie**
- Nouvelle barre d'outils (recherche, tri, taille des miniatures, pastilles de dossiers et favoris) et barre flottante pour la sélection (comparer, copier, exporter, favori, corbeille).
- Visionneuse : nom et détails de la capture en haut, boutons nommés, boutons ronds précédente / suivante, image dans un panneau en retrait, renommage validé avec Entrée.
- Diaporama : pilule de progression dans la barre du haut (en plein écran, elle apparaît quand la souris bouge, comme la barre de zoom) et durée par image réglable (Paramètres > Apparence > Visionneuse).
- Comparateur : séparation avec une poignée ronde, étiquettes A et B, bouton pour les inverser.

**Statistiques**
- Tuiles pour les captures, l'espace utilisé, les favoris, la plus ancienne et la plus lourde.
- Des panneaux qui remplissent la page : 7 derniers jours, dossiers, calendrier d'activité avec la série en cours et le record, et heures de capture.

**Plus sûr**
- Une confirmation est demandée avant toute mise à la corbeille (sélection, bouton d'une miniature, clic droit, visionneuse).
- Les notifications restent un peu plus longtemps et proposent « Annuler » après une mise à la corbeille (les fichiers reviennent de la corbeille de Windows), un renommage ou une réinitialisation des réglages.

**Paramètres**
- Lignes regroupées, interrupteurs, sélecteurs en pilule, champs numériques avec − et +.
- Les raccourcis peuvent être écrits ou enregistrés, et une touche seule (F7, Pause…) marche aussi bien qu'une combinaison.
- À propos : copyright, licence GPL-3.0, lien vers le code source, et une fenêtre avec le texte complet des licences.

**Éditeur**
- Barre d'outils avec des outils nommés, menu Formes avec un petit dessin de chaque forme, réglages de l'outil sur leur propre ligne.
- La barre de zoom ne cache plus la souris, et un trait ne peut plus commencer sous elle.

**Menus**
- Palette de commandes avec des groupes, des icônes colorées, des aperçus de thèmes et des miniatures de captures.
- Menu du tray avec un en-tête, des tuiles rapides (écran, zone, galerie, pipette) et des interrupteurs ; « Paramètres… » marche aussi quand la galerie est déjà ouverte.
- Les menus déroulants restent dans la fenêtre et chaque ligne de menu a son icône.
- Écran d'accueil refait : choix de la langue et du thème, raccourcis, gestes de l'icône du tray, dossier des captures.

**Autres**
- La copie dans le presse-papiers après une capture est maintenant désactivée par défaut.
- Les tailles utilisent une virgule décimale en français, espagnol et allemand.
- L'installateur ajoute aussi les fichiers de licence GPL-3.0 et Lucide.

### 1.2.0 — novembre 2026

Une grosse mise à jour visuelle de la galerie : plus moderne, animée, avec des icônes.

**Animations**
- Les miniatures apparaissent en fondu, en cascade, et se soulèvent avec une ombre douce au survol.
- Ouverture d'une capture : elle vole de sa miniature à la visionneuse, et y retourne à la fermeture.
- Menu latéral, notifications et barre de sélection qui glissent ; changements d'onglet et de rubrique en fondu.
- Barres de statistiques qui poussent, cartes de thème et pastilles d'accent avec rebonds et ondes.

**Visionneuse et éditeur**
- Nouveau zoom : molette vers le curseur, glisser pour déplacer, double-clic (ajuster / taille réelle), + − 0 1, barre de zoom flottante.
- Zoom aussi dans l'éditeur intégré (déplacement au clic molette ou Espace + glisser).

**Apparence**
- 5 nouveaux thèmes (Glacier, Moka, Néon, Sakura, Ciel) : 17 au total.
- Changement de thème : un cercle part du clic et révèle le nouveau thème.
- Chaque thème a sa couleur d'accent, avec un bouton « Auto » pour la suivre.
- Icônes Lucide partout (menus, barres d'outils, éditeur, menu du tray, notifications) ; le menu latéral réduit affiche les icônes des onglets.
- Barre de titre assortie au thème (Windows 11), ombres douces, barres de défilement aux couleurs du thème.

**Confort**
- Palette de commandes (Ctrl+K) : onglets, rubriques des paramètres, thèmes, dossiers, tri, actions, et ouverture d'une capture par son nom ou sa date.
- Écrans vides soignés : galerie vide, recherche sans résultat, aucun favori, dossier vide, statistiques.
- Reflet animé pendant le chargement des miniatures.

**Performances**
- Mode économie d'énergie de Windows 11 (EcoQoS) pour le processus du tray (sauf pendant une capture) et pour la galerie en arrière-plan. La priorité reste normale : le Gestionnaire des tâches n'affiche donc pas sa feuille « Mode efficacité ».
- La liste des captures affichées est gardée en mémoire au lieu d'être recalculée à chaque image.

### 1.1.0 — novembre 2026

**Galerie**
- Bouton « Tout sélectionner » (devient « Tout désélectionner » quand tout ce qui est affiché est sélectionné).
- Bouton « Ouvrir le dossier » : ouvre le dossier des captures (ou le sous-dossier filtré) dans l'Explorateur.

**Éditeur**
- Bouton « Rétablir » à côté d'« Annuler », aussi avec Ctrl+Y ou Ctrl+Maj+Z.
- Le bouton « Annuler » s'affichait « Cancel » en anglais au lieu de « Undo » : corrigé.

**Tray**
- « Quitter » ferme maintenant toute l'appli : la galerie, la capture de zone et les captures épinglées aussi.

### 1.0.0 — novembre 2026

Première version stable.

**Langues**
- Interface en français et en anglais, plus espagnol, allemand et chinois (traductions non vérifiées).
- Mode « Automatique » qui suit la langue de Windows (anglais par défaut), réglable dans Paramètres > Système.
- Dates, tailles de fichiers et pluriels adaptés à chaque langue ; police chinoise de Windows chargée seulement quand elle est nécessaire.
- Installateur bilingue (français / anglais) ; journal en anglais.

**Divers**
- Nouveau son de capture, plus discret.
- Ordre du diaporama au choix (du plus ancien au plus récent par défaut).

### 0.12 — menu du tray
- Menu moderne de l'icône du tray : police Inter, coins arrondis, couleurs du thème, sous-menus sur le côté.
- Menu natif de Windows toujours disponible (Paramètres > Apparence).

### 0.11 — stabilité
- Journal des erreurs et des plantages, accessible depuis Paramètres > Système > Dépannage.
- Copie de secours d'une configuration illisible.
- Code de la galerie découpé en plusieurs fichiers, README complet.
- Installateur Inno Setup et compilation automatique sur GitHub.

### 0.10 — paramètres et apparence
- Paramètres rangés en rubriques, avec une explication pour chaque réglage.
- Écran d'accueil au premier lancement.
- 12 thèmes, couleurs d'accent rapides (dont blanc et noir), sélecteur de couleur maison.
- Réinitialisation par rubrique ou complète.

### 0.9 — éditeur
- Gomme, cercle de taille sous le curseur, curseur de texte clignotant.
- Menu « Formes » : rectangle, ellipse (vides ou pleins), ligne, flèche, flèche double.
- Confirmation avant de remplacer l'original.

### 0.6 à 0.8 — refonte de l'interface
- Barre latérale réductible (Ctrl+B), police Inter, palette sobre.
- Galerie : miniatures arrondies, boutons au survol, nom des fichiers, renommage, notifications.
- Visionneuse : barre d'outils regroupée, plein écran sur l'image seule (F11).

### 0.5 — capture
- Capture de zone sur n'importe quel écran, outil texte et étapes numérotées, enregistreur de raccourcis.
- Capture des jeux en plein écran améliorée (méthode Windows Graphics Capture).

### 0.4 — outils
- Éditeur d'annotations, capture épinglée, zone vers le presse-papiers, pipette, comparateur, glisser-déposer, export.

### 0.3 — galerie et tray
- Timelapse, liste noire de fenêtres, rangement automatique, statistiques, diaporama, nouveau menu du tray.

### 0.2 — premières fonctions avancées
- Capture 4K, capture de zone et de fenêtre, favoris, recherche, tri, thèmes clair et sombre.

### 0.1 — première version
- Capture par raccourci clavier, icône dans la zone de notification, galerie et paramètres.
