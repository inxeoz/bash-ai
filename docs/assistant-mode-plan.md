# Implementation plan: `assistant` mode for bash-ai

## Goal

bash-ai will give the AI full terminal context on `Ctrl+K`.
The AI will ask for more command details through read-only tools.
The answer will mix text and one suggested command.
`Ctrl+G` will copy that command to the prompt line.
bash-ai will never run a command.

## Terminal record format

Each finished command produces one JSON line in `BASH_AI_TERMINAL_LOG`:

```json
{"id":178,"command":"cargo test","command_name":"cargo","exit_code":101,"cwd":"/home/you/project","stdout":"...","stderr":"...","started_at":"2026-12-23T10:00:00Z"}
```

- `id` gives the command number for on-demand lookup.
- `command` holds the full command text.
- `command_name` holds the first program word.
- `exit_code` holds the command exit status.
- `cwd` holds the working directory.
- `stdout` holds captured standard output.
- `stderr` holds captured standard error.
- `started_at` holds the start time in UTC.

Apply `redact()` to `command`, `stdout`, and `stderr` before the write.

## Step 1: Record structured terminal data

- Add `src/terminal.rs`.
- Define a `CommandRecord` struct with the fields in the section above.
- Write records as JSON lines to `BASH_AI_TERMINAL_LOG`.
- Set the default path to `~/.config/bash-ai/terminal.jsonl`.
- Add `terminal::append()` and `terminal::context()`.
- Apply `redact()` before each write.
- Cap each log file at 10 MB.
- Truncate each output field.
- Add `BASH_AI_TERMINAL_CONTEXT_COMMANDS` and `BASH_AI_TERMINAL_OUTPUT_MAX` to `src/config.rs`.
- Add `BASH_AI_TERMINAL_LOG` to `src/config.rs`.

## Step 2: Capture data in each shell

- Add a recorder hook to `shells/bash-ai.plugin.bash`.
- Use `PROMPT_COMMAND` and separate `tee` streams for stdout and stderr.
- Add the same hook to `shells/bash-ai.plugin.zsh`.
- Use `preexec` and `precmd`.
- Add the same hook to `shells/bash-ai.nu`.
- Use `pre_prompt` and the post-execution hook.
- Write a random command marker to both streams before each command.
- Read the command from history.
- Read the exit status.
- Mask `Bearer`, `gsk-`, `sk-`, and `KEY=value` strings in the shell before the write.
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
- Add a tool loop to `src/mode.rs`.
- Stop after 4 tool rounds.
- Expose five read-only tools:
  - `get_command(id)` — full command, stdout, stderr, exit code, and cwd.
  - `list_commands(limit)` — recent command names and exit codes.
  - `git_details()` — full git state.
  - `list_files(dir)` — directory entries.
  - `read_file(path)` — bounded file text.
- Add tool schemas and response parsing to `src/provider/openai_compat.rs`.
- Add tool schemas and response parsing to `src/provider/anthropic.rs`.
- Add tool schemas and response parsing to `src/provider/gemini.rs`.
- Switch `src/provider/ollama.rs` to `/api/chat` for assistant mode.
- Add tool schemas there.
- Keep the current single-turn path for all other modes.

## Step 5: Stage the suggested command

- Extract the last fenced shell block or `COMMAND:` line from the assistant answer.
- Stage that command with `queue::push()` when `--stage` is set.
- Add `risky` and `risk_reason` to the `pop` outcome in `src/mode.rs`.
- Show the existing risk prompt on staged fixes in the bash, zsh, and Nushell `Ctrl+G` handlers.
- Render the answer text with `render::render_markdown()`.

## Step 6: Add the `Ctrl+K` binding

- Add `Mode::Assistant` and the `assistant` word to `src/cli.rs`.
- Bind `Ctrl+K` in `shells/bash-ai.plugin.bash`.
- Call `bash-ai --mode assistant --stage --format json --input "$READLINE_LINE"`.
- Bind `Ctrl+K` in `shells/bash-ai.plugin.zsh`.
- Use `$BUFFER` and `zle reset-prompt`.
- Bind `Ctrl+K` in `shells/bash-ai.nu`.
- Use `commandline` and `ExecuteHostCommand`.
- Keep the current `Ctrl+G` behavior on a non-empty line.

## Step 7: Add tests

- Add Rust tests for `CommandRecord` parsing, redaction, caps, `git_details()`, context assembly, tool dispatch, and command extraction.
- Add Rust integration tests with a local mock server for the tool loop.
- Add bash tests for the recorder hook, markers, and `Ctrl+K` binding.
- Run `cargo test`, `scripts/run-tests-bash.sh`, and `scripts/run-examples.sh`.

## Risks and limits

- `tee` streams make shell stdout a pipe.
- Full-screen tools such as `vim`, `less`, and `fzf` often behave differently.
- A random marker token lowers the risk of wrong output attribution.
- Output from background jobs sometimes lands in the wrong record.
- Tool calling needs a model that supports tools.
- Small local models often fail the tool loop.
- `Ctrl+K` replaces the default kill-to-end-of-line key.

## Open questions

1. Do you accept the `tee` tradeoff for stdout and stderr?
2. Do you want native provider tool calls or a text tool protocol?
3. Which shells must support `Ctrl+K` now?
4. How many recent commands enter the default context? My suggestion is 8 commands, with 2 KB of output for each.
5. How many tool rounds do you allow? My suggestion is 4 rounds.
6. Should `assistant` keep conversation history between `Ctrl+K` calls? My suggestion is no, with the terminal log as memory.
7. Should web search run in `assistant` mode? My suggestion is no, with local context only.
8. Should `Ctrl+K` replace the default kill-line key?
