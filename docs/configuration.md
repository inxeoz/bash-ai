# Configuration

`bash-ai` reads plain environment variables. Unset variables use the defaults in
`lib-bash/config.bash` (bash plugin) and `src/config.rs` (Rust binary).

## Required variables

| Variable | Example | Purpose |
| --- | --- | --- |
| `BASH_AI_PROVIDER` | `groq` | Provider name. Defaults to `anthropic`. |
| `GROQ_API_KEY` | `gsk-...` | API key for the selected provider. |
| `BASH_AI_BIN` | `/home/you/.config/bash-ai/bin/bash-ai` | Binary path when `bash-ai` is not on `PATH`. |

Provider keys follow `<PROVIDER>_API_KEY` (for example `OPENAI_API_KEY`,
`GEMINI_API_KEY`, `ANTHROPIC_API_KEY`), or `<PROVIDER>_API_KEY` under
`BASH_AI_<PROVIDER>_API_KEY` for Groq.

Optional provider settings: `BASH_AI_<PROVIDER>_MODEL`, `BASH_AI_<PROVIDER>_URL`,
`BASH_AI_GROQ_REASONING_EFFORT`, `BASH_AI_OPENAI_THINKING`,
`BASH_AI_OPENAI_REASONING_EFFORT`, `BASH_AI_PROMPT_EXTEND`.

## Where to set them

### Nushell (default)

Set variables in `~/.config/nushell/config.nu`, then import the module and run
setup:

```nu
$env.BASH_AI_BIN = "/home/you/.config/bash-ai/bin/bash-ai"
$env.BASH_AI_PROVIDER = "groq"
$env.GROQ_API_KEY = "gsk-..."
use "/home/you/.config/bash-ai/shells/bash-ai.nu" *
bash-ai setup
```

`bash-ai setup` installs the Ctrl-G, Ctrl-F, and Ctrl-K bindings, the Alt-o,
Alt-e, and Alt-n bindings, plus the `pre_prompt` and `pre_execution` hooks.
Run it once at the end of `config.nu`. Debrief runs once per failed command
from the terminal record hook; `Ctrl+C` does not replay an old failure.
Because the module defines a `bash-ai` command, call the raw binary with
`^$env.BASH_AI_BIN --status` or `bash-ai --mode status`.

### Bash and zsh (optional)

Set variables in `~/.bashrc` or `~/.zshrc` before the plugin `source` line:

```bash
export BASH_AI_BIN="$HOME/.config/bash-ai/bin/bash-ai"
export BASH_AI_PROVIDER="groq"
export GROQ_API_KEY="gsk-..."
alias ,,='bash-ai '
source "$HOME/.config/bash-ai/shells/bash-ai.plugin.bash"
```

Run `source ~/.bashrc` to apply changes. Bash captures stdout and stderr for
terminal records. Nushell hooks record command metadata only; run
`bash-ai-capture "<command>"` to print output and save it in a full terminal
record. The quoted command runs through `sh -c`, so flags and pipes work.

You can load the same `KEY=value` file from both bash and Nushell. Put it at
`~/.config/environment.d/envvars.conf` with mode `600`, and source or parse it
from each shell config.

### systemd `environment.d`

`~/.config/environment.d/*.conf` is read by `systemd --user`, not by shells
directly. Use `KEY=value` syntax with no inline `#` comments and no spaces
around `=`:

```text
BASH_AI_BIN=/home/you/.config/bash-ai/bin/bash-ai
BASH_AI_PROVIDER=groq
BASH_AI_GROQ_REASONING_EFFORT=low
GROQ_API_KEY=gsk-your-real-key
```

After editing, run `systemctl --user daemon-reload` and start a new session.
Only processes launched by the systemd user manager inherit these variables.

## Optional settings

