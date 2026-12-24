#!/usr/bin/env bash

# setup.sh - installs bash-ai:
#   1. clones the repo (--depth 1) into ~/.config/bash-ai
#   2. installs the release binary into ~/.config/bash-ai/bin/bash-ai (or builds it)
#   3. prints shell config blocks to paste (never edits your rc files)
#
# Config is just env vars, so there is no config file to generate.
#
# Usage: scripts/setup.sh [options] [repo-url] [install-dir]
#   repo-url     git URL to clone (default: this repo's origin)
#   install-dir  where the repo is cloned (default: ~/.config/bash-ai)
#
# Options:
#       --remove, --uninstall       print what to delete to uninstall
#   -h, --help                      show help

set -euo pipefail

DEFAULT_URL="$(git -C "$(dirname "$0")" remote get-url origin 2>/dev/null || true)"
DEFAULT_URL="${DEFAULT_URL:-git@github.com:inxeoz/bash-ai.git}"

# --- parse options -------------------------------------------------------
REMOVE=false
while [[ $# -gt 0 ]]; do
    case "$1" in
        --remove|--uninstall)
            REMOVE=true; shift ;;
        -h|--help)
            cat <<'HELP_EOF'
Usage: scripts/setup.sh [options] [repo-url] [install-dir]

Options:
      --remove, --uninstall       print what to delete to uninstall
  -h, --help                      show help

Examples:
  scripts/setup.sh                # clone, build Rust binary, print shell blocks
  scripts/setup.sh --remove       # print the uninstall steps
  scripts/setup.sh <repo-url> <dir> # install from a custom URL / location
HELP_EOF
            exit 0
            ;;
        --) shift; break ;;
        -*) echo "Unknown option: $1" >&2; echo "Try: ./setup.sh --help" >&2; exit 1 ;;
        *) break ;;
    esac
done

REPO_URL="${1:-$DEFAULT_URL}"
CONFIG_DIR="${2:-$HOME/.config/bash-ai}"

say() { printf '\033[1;36m==>\033[0m %s\n' "$*"; }

# --- 0. Handle --remove --------------------------------------------------
if [[ "$REMOVE" == true ]]; then
    say "nothing to automate - delete these yourself:"
    echo "    1. the bash-ai block in $HOME/.bashrc (or ~/.zshrc / config.nu)"
    echo "    2. rm -rf $CONFIG_DIR"
    echo "    (older installs also have $CONFIG_DIR/config.sh - delete it too)"
    exit 0
fi

say "bash-ai setup"
echo "    repo:  $REPO_URL"
echo "    into:  $CONFIG_DIR"

# --- 1. Clone (or update) the repo -------------------------------------
if [[ -d "$CONFIG_DIR/.git" ]]; then
    say "repo already cloned at $CONFIG_DIR, updating..."
    git -C "$CONFIG_DIR" pull --ff-only 2>/dev/null || echo "    (update skipped: uncommitted changes or no network)"
elif [[ -d "$CONFIG_DIR" ]] && [[ -n "$(ls -A "$CONFIG_DIR" 2>/dev/null)" ]]; then
    echo "error: $CONFIG_DIR is not empty and is not a git clone (pre-clone-into-config-dir install?)" >&2
    echo "       rm -rf $CONFIG_DIR && re-run, then paste the block setup.sh prints" >&2
    exit 1
else
    mkdir -p "$(dirname "$CONFIG_DIR")"
    git clone --depth 1 "$REPO_URL" "$CONFIG_DIR"
fi

# --- 2. Install the Rust binary -----------------------------------------
# The repo ships a Linux x86-64 release binary at bin/bash-ai. Build from
# source when that file is absent (for example on another architecture).
mkdir -p "$CONFIG_DIR/bin"
if [[ -x "$CONFIG_DIR/bin/bash-ai" ]]; then
    say "using the release binary in $CONFIG_DIR/bin/bash-ai"
elif [[ -f "$CONFIG_DIR/bin/bash-ai" ]]; then
    chmod 755 "$CONFIG_DIR/bin/bash-ai"
    say "using the release binary in $CONFIG_DIR/bin/bash-ai"
