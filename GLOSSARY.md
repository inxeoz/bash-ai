# bash-ai

bash-ai is a shell helper that turns natural language into commands and teaches the developer while they work. The developer keeps control of every command.

## Language

**Helping hand**:
The role of bash-ai: it observes the shell, explains, and stages commands, but never runs a command on its own.
_Avoid_: Agent, task runner, copilot, autonomous assistant

**Staged command**:
A command placed on the prompt line for the developer to examine, edit, and run with Enter.
_Avoid_: Executed step, automatic action

**Coaching**:
A short explanation of a command the developer typed or staged, shown on request without changing the line.
_Avoid_: Generation, autocomplete, replacement

**Debrief**:
A short diagnosis shown after a command fails. It explains the cause and stages a fix without running it.
_Avoid_: Retry loop, auto-fix

**Session brief**:
An editable, persistent summary of the developer's project, preferences, and notes. bash-ai uses it as context for every request.
_Avoid_: Conversation memory, chat history

**Depth level**:
The amount of detail bash-ai prints for an answer, chosen by the developer.
_Avoid_: Verbosity, answer length

**Teach mode**:
The mode behind `Ctrl-F` and `bash-ai-answer`. It explains, gives examples, and lets the developer choose the depth of detail.
_Avoid_: Answer mode

**Nudge**:
A short, optional note about shell state that the developer can ignore.
_Avoid_: Ambient hint, notification

**Local grounding**:
The use of `man`, `--help`, and project files on the developer's machine as the source for an answer.
_Avoid_: Web search, grounding
