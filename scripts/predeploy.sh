#!/bin/sh
set -e
echo "Predeploy - start"
echo "  rsync"
rsync -a --remove-source-files $HOME/github.com/loicbourgois/gravitle/docs/* \
    $HOME/github.com/loicbourgois/gravitle/bin/ || true
echo "  find"
find $HOME/github.com/loicbourgois/gravitle/docs/* -type d -empty -delete || true
echo "  rsync"
rsync -a --exclude-from=$HOME/github.com/loicbourgois/gravitle/front/deploy_ignore \
    $HOME/github.com/loicbourgois/gravitle/front/* \
    $HOME/github.com/loicbourgois/gravitle/docs/
echo "  cp"
cp $HOME/github.com/loicbourgois/gravitle/front/index.html \
    $HOME/github.com/loicbourgois/gravitle/docs/404.html
echo "Predeploy - ready"
