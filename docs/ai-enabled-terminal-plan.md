# Plan: AI-enabled terminal (future project)

## Status

Not started. This plan records the shape of a later project. `docs/assistant-mode-plan.md` stays the active plan.
No decision to build this terminal exists yet. The open questions at the end wait for a later discussion.

## Scope: shell scripts and AI-enabled terminal

Ship and manage shell integration scripts as part of the product.
The terminal app owns a PTY and shows structured command blocks.
The scripts emit exact command boundaries, command text, cwd, and exit status to the app.
The same scripts carry bash-ai features into shells when the developer uses an external terminal.
This gives exact metadata without `tee` pipes or random marker tokens.
The cost is a set of shell scripts to install, version, and support across bash, zsh, fish, and Nushell.

## Goal

Build a terminal application that owns a PTY and shows commands and output as structured blocks.
Include every bash-ai feature, both inside the app and in external shells through the scripts.
Add Warp-like features: block output, search over past commands and output, AI command help, workflows, split panes, session restore, and sharing.
Keep the **Helping hand** role: bash-ai never runs a command without the developer's action.

## Relationship to bash-ai

ADR 0003 rejected a custom PTY terminal for `assistant` mode.
That decision still holds for the current plugin-only path in `docs/assistant-mode-plan.md`, which uses `tee` and an interactive skip list.
The terminal path supersedes ADR 0003 with a new ADR. It owns the PTY and ships shell integration scripts, so it gets exact command boundaries, cwd, and exit status without `tee`.

Split the current binary into a shared library before building the app:

```
bash-ai-core (library)
├── provider/*, registry.rs, config.rs, redact.rs, prompt.rs, search.rs
├── context.rs, localdocs.rs, conversation.rs, brief.rs
├── queue.rs, risk.rs, render.rs
└── terminal_event.rs (shared event schema)

bash-ai (CLI + shell plugins)             -> uses bash-ai-core
bash-ai-shell (integration scripts)       -> emits event markers to the CLI and the terminal
bash-ai-terminal (new application)        -> uses bash-ai-core
```

The CLI and plugins keep working for developers who stay in their current terminal.

## Phase 1: Core extraction and event schema

- Move provider, config, redaction, prompt, search, context, brief, conversation, risk, queue, and render code into `bash-ai-core`.
- Keep the CLI behavior and all existing tests unchanged.
- Define `TerminalEvent` and `CommandBlock` with these fields:
  - `id`, `session_id`, `pane_id`, `shell`, `source` (`pty` or `hook`)
  - `command`, `command_name`, `cwd`, `started_at`, `ended_at`, `exit_code`, `duration`
  - `interactive`, `output_ref`, `redacted`
- Store events in an append-only event store with a text index. SQLite with FTS5 is the leading candidate.
- Store large output as separate blobs so the event index stays small.
- Mask `Bearer`, `gsk-`, `sk-`, and `KEY=value` before the event store write.
- Apply `redact()` again before any provider request.

## Phase 2: PTY and terminal emulation

- Spawn the developer's shell in a PTY with `portable-pty`.
- Parse ANSI, CSI, and OSC sequences with the `vte` crate.
- Handle alternate screen, raw mode, cursor movement, scrollback, resize (`SIGWINCH`), bracketed paste, focus events, and key encoding.
- Keep PTY reads on a worker task so keystrokes never wait on output processing.
- Classify a command as interactive from shell integration markers, alternate screen entry, and raw mode. Do not rely on a program name list alone.
- Capture output for non-interactive commands into the current `CommandBlock`.
- Store metadata only for interactive commands, as agreed in the current design: `interactive: true`, `stdout: null`, `stderr: null`. Offer an opt-in setting to record interactive output later.

## Phase 3: Shell integration scripts

- Ship integration scripts for bash, zsh, fish, and Nushell as part of `bash-ai-shell`.
- Emit OSC 133 sequences for command start, command end with exit status, working directory, and command text.
- Use these markers to close a block and attribute its output. No `tee` pipes and no random marker tokens.
- Classify interactive commands from alternate screen entry and raw mode, with the script markers as the primary boundary source.
- Version the scripts with the application. Let the developer install or update them through an app command, and show a clear warning when a shell has no integration loaded.
- Use prompt detection only as a fallback for shells without integration. Mark those blocks as approximate.

## Phase 4: Block model and interface

- Show one `CommandBlock` per command. The header holds the command, cwd, exit status, and duration. The body holds the output.
- Let the developer collapse a block, copy it as text or Markdown, search inside it, and jump to it.
- Make file paths and URLs in output clickable. Show inline file previews and `git diff` views.
- Highlight failed commands and error lines.
- Support tabs, vertical and horizontal splits, pane focus, zoom, and a per-pane shell and cwd.
- Provide scrollback search and a command palette.
- Restore a session by loading saved blocks. Do not replay a dead PTY.

