# Record terminal commands with shell hooks

Assistant mode records finished commands through shell hooks and skips output capture for interactive commands. We rejected a custom PTY terminal emulator because a PTY supplies raw bytes but not command boundaries, working directory, or exit status. Those values still require shell hooks, so an emulator adds terminal emulation work on top of the same hooks.

## Consequences

- Non-interactive commands pass stdout and stderr through `tee`, which turns shell output into a pipe.
- Interactive commands such as `less`, `vim`, and `fzf` run with a real TTY and write metadata only.
- `BASH_AI_TERMINAL_RECORD=0` disables capture.
