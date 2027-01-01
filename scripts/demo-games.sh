#!/usr/bin/env bash
# Build two sample MUGEN games under games/ from the reference KFM pack
# and the repo's stages. Does not commit anything (games/ is gitignored).
set -euo pipefail
cd "$(dirname "$0")/.."
REF=reference/mugen-1.1b1
if [ ! -f "$REF/chars/kfm/kfm.def" ]; then
  echo "need reference/mugen-1.1b1 (run reference/fetch.sh mugen)" >&2
  exit 1
fi

copy_tree() {
  local src=$1 dst=$2
  mkdir -p "$dst"
  cp -a "$src"/. "$dst"/
}

make_game() {
  local id=$1 title=$2
  local root="games/$id"
  rm -rf "$root"
  mkdir -p "$root/chars" "$root/stages" "$root/data"
  copy_tree "$REF/data" "$root/data"
  copy_tree "$REF/font" "$root/font" 2>/dev/null || true
  # screenpack name shown on the launcher
  if grep -q '^name' "$root/data/system.def"; then
    sed -i "s/^name *= *.*/name = \"$title\"/" "$root/data/system.def"
  fi
}

# Game A: select.def order differs from alphabetical folder order.
# Two KFM copies (kfm720 portraits are 720p and cover the default 320x240 grid).
make_game kfm-dojo "KFM Dojo"
copy_tree "$REF/chars/kfm" games/kfm-dojo/chars/alpha
copy_tree "$REF/chars/kfm" games/kfm-dojo/chars/bravo
copy_tree "$REF/stages" games/kfm-dojo/stages
# drop a fighter that is not in select.def (must stay off the classic grid)
copy_tree "$REF/chars/kfm" games/kfm-dojo/chars/extra
cat > games/kfm-dojo/data/select.def << 'EOF'
[Characters]
bravo, stages/kfm.def
randomselect
,
alpha, stages/stage0.def

[ExtraStages]
stages/stage0.def
stages/kfm.def
EOF

# Game B: more slots than the 2x5 motif grid, so the select screen scrolls.
make_game kfm-arena "KFM Arena"
copy_tree motif/stages/training games/kfm-arena/stages/training
copy_tree motif/stages/ink_dojo games/kfm-arena/stages/ink_dojo
{
  echo "[Characters]"
  for i in $(seq -w 1 16); do
    copy_tree "$REF/chars/kfm" "games/kfm-arena/chars/kfm$i"
    # keep the def name; folder id is what select.def lists
    echo "kfm$i, stages/training.def"
  done
  echo "randomselect"
  echo
  echo "[ExtraStages]"
  echo "stages/training.def"
  echo "stages/ink_dojo.def"
} > games/kfm-arena/data/select.def

echo "wrote games/kfm-dojo and games/kfm-arena"
echo "run: cargo run --release -- --root . --window 1280x720"
