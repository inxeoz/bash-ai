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

### Bash and zsh

Set variables in `~/.bashrc` or `~/.zshrc` before the plugin `source` line:

```bash
export BASH_AI_BIN="$HOME/.config/bash-ai/bin/bash-ai"
export BASH_AI_PROVIDER="groq"
export GROQ_API_KEY="gsk-..."
alias ,,='bash-ai '
source "$HOME/.config/bash-ai/shells/bash-ai.plugin.bash"
```

Run `source ~/.bashrc` to apply changes.

### Nushell

Set variables in `~/.config/nushell/config.nu`, then import the module and run
setup:

```nu
$env.BASH_AI_BIN = "/home/you/.config/bash-ai/bin/bash-ai"
$env.BASH_AI_PROVIDER = "groq"
$env.GROQ_API_KEY = "gsk-..."
use "/home/you/.config/bash-ai/shells/bash-ai.nu" *
bash-ai setup
```

`bash-ai setup` installs the Ctrl-G, Ctrl-F, Alt-O, Alt-E, and Alt-N bindings
plus the `pre_prompt` debrief hook. Run it once at the end of `config.nu`.
Because the module defines a `bash-ai` command, call the raw binary with
`^$env.BASH_AI_BIN --status` or `bash-ai --mode status`.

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
| `BASH_AI_HINTS` | `errors` | `off`, `errors`, or `ambient` (reserved). |
| `BASH_AI_TEACH_LEVEL` | `1` | `1` hint, `2` flag breakdown, `3` full example. |
| `BASH_AI_LOCAL_DOCS` | `1` | `0` disables `man` / `--help` grounding. |
| `BASH_AI_SEARCH_BACKEND` | `auto` | `auto`, `gemini`, `ddg`, or `off`. |
| `BASH_AI_SEARCH_MAX_RESULTS` | `5` | Maximum web results for answer mode. |
| `BASH_AI_ANSWER_MAX_TOKENS` | `4096` | Token budget for answer mode. |
| `BASH_AI_CONVERSATION_TURNS` | `6` | `0` disables follow-up context. |
| `BASH_AI_MARKDOWN_RENDERER` | `auto` | `auto`, `off`, `glow`, `mdcat`, or `bat`. |
| `BASH_AI_MARKDOWN_THEME` | `auto` | `auto`, `light`, or `dark`. |
| `BASH_AI_BRIEF_FILE` | `~/.config/bash-ai/brief.md` | Editable session brief. |
| `BASH_AI_PENDING_FILE` | `/tmp/bash-ai-pending` | Staged command file. |
| `BASH_AI_DEBRIEF_TIMEOUT` | `5` | Debrief request timeout in seconds. |
| `BASH_AI_CURL_MAX_TIME` | `60` | Provider request timeout in seconds. |

Bash-only key bindings: `BASH_AI_COACH_KEY` (`\eo`), `BASH_AI_EXPLAIN_KEY`
(`\ee`), `BASH_AI_DEPTH_KEY` (`\en`), `BASH_AI_ANSWER_KEY` (`\C-f`).

## Verify

Run `bash-ai --status` (bash/zsh) or `bash-ai --mode status` (Nushell).
Expected: your provider, `api_key: ***set`, `hints: errors`, `teach depth: 1`,
and `local docs: 1`.