else
    say "building the Rust binary..."
    if ! command -v cargo >/dev/null 2>&1; then
        echo "error: cargo is required when no release binary is present. Install Rust from https://rustup.rs" >&2
        exit 1
    fi
    if ! (cd "$CONFIG_DIR" && cargo build --release --offline >/dev/null 2>&1); then
        (cd "$CONFIG_DIR" && cargo build --release)
    fi
    BUILT_BIN="${CARGO_TARGET_DIR:-$CONFIG_DIR/target}/release/bash-ai"
    install -m 755 "$BUILT_BIN" "$CONFIG_DIR/bin/bash-ai"
fi

# --- 3. Print the shell config blocks -----------------------------------
# Nothing is written to your rc files: the binary reads plain env vars.
printf 'Groq API key (gsk-...), or leave empty to set it later: '
read -r -s api_key || api_key=""
printf '\n'

if [[ -n "$api_key" ]]; then
    key_line="export GROQ_API_KEY=\"$api_key\""
else
    key_line='export GROQ_API_KEY="gsk-..."  # TODO: paste your key'
fi

if [[ -n "$api_key" ]]; then
    nu_key_line="\$env.GROQ_API_KEY = \"$api_key\""
else
    nu_key_line='$env.GROQ_API_KEY = "gsk-..."  # TODO: paste your key'
fi

cat <<EOF

# bash-ai - Nushell config (default)
# Append to ~/.config/nushell/config.nu, then restart Nushell.
\$env.BASH_AI_BIN = "$CONFIG_DIR/bin/bash-ai"
\$env.BASH_AI_PROVIDER = "groq"
\$env.BASH_AI_GROQ_REASONING_EFFORT = "low"
$nu_key_line
use "$CONFIG_DIR/shells/bash-ai.nu" *
bash-ai setup

# Optional extras
# \$env.BASH_AI_PROMPT_EXTEND = "Prefer rg over grep, fd over find, bat over cat."
# \$env.BASH_AI_HINTS = "errors"       # debrief on failed commands (off by default)
# \$env.BASH_AI_TEACH_LEVEL = "1"      # 1 hint | 2 breakdown | 3 full
# \$env.BASH_AI_LOCAL_DOCS = "1"       # use local --help and man first
# Note: use ^\$env.BASH_AI_BIN to call the raw binary from Nushell.

### bash (optional): append to ~/.bashrc, then: source ~/.bashrc
# export BASH_AI_BIN="$CONFIG_DIR/bin/bash-ai"
# export BASH_AI_PROVIDER="groq"
# $key_line
# alias ,,='bash-ai '
# source "$CONFIG_DIR/shells/bash-ai.plugin.bash"

### zsh (optional): append to ~/.zshrc, then: source ~/.zshrc
# source "$CONFIG_DIR/shells/bash-ai.plugin.zsh"

EOF

# --- 4. Verify setup ----------------------------------------------------
say "verifying setup..."

for cmd in bash perl; do
    if command -v "$cmd" >/dev/null 2>&1; then
        echo "  ✓ $cmd found"
    else
        echo "  ✗ $cmd missing"
    fi
done || true
for cmd in cargo jq nu; do
    if command -v "$cmd" >/dev/null 2>&1; then
        echo "  · $cmd found (optional)"
    else
        echo "  · $cmd not found (optional)"
    fi
done || true

if "$CONFIG_DIR/bin/bash-ai" --version >/dev/null 2>&1; then
    echo "  ✓ binary runs ($("$CONFIG_DIR/bin/bash-ai" --version))"
else
    echo "  ✗ binary failed to run"
fi || true

if command -v nu >/dev/null 2>&1; then
    if BASH_AI_BIN="$CONFIG_DIR/bin/bash-ai" nu -c "use \"$CONFIG_DIR/shells/bash-ai.nu\" *" >/dev/null 2>&1; then
        echo "  ✓ Nushell module parses"
    else
        echo "  ✗ Nushell module failed to parse"
    fi
fi || true

if bash -c "source \"$CONFIG_DIR/shells/bash-ai.plugin.bash\"" >/dev/null 2>&1; then
    echo "  ✓ bash adapter loads"
else
    echo "  ✗ bash adapter failed to load"
fi || true

[[ -n "$api_key" ]] || echo "  ! no API key given - set GROQ_API_KEY in your shell config"

echo '  next: paste the Nushell block into config.nu, then restart Nushell'
echo '        ^$env.BASH_AI_BIN --status              # verify configuration'
echo '        type a request, press Ctrl-K, then Ctrl-G on an empty line'
echo '        see docs/all-examples.md for step-by-step tests'
