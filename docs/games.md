# Multi-game launcher

rugen can host several full M.U.G.E.N games side by side. This is the
desktop half of a later Android port: paths stay relative to the library
root, with no desktop-only APIs.

## Layout

Put a `games/` folder next to `chars/` and `stages/`:

| Install | `games/` lives in |
|---------|-------------------|
| Portable zip / tarball / `cargo run` | the game folder (`--root`) |
| Linux package (`/usr/bin/rugen`) | `~/.local/share/rugen/games` |
| Android | the folder chosen on first launch: `/storage/emulated/0/rugen/games` or `/storage/<card-id>/rugen/games` |

Each game folder looks like a MUGEN install:

```
games/kof-mugen/
  chars/           fighters (folders, .zip, .rgc)
  stages/          stages (folders, .zip, .rgs)
  data/
    system.def     screenpack
    select.def     roster order
    fight.def      lifebars
    system.sff
    …
```

A folder counts as a game when it has `chars/` and a `system.def` in
`data/` or in the game root. The launcher lists games by the
screenpack's `[Info] name`, falling back to the folder name.

`rugen --game kof-mugen` skips the launcher and opens that folder.

## Single-game installs

If `games/` is missing or holds no valid game, rugen behaves as before:
the title screen, `chars/` and `stages/` of the library root.

## Classic select.def

A launched game (and any classic screenpack that ships `select.def`)
builds the select grid from `[Characters]`:

- Order is left to right, top to bottom, as written.
- `randomselect` is the random slot.
- A blank name or a lone comma is an empty slot.
- The second field, when it is not `key=value`, is that fighter's stage.
- `hidden = 1` drops the slot (Ikemen GO).
- A listed name that is not in `chars/` stays as an empty cell so the
  rest of the grid does not shift.

By default (`[game] roster = "auto"`) every fighter in `chars/` is
listed. Names in `select.def` keep that file's order; any other fighter
is added after them. `hidden = 1` still drops a slot.

`roster = "select"` restores the classic rule: a name `select.def`
never lists stays off the grid, matching MUGEN 1.1 and Ikemen GO.
OPTIONS › GAMEPLAY › ROSTER switches the two modes.

rugen's own Ink / Dojo select lists every fighter in `chars/`.

`[ExtraStages]` sets the stage order when present. In auto mode every
other stage is added after that list. Character-assigned stages are
added when `includestage` is not 0. In `select` mode only ExtraStages
and character-assigned stages are shown, unless that list is empty.

## Scrolling

`system.def` `[Select Info] rows` and `columns` are the **visible**
window. When the roster needs more rows, moving past the last visible
row scrolls the grid (and wrapping jumps to the other end). A roster
that already fits does not scroll.

## Android notes

- Keep `games/<id>/` as ordinary folders; do not bake desktop paths.
- Discover games by reading the directory, case-insensitively for ids.
- The launcher UI is the same TOML screens as desktop (`ui/launcher.toml`).
- Content conversion (`cache/`, `.rgc`) already goes through the vfs.
- The first launch asks for internal storage or the SD card. Put games
  in `games/` inside the folder the app creates. See [android.md](android.md).
- The launcher lists every valid game folder. There is no cap.
