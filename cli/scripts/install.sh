#!/bin/zsh
set -euo pipefail

cli_dir="${0:A:h:h}"
bin_dir="$HOME/.local/bin"
bash_completion_dir="$HOME/.local/share/bash-completion/completions"
zsh_completion_dir="$HOME/.local/share/zsh/site-functions"
zshrc="${ZDOTDIR:-$HOME}/.zshrc"

completion_marker="# Gravitle CLI completion"

mkdir -p "$bin_dir" "$bash_completion_dir" "$zsh_completion_dir"

# Resolve the toolchain from the CLI directory, not the caller's directory.
# Passing it explicitly avoids Rustup's implicit-override install warning.
active_toolchain="$(cd "$cli_dir" && rustup show active-toolchain)"
toolchain="${active_toolchain%% *}"
cargo "+$toolchain" install --path "$cli_dir" --root "$HOME/.local"

GRAVITLE_CLI_OUTPUT_DELEGATED=1 "$bin_dir/g" completions bash > "$bash_completion_dir/g"
GRAVITLE_CLI_OUTPUT_DELEGATED=1 "$bin_dir/g" completions zsh > "$zsh_completion_dir/_g"


mkdir -p "$(dirname "$zshrc")"
touch "$zshrc"

path_marker="# Gravitle CLI PATH"

if ! grep -Fqx "$path_marker" "$zshrc"; then
    cat >> "$zshrc" <<'EOF'

# Gravitle CLI PATH
if [[ ":$PATH:" != *":$HOME/.local/bin:"* ]]; then
    export PATH="$HOME/.local/bin:$PATH"
fi
# End Gravitle CLI PATH
EOF
fi

if ! grep -Fqx "$completion_marker" "$zshrc"; then
    cat >> "$zshrc" <<'EOF'

# Gravitle CLI completion
fpath=("$HOME/.local/share/zsh/site-functions" $fpath)
if (( ! $+functions[compdef] )); then
    autoload -Uz compinit
    compinit
fi
autoload -Uz _g
compdef _g g
# End Gravitle CLI completion
EOF
fi

printf 'Installed g to %s\n' "$bin_dir/g"
printf 'Ensure %s is on PATH.\n' "$bin_dir"
printf 'Zsh completion configured in %s. Start a new Zsh session to enable it.\n' "$zshrc"
printf 'Bash completion installed to %s/g.\n' "$bash_completion_dir"

echo "✅ Gravitle - CLI - install"