## Phase 5: All bash-ai features in the app

| bash-ai feature | Entry point | Core module | Change |
|---|---|---|---|
| Command generation (`Ctrl+G`) | Keybinding, palette | `prompt`, `provider`, `risk` | Stage command in the active pane input. Developer presses Enter. |
| Answer / Teach (`Ctrl+F`) | Keybinding, AI panel | `conversation`, `search`, `localdocs` | Keep depth levels 1 to 3 and web search. |
| Coach (`Alt+O`), Explain (`Alt+E`) | Keybinding, block action | `localdocs`, `prompt` | Explain the current line or a selected block. |
| Debrief | Opt-in on non-zero exit, or on a marked block | `redact`, `prompt` | Diagnose the failed block using exact exit status and output, then stage a fix. |
| Assistant mode (`Ctrl+K`) | Keybinding, AI panel | `terminal_event`, `context`, `provider` | Read from the event store instead of `terminal.jsonl`. Keep the six read-only tools and 10-second ceiling. `get_command(id)` and `list_commands` read exact command records. |
| Session brief (`note`, `brief`, `forget`) | Palette | `brief` | Unchanged. |
| Depth level, status, reset | Palette | `config`, `conversation` | Unchanged. |
| Markdown rendering | AI panel | `render` | Reuse. |
| Risk prompt | Before a staged command runs | `risk` | Reuse. |
| Redaction | Store write and provider call | `redact` | Reuse. |

## Phase 6: Warp-like features

- **History search**: search commands and output in the event store. Start with FTS5 queries such as "find the cargo test failure from yesterday". Add local embeddings later.
- **Command suggestions**: suggest commands as the developer types, from history, git state, and local docs. Tab accepts a suggestion. Never auto-run it.
- **Workflows and recipes**: save multi-step command lists in app data with variables. Ask for confirmation between steps. Export as YAML with secrets scrubbed. The shell integration script runs each step only after the developer confirms.
- **AI block actions**: explain a block, fix a failed block, summarize long output, turn output into a command, and suggest tests for a failure.
- **Sharing**: export a block or workflow as Markdown or a link. Scrub secrets and ask for confirmation before export.
- **Pane scope**: the assistant reads the active pane by default. The developer selects other panes to include.
- **Tools and MCP**: add agent tools later. Keep them read-only by default. Any execution tool needs a new ADR that changes ADR 0001.

## Phase 7: Security and privacy

- Mask secrets before the event store write. Apply `redact()` before every provider call.
- Add `BASH_AI_TERMINAL_LOCAL=1` to disable all network calls, including web search.
- Use the existing provider registry and environment variables for keys. Never store keys in the event store or in shared blocks.
- Keep auto-execution off. Every generated command lands in the input line for the developer to examine. Any future auto-run needs a new ADR and per-command confirmation.
- Run `risk::risk_reason()` on staged and recalled commands.
- Keep an audit log of AI requests: provider, mode, and a hash of the redacted prompt.

## Phase 8: Testing and validation

- Unit tests: VTE parser, event store, redaction, block model, context assembly, tool dispatch, and command extraction.
- Shell script tests for bash, zsh, fish, and Nushell. Examine OSC 133 markers, exit status, cwd, and command text.
- PTY integration tests with real shells that load the integration scripts.
- Interactive program tests with `less`, `vim`, and `fzf`. Include resize, bracketed paste, and background jobs.
- Fallback tests for shells without integration loaded.
- Mock provider server tests for the tool loop and the 10-second ceiling.
- UI snapshot tests for block rendering. Benchmark keystroke-to-screen latency and PTY-to-block latency.
- Run `cargo test`, `scripts/run-tests-bash.sh`, and `scripts/run-examples.sh` to keep the CLI path green.

## Phase 9: Delivery

- Ship one application plus shell integration scripts for Linux and macOS first. Add Windows ConPTY support later.
- Install or update the scripts with an app command and developer consent. Version them with the application so markers and event schema stay in step.
- Ship `bash-ai-terminal` beside `bash-ai`. Keep the existing CLI and shell plugins working for developers who stay in their current terminal.

## Open questions for the later discussion

1. Which rendering stack: `ratatui` with `crossterm`, a GPU-accelerated UI, or an embedded VTE widget?
2. Which event store: SQLite with FTS5, or append-only JSONL with a separate index?
3. Which shells get integration scripts in version 1, and in what order?
4. How does the app install and update the scripts? Options: a setup command, automatic update on startup, or bundled shell config.
5. Which Warp-like features ship in version 1?
6. How does sharing work: local files, a company server, or hosted links?
7. Does semantic history search use a local embedding model or a provider API?
8. Should any command ever auto-run? Current recommendation: no.
9. Does the terminal replace the `bash-ai` CLI, or stay a separate application?
