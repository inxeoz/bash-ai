# bash-ai

> Ask your shell for the command you meant to write.

<img src="https://img.shields.io/badge/runtime-bash-blue" alt="bash runtime"> <img src="https://img.shields.io/badge/jq-optional-lightgrey" alt="jq optional"> <img src="https://img.shields.io/github/license/inxeoz/bash-ai?color=lightgrey" alt="License">

The hard part of the terminal usually is not knowing what to do. It is remembering the exact flags, quoting, and pipeline shape.

`bash-ai` turns natural language into shell commands. Type a request and press Ctrl-G, and the generated command replaces your prompt line.

```bash
$ show top 5 largest files here     # type, then press Ctrl-G
$ find . -type f -printf '%s %p\n' | sort -nr | head -5
```

It does not run the command for you. You read it first, edit it if needed, then press Enter.

## Rust single binary (multi-shell)

The Rust implementation in `src/` builds one `bash-ai` binary. It owns all
query, provider, prompt, context, risk, history, search, and debrief logic.
Each shell only binds keys to `bash-ai` and puts the returned text on the
prompt line. The binary never runs a generated command.

The repo also ships a stripped Linux x86-64 release binary at `bin/bash-ai`.
`setup.sh` installs that file when present, and builds with `cargo` otherwise.

```bash
# Use the committed release binary
install -m 755 bin/bash-ai ~/.local/bin/bash-ai

# Or build from source
cargo build --release
install -m 755 target/release/bash-ai ~/.local/bin/bash-ai

bash-ai --status
```

Configuration stays env-var based (`BASH_AI_*` and provider keys).

Core CLI contract:

```text
bash-ai "query"                                      # generate a command
bash-ai --mode command --shell zsh "query"           # shell-specific syntax
bash-ai --mode answer "question"                     # teach / web search
bash-ai --mode coach --input "ls -la"                # 3-line coaching
bash-ai --mode explain --input "ls -la" --depth 2    # depth 1 / 2 / 3
bash-ai --mode debrief --last-command "ls /nope" --exit-code 2
bash-ai --mode status | --version | --help
bash-ai --mode note "text" | brief | forget | reset | depth
bash-ai --stage "query"                             # stage to pending file
bash-ai --mode pending | pop                         # check or take staged text
bash-ai --format json "query"                        # machine-readable glue
```

`--format json` returns `ok`, `mode`, `output`, `risky`, `risk_reason`, `fix`,
and `staged`. Shell adapters use it to show risk warnings and stage fixes.

### Shell bindings

Each adapter in `shells/` is thin glue around the binary:

- **bash:** source `shells/bash-ai.plugin.bash` from `~/.bashrc`. Keys:
  `Ctrl-G`, `Ctrl-F`, `Alt-o`, `Alt-e`, `Alt-n`. Works with `ble.sh`.
- **zsh:** source `shells/bash-ai.plugin.zsh` from `~/.zshrc`. ZLE widgets
  use `BUFFER`/`CURSOR` and `precmd_functions` for debriefs.
- **Nushell:** in `config.nu`, run
  `use /path/to/bash-ai/shells/bash-ai.nu *; bash-ai setup`.
  Keybindings call `commandline edit`; `pre_prompt` runs debriefs.

Set `BASH_AI_BIN` when `bash-ai` is not in `PATH`.

The original bash implementation (`bash-ai.plugin.bash` and `lib-bash/`)
remains in the repo for comparison and for the existing bash test suite.

## Why This Is Different

Most command help breaks your flow: search result, forum thread, copied snippet, little edits, fingers crossed.

`bash-ai` stays on the command line. It sends useful context with your request, including project type, nearby files, git state, and OS. That means "run tests" can become the right command for the directory you are already in.

It is also small by design: bash plus `curl` and `perl`, no Node runtime, no Python runtime. `jq` is optional.

## Install

1. Run the installer. It clones into `~/.config/bash-ai`, asks for your API key, and prints a block to paste. It does not edit `~/.bashrc`.

   ```bash
   ./setup.sh
   ```