| Variable | Default | Purpose |
| --- | --- | --- |
| `BASH_AI_HINTS` | `off` | `off`, `errors`, or `ambient` (reserved). Set `errors` for automatic debriefs. |
| `BASH_AI_TEACH_LEVEL` | `1` | `1` hint, `2` flag breakdown, `3` full example. |
| `BASH_AI_LOCAL_DOCS` | `1` | `0` disables `man` / `--help` grounding. |
| `BASH_AI_SEARCH_BACKEND` | `auto` | `auto`, `gemini`, `google`, `ddg`, `bing`, or `off`. |
| `BASH_AI_SEARCH_MAX_RESULTS` | `5` | Maximum web results for answer mode. |
| `BASH_AI_ANSWER_MAX_TOKENS` | `4096` | Token budget for answer mode. |
| `BASH_AI_CONVERSATION_TURNS` | `6` | `0` disables follow-up context. |
| `BASH_AI_MARKDOWN_RENDERER` | `auto` | `auto`, `off`, `glow`, `mdcat`, or `bat`. |
| `BASH_AI_MARKDOWN_THEME` | `auto` | `auto`, `light`, or `dark`. |
| `BASH_AI_BRIEF_FILE` | `~/.config/bash-ai/brief.md` | Editable session brief. |
| `BASH_AI_PENDING_FILE` | `/tmp/bash-ai-pending` | Staged command file. |
| `BASH_AI_DEBRIEF_TIMEOUT` | `5` | Debrief request timeout in seconds. |
| `BASH_AI_CURL_MAX_TIME` | `60` | Provider request timeout in seconds. |
| `BASH_AI_ASSISTANT_KEY` | `\C-k` | Key for assistant mode. `Ctrl+K` replaces readline kill-to-end-of-line unless you set another key. |
| `BASH_AI_ASSISTANT_MAX_SECONDS` | `10` | Total ceiling for one assistant call. |
| `BASH_AI_TERMINAL_LOG` | `~/.config/bash-ai/terminal.jsonl` | Terminal record log (10 MB cap). |
| `BASH_AI_TERMINAL_CONTEXT_COMMANDS` | `8` | Recent commands included in the assistant context. |
| `BASH_AI_TERMINAL_OUTPUT_MAX` | `2048` | Maximum bytes per stdout or stderr field in a terminal record. |
| `BASH_AI_TERMINAL_RECORD` | `1` | `0` disables terminal capture. |
| `BASH_AI_TERMINAL_INTERACTIVE` | empty | Extra space-separated program names that run with a real TTY and get metadata-only records. |

Bash-only key bindings: `BASH_AI_COACH_KEY` (`\eo`), `BASH_AI_EXPLAIN_KEY`
(`\ee`), `BASH_AI_DEPTH_KEY` (`\en`), `BASH_AI_ANSWER_KEY` (`\C-f`),
`BASH_AI_ASSISTANT_KEY` (`\C-k`). Zsh uses the same `BASH_AI_*_KEY` values
and accepts both `^K` and `\C-k`. Nushell uses `BASH_AI_ASSISTANT_KEY` as a
keycode (`char_k` by default).

## Assistant mode

`Ctrl+K` asks for help with the current terminal state. bash-ai reads the
recent commands from `BASH_AI_TERMINAL_LOG` and uses six read-only tools:
`get_command`, `list_commands`, `git_details`, `list_files`, `read_file`, and
`web_search`. Set `BASH_AI_SEARCH_BACKEND=off` to disable `web_search`.
bash-ai never runs a command. It prints a Markdown answer and stages one
suggested command for `Ctrl+G` on an empty line.

Bash and zsh capture stdout and stderr with `tee` streams and a random marker.
Known interactive programs (`less`, `more`, `vim`, `vi`, `nvim`, `nano`, `fzf`,
`htop`, `top`, `tmux`, `ssh`, plus `BASH_AI_TERMINAL_INTERACTIVE`) run with a
real TTY and write `stdout: null` and `stderr: null`. Nushell hooks record
command metadata only; stdout and stderr stay empty strings there because
Nushell hooks cannot redirect command output. Nushell writes history one
prompt late, so the last command before exit is not recorded.

## Verify

Run `^$env.BASH_AI_BIN --status` (Nushell) or `bash-ai --status` (bash/zsh).
Expected: your provider, `api_key: ***set`, `hints: off`, `teach depth: 1`,
and `local docs: 1`.
