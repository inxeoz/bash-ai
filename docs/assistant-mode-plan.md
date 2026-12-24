# Implementation plan: `assistant` mode for bash-ai

## Goal

bash-ai gives the AI local terminal context on `Ctrl+K` (`BASH_AI_ASSISTANT_KEY`).
The AI asks for more command details through six read-only tools, including web search.
The host stops the tool loop after 10 seconds.
The answer mixes Markdown text and one suggested command.
`Ctrl+G` on an empty line inserts that command on the prompt line.
bash-ai never runs a command.

The design keeps the **Helping hand** role from `docs/GLOSSARY.md`.
`Assistant mode` names the feature.
See `docs/adr/0001-helping-hand-no-execution.md`, `docs/adr/0002-redact-command-output.md`, and `docs/adr/0003-record-terminal-commands-with-shell-hooks.md`.
A future PTY-based terminal is planned separately in `docs/ai-enabled-terminal-plan.md`.

## Terminal record format

Each finished command produces one JSON line in `BASH_AI_TERMINAL_LOG`:

```json
{"id":178,"command":"cargo test","command_name":"cargo","exit_code":101,"cwd":"/home/you/project","stdout":"...","stderr":"...","interactive":false,"started_at":"2026-12-23T10:00:00Z"}
```

- `id` gives the command number for on-demand lookup.
- `command` holds the full command text.
- `command_name` holds the first program word.
- `exit_code` holds the command exit status.
- `cwd` holds the working directory.
- `stdout` holds captured standard output.
- `stderr` holds captured standard error.
- `interactive` marks a command that ran with a real TTY and has no captured output.
- `started_at` holds the start time in UTC.

For an interactive command, `stdout` and `stderr` hold `null`.
Example: `less README.md` produces a **Terminal record** with `interactive: true` and no output.

Mask `Bearer`, `gsk-`, `sk-`, and `KEY=value` in the shell before the write.
Apply `redact()` again in Rust before tool results go to a provider.

## Step 1: Record structured terminal data

- Add `src/terminal.rs`.
- Define a `CommandRecord` struct with the fields in the section above.
- Write records as JSON lines to `BASH_AI_TERMINAL_LOG`.
- Set the default path to `~/.config/bash-ai/terminal.jsonl`.
- Add `terminal::append()` and `terminal::context()`.
- Apply `redact()` in Rust before each write, and again before each provider request.
- Cap each log file at 10 MB and drop the oldest lines when the cap is reached.
- Truncate each output field to `BASH_AI_TERMINAL_OUTPUT_MAX` (default 2048 bytes).
- Keep 8 recent commands in the default context (`BASH_AI_TERMINAL_CONTEXT_COMMANDS`).
- Add `BASH_AI_TERMINAL_LOG`, `BASH_AI_TERMINAL_CONTEXT_COMMANDS`, and `BASH_AI_TERMINAL_OUTPUT_MAX` to `src/config.rs`.

## Step 2: Capture data in the shell (bash first)

- Add a recorder hook to `shells/bash-ai.plugin.bash` using `PROMPT_COMMAND`.
- For non-interactive commands, use separate `tee` streams for stdout and stderr.
- Write a random command marker to both streams before each command to lower attribution errors.
- Read the command from history and read the exit status.
- Skip `tee` for interactive commands. Run them with a real TTY and write metadata only (`interactive: true`, `stdout: null`, `stderr: null`).
- Default interactive skip list: `less`, `more`, `vim`, `vi`, `nvim`, `nano`, `fzf`, `htop`, `top`, `tmux`, `ssh`. Let the developer add names with `BASH_AI_TERMINAL_INTERACTIVE`.
- Mask `Bearer`, `gsk-`, `sk-`, and `KEY=value` strings in the shell before the write.
- Add `BASH_AI_TERMINAL_RECORD=0` to disable capture.
- Port the hook to `shells/bash-ai.plugin.zsh` (`preexec`/`precmd`) and `shells/bash-ai.nu` (`pre_prompt` and the post-execution hook) after the record format and tool loop are stable in bash.
- Keep the legacy `lib-bash/` implementation unchanged.

## Step 3: Add full directory and git context

- Add `git_details()` to `src/context.rs`.
- Return `None` outside a git work tree.
- Include branch, `git status --porcelain`, changed files, `git diff --stat`, recent `git log`, and remotes.
- Add `ls -la` output with a byte cap.
- Add `build_assistant(shell)` to join `build(shell)`, `git_details()`, and `ls -la`.
- Add an assistant system prompt in `src/prompt.rs`.
- State that tools are read-only.
- State that bash-ai never runs a command.

## Step 4: Add native tool calls