2. Paste the printed block into `~/.bashrc`, then reload:

   ```bash
   source ~/.bashrc
   ```

3. Confirm the setup:

   ```bash
   bash-ai --status
   ```

Expected: your provider, `api_key: ***set`, `hints: errors`, `teach depth: 1`, and `local docs: 1`.

### Manual setup

Add this block to `~/.bashrc` before any `source` of the plugin:

```bash
export BASH_AI_PROVIDER="groq"
export GROQ_API_KEY="gsk-..."
export BASH_AI_GROQ_REASONING_EFFORT="low"
alias ,,='bash-ai '
source ~/path/to/bash-ai.plugin.bash
```

There is no config file. `bash-ai` reads plain env vars, so `~/.bashrc` is the config. Keep API keys out of public dotfiles.

### Quick start

After `source ~/.bashrc`, try these in order:

1. Type `show top 5 largest files here`, press `Ctrl-G`. Review the command, then press `Enter`.
2. Type `ls -la`, press `Alt-o`. Coaching prints three plain lines and leaves the line unchanged.
3. Type `tar -xzf archive.tar.gz`, press `Alt-e`. You see a command explanation.
4. Press `Alt-n` three times. `bash-ai --status` shows `teach depth: 2`, `3`, `1`.
5. Run `bash-ai note "this project uses make test"`, then `bash-ai brief`, then `bash-ai forget`.
6. Run `ls /no-such-path-xyz`. A short debrief prints and stages a fix. Press `Ctrl-G` on an empty prompt to insert it. Read it before you press `Enter`.

Run `./run-examples.sh` for 12 offline helping-hand checks, `./run-tests-bash.sh` for the unit tests, or see `all-examples.md` for step-by-step offline and live examples.

### ble.sh users

The default keys (`Alt-o`, `Alt-e`, `Alt-n`) work with ble.sh. After sourcing the plugin, check the bindings:

```bash
declare -p | grep -o "EDIT_COMMAND '_bash_ai_[a-z_]*'" | sort -u
```

Expected: `_bash_ai_answer`, `_bash_ai_coach`, `_bash_ai_explain`, `_bash_ai_teach_depth_cycle`, `_bash_ai_trigger`. Do not use `bind -x | grep` with ble.sh; its `bind -x` needs a key argument.

## Usage

### Ctrl-G (generate command)

Type a request on an empty prompt, press `Ctrl-G`. The current line is sent as a query and replaced with the generated command.

```bash
$ show what is using port 3000   # press Ctrl-G
$ lsof -i :3000
```

### Ctrl-F (teach mode)

`Ctrl-F` is for questions, not commands. Type a question and press `Ctrl-F`: the answer is printed to the terminal with properly formatted code examples.

```bash
$ show me a python example of reading a csv   # press Ctrl-F
```

### Direct commands

```bash
$ bash-ai "find large files modified this week"
$ bash-ai-answer "how to read a csv in python"
$ bash-ai-reset   # clear conversation memory
```

`bash-ai "query"` prints the command and stages it; pressing `Ctrl-G` on an empty line inserts it. `,, query` is a handy alias when you add `alias ,,='bash-ai '` in your config.

Answer mode searches the web for free:

- **Gemini provider**: real Google Search via the API's built-in `googleSearch` grounding.
- **Every other provider**: DuckDuckGo results (no API key) fed to the model; falls back to Bing on bot challenge.

## History

Prompts typed before `Ctrl-G`/`Ctrl-F` are saved as commented history entries via `history -s "# {prompt}"` + `history -a` (with `HISTIGNORE`/`HISTCONTROL` bypass and `set -o history`). `history | tail` shows `# how to run ssh` then `ssh user@hostname`; `up` shows `# how to run ssh` first (safe, `Enter` does nothing as `#` is a comment). Previously used `builtin history` which failed in some setups — now uses plain `history -s`.

## Features

