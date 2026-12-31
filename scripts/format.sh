#!/bin/sh
set -e
START_TIME=$SECONDS
cd $HOME/github.com/loicbourgois/gravitle/gravithrust
cargo +nightly fmt
cd $HOME/github.com/loicbourgois/gravitle/front/starlight/engine
cargo fmt
cd $HOME/github.com/loicbourgois/gravitle/front/starlight
dprint fmt
cd $HOME/github.com/loicbourgois/gravitle/front/slingshot
dprint fmt
cd $HOME/github.com/loicbourgois/gravitle
$HOME/github.com/loicbourgois/gravitle/.venv/bin/python -m ruff --quiet format
ELAPSED_TIME=$(($SECONDS - $START_TIME))
echo "✅ format - $ELAPSED_TIME s"
