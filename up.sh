#!/bin/sh
set -e
cd $HOME/github.com/loicbourgois/gravitle
$HOME/github.com/loicbourgois/gravitle/cli/scripts/format.sh
$HOME/github.com/loicbourgois/gravitle/cli/scripts/lint.sh
$HOME/github.com/loicbourgois/gravitle/scripts/lint_all.sh
git commit -am "up"
git push
git status