* **Providers:** `anthropic`, `openai` / `openai-compatible` (LM Studio `http://localhost:1234/v1`, vLLM, LiteLLM, any proxy), `groq` (`openai/gpt-oss-20b`), `grok` (xAI), `gemini`, `mistral`, `qwen`, `ollama` (local), `custom` (`_bash_ai_query_custom`)
* **Generate:** `Ctrl-G` turns `how to run ssh` → `ssh user@hostname` in place (edit then `Enter`); `bash-ai "query"` + `,,` alias + pending `Ctrl-G` on empty line
* **Teach mode:** `Ctrl-F` prints local docs, web search + fenced code (Gemini `googleSearch` or DuckDuckGo→Bing) + `bash-ai-answer`, depth levels 1 / 2 / 3, conversation `BASH_AI_CONVERSATION_TURNS=6`, markdown via `glow/mdcat/bat`
* **Helping hand:** `Alt-o` coaches on the current line; `Alt-e` explains a command or expands the last debrief; `Alt-n` cycles teach depth; failed commands print a short debrief and stage a fix for `Ctrl-G`
* **Safety:** risky `rm -rf /`, `mkfs`, `dd of=/dev/sda`, fork bomb etc → `Continue? [y/N]`; `curl -sN --connect-timeout 5 --max-time 60 --retry 2` + atomic `pending` + streaming
* **Config:** env vars only — set `BASH_AI_*` / `GROQ_API_KEY` in `~/.bashrc` before sourcing the plugin; unset vars fall back to built-in defaults; `setup.sh --remove` prints uninstall steps; `bash-ai --status` / `--version`
* **Context:** `pwd` + files + `node/rust/python` detection + `git branch/status` + `OS` sent with query


## Helping hand

bash-ai never runs a command for you. You press `Enter` for every command. The helper observes your shell, teaches, and stages fixes. You keep control.

| Key or command | Action |
| --- | --- |
| `Alt-o` | Explain the typed command in three short plain lines. State risky effects. Do not change the line. |
| `Alt-e` | Expand the last debrief after a failure. Otherwise explain the typed or staged command at the current depth. |
| `Alt-n` | Cycle teach depth: `1` hint, `2` flag breakdown, `3` full example with local `man` references. |
| `bash-ai coach "cmd"` | Same as `Alt-o`, without a key. |
| `bash-ai explain "cmd"` | Same as `Alt-e`, without a key. |
| `bash-ai debrief` | Diagnose the last failed command on demand. |
| `bash-ai note "text"` | Add a note to the session brief. |
| `bash-ai brief` | Show the session brief. |
| `bash-ai forget` | Clear the session brief. |

**Debrief:** when `BASH_AI_HINTS=errors` (default), a failed command prints a short cause. Secrets in the command and notes are masked before the API call. The fix appears as text and goes into the pending queue. Press `Ctrl-G` on an empty line to insert it.

bash-ai cannot capture the stdout or stderr of a command you type directly without intercepting `Enter`. To include an error message in the debrief, paste it on the prompt line and press `Alt-e`.

**Session brief:** an editable markdown file at `${XDG_CONFIG_HOME:-$HOME/.config}/bash-ai/brief.md`. It holds project facts, explicit notes, and preferences. bash-ai adds it to every request, capped at 1 KB. It does not log commands or infer personal facts.

**Local grounding:** answers use `--help`, `man`, and project files (`README.md`, `Makefile`, `package.json`) on your machine first, capped at 4 KB. Web search runs when local docs are missing or you ask for a wider answer. The doc cache lives in shell memory only.

## Adding a Provider

The provider layer is registry-driven. A new provider needs one file and two
registry edits:

1. Add its name to `_BASH_AI_PROVIDERS` in `lib-bash/providers/registry.bash`.
2. Add its metadata line to `_bash_ai_provider_spec()`:
   `label | model | url | key_envs (space separated) | key_mode`
   where `key_mode` is `required`, `optional`, or `none`.
3. Create `lib-bash/providers/<name>.bash` defining
   `_bash_ai_query_<name>()` (arguments: `query`, `mode`, `backend`) that
   prints the model's reply and returns nonzero on failure.
4. Add its `BASH_AI_<NAME>_*` defaults to `lib-bash/config.bash`.