- Add `ToolSpec`, `ToolCall`, and `ToolResult` types to `src/provider/mod.rs`.
- Add a tool loop to `src/mode.rs` (`src/terminal.rs` and `src/context.rs` supply tool data).
- Let the model stop the loop when it writes the answer.
- Enforce a total 10-second ceiling per `Ctrl+K` call, configurable with `BASH_AI_ASSISTANT_MAX_SECONDS`. Disable provider retries in assistant mode so the ceiling covers all requests.
- Expose six read-only tools:
  - `get_command(id)` — full command, stdout, stderr, exit code, cwd, and `interactive`.
  - `list_commands(limit)` — recent command names and exit codes.
  - `git_details()` — full git state.
  - `list_files(dir)` — directory entries, capped at 100 entries.
  - `read_file(path)` — file text, capped at 4096 bytes (`BASH_AI_LOCAL_DOCS_MAX`).
  - `web_search(query)` — web results through the existing `search::web_search()` backends. Use local tools first. `BASH_AI_SEARCH_BACKEND=off` disables this tool.
- Add tool schemas and response parsing to `src/provider/anthropic.rs` and `src/provider/openai_compat.rs` first.
- Then add schemas and parsing to `src/provider/gemini.rs`, switch `src/provider/ollama.rs` to `/api/chat` for assistant mode, and handle `src/provider/custom.rs`.
- Keep the current single-turn path for all other modes.
- Keep no conversation history between `Ctrl+K` calls. The terminal log supplies memory.

## Step 5: Stage the suggested command

- Extract the last fenced shell block or `COMMAND:` line from the assistant answer.
- Stage that command with `queue::push()` when `--stage` is set.
- Add `risky` and `risk_reason` to the `pop` outcome in `src/mode.rs` with `risk::risk_reason()`. This also fixes the existing risk branch in the `Ctrl+G` handlers for debrief fixes.
- Render the answer text with `render::render_markdown()`.
- On the 10-second ceiling or when no command appears, print the answer, stage nothing, and show a short warning.

## Step 6: Add the `Ctrl+K` binding

- Add `Mode::Assistant` and the `assistant` word to `src/cli.rs`.
- Add `BASH_AI_ASSISTANT_KEY` with a default of `Ctrl+K` in `src/config.rs`. Follow the existing `BASH_AI_*_KEY` override pattern. Document that `Ctrl+K` replaces readline kill-to-end-of-line unless overridden.
- Bind the key in `shells/bash-ai.plugin.bash`. Call `bash-ai --mode assistant --stage --format json --input "$READLINE_LINE"`, then clear `READLINE_LINE` as answer mode does.
- Port the binding to `shells/bash-ai.plugin.zsh` (`$BUFFER`, `zle reset-prompt`) and `shells/bash-ai.nu` (`commandline`, `ExecuteHostCommand`) after bash is stable.
- Keep the current `Ctrl+G` behavior on a non-empty line. `Ctrl+G` on an empty line pops a staged command.

## Step 7: Add tests

- Add Rust tests for `CommandRecord` parsing, interactive records, redaction, caps, `git_details()`, context assembly, tool dispatch, command extraction, 10-second ceiling, and `pop` risk fields.
- Add Rust integration tests with a local mock server for the tool loop.
- Add bash tests for the recorder hook, interactive skip list, markers, shell masking, and `Ctrl+K` binding.
- Run `cargo test`, `scripts/run-tests-bash.sh`, and `scripts/run-examples.sh`.

## Risks and limits

- `tee` streams make shell stdout a pipe for non-interactive commands. The interactive skip list limits this to known programs and developer-added names.
- An unknown full-screen tool can still break under `tee`. Add its name to `BASH_AI_TERMINAL_INTERACTIVE`.
- A random marker token lowers the risk of wrong output attribution.
- Output from background jobs sometimes lands in the wrong record.
- Tool calling needs a model that supports native tools. Small local models often fail the tool loop.
- The 10-second ceiling can stop a call before a slow provider returns an answer.
- `Ctrl+K` replaces the default kill-to-end-of-line key unless the developer sets `BASH_AI_ASSISTANT_KEY`.

## Decisions

All open questions from the first draft are settled.

| Topic | Decision |
|---|---|
| Build location | Current Rust binary. No opencode or pi framework. |
| Role and name | **Helping hand** role, `Assistant mode` feature, read-only tools, no execution. |
| Terminal capture | Shell hook with `tee` for non-interactive commands and metadata-only records for interactive commands. Rejected a custom PTY terminal emulator. See ADR 0003. |
| Shell order | Bash first. Port zsh and Nushell after bash is stable. |
| Tool protocol | Native provider tool calls. |
| Tool stop | Model decides when to stop. Host enforces a 10-second total ceiling. |
| History | None between `Ctrl+K` calls. The terminal log supplies memory. |
| Web search | `web_search(query)` as a read-only tool. Local tools first. `BASH_AI_SEARCH_BACKEND=off` disables it. |
| Context size | 8 recent commands, 2 KB output per command, 10 MB log cap. |
| Provider order | `anthropic` and `openai_compat` first. Then `gemini`, `ollama` (`/api/chat`), and `custom`. |
| Output flow | Render Markdown answer, stage with `queue::push()`, insert with `Ctrl+G`. |
| Risk prompt | Compute `risky` and `risk_reason` in `pop`. |
| Key | `BASH_AI_ASSISTANT_KEY`, default `Ctrl+K`. |

See `docs/ai-enabled-terminal-plan.md` for the separate, later plan to build an AI-enabled terminal with a PTY and structured command blocks.
