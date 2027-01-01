# games/

Optional. Each subfolder is a full M.U.G.E.N game:

```
games/
  kof-mugen/
    chars/
    stages/
    data/          system.def, select.def, fight.def, …
  street-fighter-mugen/
    chars/
    stages/
    data/
```

When `games/` holds at least one valid folder (`chars/` plus a
`system.def` in `data/` or in the game root), rugen opens a launcher
instead of the usual title. Pick a game to load its own screenpack,
roster and stages. EXIT on that game's title returns to the launcher.

Without `games/`, rugen keeps today's single-game layout (`chars/` and
`stages/` next to the executable).

See [docs/games.md](../docs/games.md).