Dispatch, `--status`, `--help`, and API-key validation pick the provider up
automatically. A provider file may also define two optional hooks:

- `_bash_ai_provider_<name>_precheck` — runs before the query; nonzero aborts.
- `_bash_ai_provider_<name>_validate` — extra configuration validation.

For OpenAI-compatible APIs, `lib-bash/providers/common.bash` provides
`_bash_ai_provider_extract_openai` for shared response parsing.


## Configuration

Everything is an env var in `~/.bashrc`, set before the `source` line. Anything you leave unset falls back to the default in `lib-bash/config.bash`; `bash-ai --status` prints what the plugin ended up with.

### Ready-to-paste config

Set only your provider and key. The other lines are optional:

```bash
export BASH_AI_PROVIDER="groq"
export GROQ_API_KEY="gsk-..."

# Optional helping hand settings (shown with their defaults)
export BASH_AI_COACH_KEY="\eo"          # Alt-o coaching
export BASH_AI_EXPLAIN_KEY="\ee"        # Alt-e explain / expand debrief
export BASH_AI_DEPTH_KEY="\en"          # Alt-n cycle teach depth
export BASH_AI_HINTS="errors"           # off | errors | ambient (reserved)
export BASH_AI_TEACH_LEVEL="1"          # 1 hint | 2 breakdown | 3 full
export BASH_AI_LOCAL_DOCS="1"           # 1 uses local --help and man first
export BASH_AI_SEARCH_BACKEND="auto"    # auto | gemini | ddg | off

alias ,,='bash-ai '
source "$HOME/.config/bash-ai/bash-ai.plugin.bash"
```

### Provider config

Switch providers with `BASH_AI_PROVIDER`:

```bash
export BASH_AI_PROVIDER="openai"
export OPENAI_API_KEY="your-key-here"
```

Any OpenAI-compatible endpoint works via the `openai` provider (or alias `openai-compatible`):

```bash
# LM Studio
export BASH_AI_PROVIDER="openai-compatible"
export BASH_AI_OPENAI_URL="http://localhost:1234/v1/chat/completions"
export BASH_AI_OPENAI_MODEL="your-model"

# vLLM / LiteLLM / Groq (via openai) / custom proxy
export BASH_AI_OPENAI_URL="https://proxy.example.com/v1/chat/completions"
export BASH_AI_OPENAI_API_KEY="sk-..."
```

Add command preferences without replacing the built-in quoting rules:

```bash
export BASH_AI_PROMPT_EXTEND="Prefer rg over grep, fd over find, and bat over cat."
```

Teach mode options:

```bash
export BASH_AI_SEARCH_BACKEND="auto"          # auto | gemini | ddg | off
export BASH_AI_SEARCH_MAX_RESULTS="5"
export BASH_AI_ANSWER_MAX_TOKENS="4096"
export BASH_AI_ANSWER_KEY="\C-t"              # rebind if you use Ctrl-F for forward-char
export BASH_AI_MARKDOWN_RENDERER="auto"       # auto | off | glow | mdcat | bat
export BASH_AI_MARKDOWN_THEME="auto"          # auto | light | dark
export BASH_AI_CONVERSATION_TURNS="6"         # 0 disables
```

Helping hand options:

```bash
export BASH_AI_COACH_KEY="\eo"                # Alt-o coaching
export BASH_AI_EXPLAIN_KEY="\ee"              # Alt-e explain / expand debrief
export BASH_AI_DEPTH_KEY="\en"                # Alt-n cycle teach depth
export BASH_AI_HINTS="errors"                 # off | errors | ambient (reserved)
export BASH_AI_TEACH_LEVEL="1"                # 1 | 2 | 3
export BASH_AI_DEBRIEF_TIMEOUT="5"            # seconds
export BASH_AI_LOCAL_DOCS="1"                 # 0 disables local grounding
export BASH_AI_BRIEF_FILE="$HOME/.config/bash-ai/brief.md"
export BASH_AI_CURL_MAX_TIME="60"             # seconds, used by _bash_ai_curl
```
