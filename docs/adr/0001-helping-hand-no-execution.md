# Helping hand, no command execution loop

bash-ai stages commands and teaches; it does not run commands or drive multi-step tasks. We rejected an autonomous task mode because it turns the plugin into another agent CLI and takes control away from the developer. The developer presses Enter for every command, and the agentic behavior lives in the observe-and-teach loop instead.
