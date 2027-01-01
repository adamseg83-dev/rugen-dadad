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
| Later Android | the app's user data dir, same relative layout |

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

**Characters in `chars/` that `select.def` never names are left off the
classic grid**, matching MUGEN 1.1 and Ikemen GO. They remain on disk
and can still be started with `rugen play`. rugen's own Ink / Dojo
select (no classic `select.def`) still lists every fighter in `chars/`.

`[ExtraStages]` is the stage list when present; character-assigned
stages are added when `includestage` is not 0.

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
- Gamepad / touch mapping is out of scope for this phase; the launcher
  uses the same menu actions as the title screen.
