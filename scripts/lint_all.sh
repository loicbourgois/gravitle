#!/bin/sh
set -e
$HOME/github.com/loicbourgois/gravitle/scripts/lint_python.sh
$HOME/github.com/loicbourgois/gravitle/scripts/lint_slingshot.sh
$HOME/github.com/loicbourgois/gravitle/scripts/lint_gravithrust.sh
$HOME/github.com/loicbourgois/gravitle/scripts/lint_starlight.sh
