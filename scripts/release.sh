#!/bin/sh
set -e
$HOME/github.com/loicbourgois/gravitle/scripts/format.sh
$HOME/github.com/loicbourgois/gravitle/scripts/lint_all.sh
$HOME/github.com/loicbourgois/gravitle/scripts/build_starlight.sh
$HOME/github.com/loicbourgois/gravitle/scripts/test.sh
$HOME/github.com/loicbourgois/gravitle/scripts/bench.sh
$HOME/github.com/loicbourgois/gravitle/scripts/build_mining.sh
$HOME/github.com/loicbourgois/gravitle/scripts/generate.sh
$HOME/github.com/loicbourgois/gravitle/scripts/predeploy.sh
$HOME/github.com/loicbourgois/gravitle/scripts/front.sh &
$HOME/github.com/loicbourgois/gravitle/scripts/front_deployed.sh &
sleep 1
open "http://localhost:82/?debug=true&seed=0.6137747297407333&stars=1"
open "http://localhost:81/?seed=0.6137747297407333&stars=1"
