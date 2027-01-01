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

## Where games go

On the device, open the folder the launcher prints:

```text
Android/data/dev.rugen.app/files/rugen/
  games/     one folder per full MUGEN game
  chars/     single fighters
  stages/    single stages
  themes/    user themes
  touch.json saved touch layout
```

A game folder is the same layout as on desktop: `chars/`, `stages/`, and
`data/` with `system.def` and `select.def`. See [games.md](games.md).

The APK already contains the engine motif and, when the reference MUGEN
data was present at build time, `common1.cns` and the shared fight files.
Copy those into the content folder only if you want to replace them.

USB or a file manager can write that folder. No root is required.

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

## Limits

- The APK is arm64-v8a.
- The desktop updater is off. Install a new APK to update.
- Clipboard copy of room codes is unavailable.
- A fight needs the shared MUGEN data. The build script copies it from
  `reference/mugen-1.1b1/data` when that tree has been fetched.
