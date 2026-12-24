# AI-enabled terminal: base details

## Status

Design notes. `docs/ai-enabled-terminal-plan.md` holds the phased build plan.
`docs/assistant-mode-plan.md` stays the active plan for the current shell plugins.
No decision to build the terminal application exists yet.

## Base idea: script + terminal

An AI-enabled terminal has two parts:

1. **Shell integration script** — a small script loaded by bash, zsh, fish, or
   Nushell. It marks command start and command end, and emits command text,
   working directory, and exit status.
2. **Terminal application** — a program that owns a PTY, runs the developer's
   shell, and displays each command and its output as one structured block.

Together they give the AI exact command boundaries and exact output without
guessing from screen text. The script supplies shell facts that a PTY alone
cannot see. The app supplies the display and the block store that a script
alone cannot build.

```text
developer's shell  --loads-->  bash-ai-shell integration script
       |                              |
       | OSC 133 markers:             | exact command text, cwd, exit status
       | command start / end          |
       v                              v
              bash-ai-terminal (owns PTY, stores CommandBlock records)
                          |
                          v
                   bash-ai-core
     (provider, redact, prompt, context, risk, queue, render, search)
```

The same `bash-ai-core` code serves the existing `bash-ai` CLI and plugins.
The terminal does not replace the CLI when it ships. Developers can keep using
their current terminal with the plugins.

## What the script part gives

The integration script runs inside the shell. It gives:

- Exact command boundaries, without `tee` pipes or random marker tokens.
- Exact `cwd` at command start and exact `exit_code` at command end.
- OSC 133 escape sequences that the app reads to open and close a block.
- Support for external terminals when the developer does not use the app.
- Versioned files that ship with the application.

The script stays small. It does not call a provider and does not run commands
on its own.

## What the terminal part gives

The terminal application owns the PTY and the screen. It gives:

- One **CommandBlock** per command: header with command, cwd, exit status, and
  duration; body with captured stdout and stderr.
- Clean output capture for non-interactive commands, and metadata-only records
  for **Interactive command** runs such as `less`, `vim`, and `fzf`.
- Alternate screen, raw mode, resize, bracketed paste, and focus handling.
- Tabs, split panes, pane-scoped assistant context, scrollback search, and
  session restore from saved blocks.
- Inline file previews, `git diff` views, clickable paths and URLs, and
  highlighted errors.

The app can classify interactive programs from markers, alternate screen
entry, and raw mode. It does not need to rely only on a program name list.

## What becomes possible

| Capability | Custom scripts in a normal terminal | Script + terminal application |
| --- | --- | --- |
| Command generation (`Ctrl+G`) and staging | Yes, through the CLI and key bindings | Yes, into the active pane input |
| Assistant mode (`Ctrl+K`) with read-only tools | Yes, from `terminal.jsonl` or hook output | Yes, from exact `CommandBlock` records |
| Exact command output in AI context | Partial. Bash uses `tee`; Nushell hooks give metadata only | Yes, from the PTY and block store |
| Full-text history search over output | No | Yes, with a local event store and index |
| Block actions: explain, fix, summarize | No | Yes, on any selected block |
| Debrief with exact status and output | Partial. Depends on shell hook support | Yes, on the failed block |
| Clickable paths, inline previews, `git diff` | No | Yes |
| Split panes and pane scope | No | Yes |
| Session restore | No | Yes, by loading saved blocks |
| Workflows with step confirmation | Custom scripts only | Yes, in app data with secret scrubbing |
| Sharing blocks or workflows | Manual copy | Export to Markdown or a link, with scrubbing |

## Custom scripts or application

Choose the smallest layer that solves the problem.

**Custom shell script or current plugin**
- Use when you want command help in your existing terminal.
- Use when you need a small, focused hook for one shell.
- Cost: shell scripts to install and support. Output capture differs by shell.
  Bash captures stdout and stderr with `tee` and a random marker. Nushell hooks
  record command metadata only, so `bash-ai-capture "<command>"` wraps a
  command when you want its output saved.

**Installable integration scripts (`bash-ai-shell`)**
- Use when the terminal app needs exact metadata from many shells.
- Scripts emit OSC 133 markers and stay versioned with the app.
- Cost: one script set to maintain for each supported shell.

**Terminal application (`bash-ai-terminal`)**
- Use when you want structured blocks, output search, panes, session restore,
  and full assistant context.
- Cost: PTY management, terminal emulation, UI rendering, and event storage.
  See `docs/ai-enabled-terminal-plan.md` for the phases and open questions.

## Safety and privacy

The **Helping hand** role holds in every layer:

- bash-ai never runs a command without the developer's action. A **Suggested
  command** goes into the input line as a **Staged command**, and the developer
  presses `Enter`.
- Tools are read-only by default. Any execution tool needs a new ADR that
  changes `docs/adr/0001-helping-hand-no-execution.md`.
- Mask `Bearer`, `gsk-`, `sk-`, and `KEY=value` before any store write. Apply
  `redact()` again before every provider request, as in
  `docs/adr/0002-redact-command-output.md`.
- Run `risk::risk_reason()` on staged and recalled commands.
- Offer `BASH_AI_TERMINAL_LOCAL=1` to disable all network calls, including web
  search.

## Relationship to current bash-ai

`docs/adr/0003-record-terminal-commands-with-shell-hooks.md` rejected a custom
PTY terminal for the current `assistant` mode. Shell hooks with `tee` and an
interactive skip list stay the shipped path for the CLI and plugins.
A later terminal application supersedes that decision with a new ADR, because
it owns the PTY and ships integration scripts that provide exact boundaries.
See `docs/ai-enabled-terminal-plan.md` for that path.

## References

- `docs/ai-enabled-terminal-plan.md` — phased build plan and open questions.
- `docs/assistant-mode-plan.md` — active assistant mode plan.
- `docs/adr/0001-helping-hand-no-execution.md` — no command execution loop.
- `docs/adr/0002-redact-command-output.md` — redaction before provider calls.
- `docs/adr/0003-record-terminal-commands-with-shell-hooks.md` — shell hooks for
  terminal records.
- `docs/GLOSSARY.md` — product terms.
