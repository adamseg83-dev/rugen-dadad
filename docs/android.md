# Android

rugen builds an installable arm64 APK. The game runs offline. Online play
is optional and is not required to open the launcher or fight.

## Install the APK

```sh
scripts/android-apk.sh
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
```

`scripts/android-apk.sh release` builds a release APK. Sign it before
you ship it.

Needs a JDK 17+, the Android SDK (platform 34, build-tools 34), NDK, and
`cargo-ndk`. The script installs the Rust Android target and `cargo-ndk`
when they are missing. Set `ANDROID_HOME` if the SDK is not in
`~/android-sdk`.

## What the APK already contains

The APK always includes the engine screenpack (Shonen Ink and Dojo) and
the built-in stages (`training`, `ink_dojo`, `ink_arena`,
`night_festival`).

It does **not** include characters. Add your own fighters.

When `reference/mugen-1.1b1` was present at build time, the APK also
contains the shared fight files (`common1.cns` and the matching sounds
and sparks). A fight needs those files.

## Where games go

The bundled screenpack and fight data load from the app's private files.
They do not need an SD card, and they do not wait for the games folder.

First launch uses the app's private folder and asks for no storage
permission:

```text
/data/user/0/dev.rugen.app/files/rugen/
```

The app does not open the all-files access screen. That screen was being
relaunched until the phone stopped responding. A file manager on Android
13 usually cannot browse this private folder.

The chosen folder looks like this:

```text
rugen/
  games/     one folder per full MUGEN game
  chars/     single fighters
  stages/    single stages
  themes/    user themes
  touch.json saved touch layout
  README.txt
```

Put each game in `games/`:

```text
/data/user/0/dev.rugen.app/files/rugen/games/kof/
  chars/
  stages/
  data/system.def
  data/select.def
```

There is no limit on how many games you add. The launcher lists every
valid folder under `games/`.

A game folder is the same layout as on desktop. See [games.md](games.md).

The private folder is not visible in a normal file manager on Android 13.

## Characters and stages

By default the classic select lists every fighter in `chars/` and every
stage in `stages/`. `select.def` still sets the order of the names it
lists, and `hidden = 1` still hides a fighter. OPTIONS › GAMEPLAY ›
ROSTER › SELECT.DEF restores the classic rule: a name the file never
lists stays off the grid.

## Touch controls

A fight shows a d-pad, the six MUGEN buttons, START, and EDIT. Each
button has its own label.

EDIT opens the in-fight editor:

- Drag a button to move it.
- SIZE- / SIZE+ change the selected button.
- COLOR cycles its colour.
- TEXT sets a label. Two buttons cannot keep the same label.
- COMBO records a sequence. `D,B,D,B,a` on one button plays down, back,
  down, back, then punch. `B` and `F` follow the fighter's facing.
- ADD makes a new combo button. DEL removes the selected button.
- SAVE writes `touch.json`. DONE saves and leaves the editor.

Menus are used by tapping, the same way a mouse click works. A Bluetooth
or USB gamepad is read when Android reports it.

On desktop, `RUGEN_TOUCH=1` shows the same overlay so the layout can be
edited with the mouse.

## If the app closes on launch

The first line is written when the native library loads, before the rest of
startup. Android 13 usually hides this folder from the stock file manager:

```text
Android/data/dev.rugen.app/files/rugen/startup.log
```

A startup failure stays on screen, shows the last log lines, and has
**COPY LOG TO DOWNLOAD**. That writes `Download/rugen-startup.log`, which
a file manager can open. The same lines go to logcat under the tag `rugen`.
The phone tries OpenGL ES first, then Vulkan, because some Mali drivers
fail on Vulkan.

## Limits

- The APK is arm64-v8a.
- The desktop updater is off. Install a new APK to update.
- Clipboard copy of room codes is unavailable.
- A fight needs the shared MUGEN data. The build script copies it from
  `reference/mugen-1.1b1/data` when that tree has been fetched.
