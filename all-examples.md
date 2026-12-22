# bash-ai use cases

Each section starts with a **need** a developer has. Then it shows the **way to work** with bash-ai and the expected result.

bash-ai never runs a command for you. You read the suggestion and press `Enter` when you are ready.

## Start here

```bash
cd /home/inxeoz/Work/2026-12-21-inxeoz-bash-ai
source ./bash-ai.plugin.bash
bash-ai --status
```

Expected: your provider, `api_key: ***set`, `hints: errors`, `teach depth: 1`, `local docs: 1`.

Default keys (they work with ble.sh): `Ctrl-G` generate, `Ctrl-F` teach mode, `Alt-o` coach, `Alt-e` explain, `Alt-n` depth.

---

## 1. Need: I know what I want, but not the exact command

**Way to work:** type the request and press `Ctrl-G`. bash-ai replaces the line with one command. It does not run it.

```bash
$ show top 5 largest files here     # press Ctrl-G
$ find . -type f -printf '%s %p\n' | sort -nr | head -5
```

From a script or another command, use `,,` (after `alias ,,='bash-ai '`) or `bash-ai "request"`. The command is staged; press `Ctrl-G` on an empty prompt to insert it.

**Expected:** one command on the line, ready for you to edit and run with `Enter`.

---

## 2. Need: I want to understand the command I already typed before I run it

**Way to work:** type the command and press `Alt-o` (coaching). Or run `bash-ai coach "command"`.

```bash
$ rm -rf ./build                    # press Alt-o
bash-ai: `rm -rf ./build` removes the ./build directory and its contents.
        The -r flag recurses and -f ignores missing files.
        Risk: high - check the path before you run it.
```

**Expected:** at most three plain lines. The prompt line stays unchanged. Destructive commands get a risk label.

Coaching reads the line as a **command**. For an English question, use section 4.

---

## 3. Need: I need more depth on a command (flags, caveats, manual references)

**Way to work:** type the command and press `Alt-e` (explain). Press `Alt-n` to cycle depth before you ask again:

| Depth | What you get |
| --- | --- |
| `1` | Short hint and the exact command (256 tokens) |
| `2` | Flag breakdown and one caveat (1024 tokens) |
| `3` | Full example and local `man` references (4096 tokens) |

Direct form: `BASH_AI_TEACH_LEVEL=2 bash-ai explain "tar -xzf archive.tar.gz"`.

**Expected:** an explanation framed by separators, at the depth you chose. `bash-ai --status` shows the current depth. `Alt-d` still deletes a word.

---

## 4. Need: I have a question, not a command

**Way to work:** type the question and press `Ctrl-F` (teach mode). Or run `bash-ai-answer "question"`.

```bash
$ what is ls                        # press Ctrl-F
```

**Expected:** an explanation with fenced code examples. Answers use local docs first (section 7), then web search when needed. Depth levels 1, 2, 3 apply here too (`Alt-n`). Follow-up questions keep the last six turns (`BASH_AI_CONVERSATION_TURNS=6`); run `bash-ai-reset` to clear them.

If you press `Alt-o` on `what is ls`, coaching will read `what` as a program name. That is why `Ctrl-F` is for questions.

---

## 5. Need: A command failed and I want to know why and what to run next

**Way to work:** just run your command. When it fails, `BASH_AI_HINTS=errors` (default) prints a short debrief and stages a fix through the pending queue.

```bash
$ ls /no-such-path-xyz
bash-ai: Cause: no such file or directory
bash-ai: fix staged - press Ctrl-G on an empty line to insert
$                                   # press Ctrl-G -> fix appears; read before Enter
```

To expand the debrief or include an error message, paste the error text on the prompt line and press `Alt-e`. To ask again after any command, run `bash-ai debrief`.

**Expected:** a short cause and, when a safe fix exists, a staged command. Nothing runs by itself. bash-ai masks `Bearer ...`, `gsk-...`, `sk-...`, and `KEY=value` before calling the provider.

Notes:
- bash-ai cannot capture stdout or stderr of a command you type directly without intercepting `Enter`. Paste the error on the prompt line to include it.
- An identical failed command does not repeat the debrief.
- Automatic debrief stays silent when the provider times out (`BASH_AI_DEBRIEF_TIMEOUT=5`) or fails. Use `Alt-e` or `bash-ai debrief` to retry.
- Set `BASH_AI_HINTS=off` to disable automatic debriefs. Manual `Alt-e` and `bash-ai debrief` still work.

---

## 6. Need: I keep explaining the same project facts

**Way to work:** keep an editable session brief. Add notes when you learn something about the project or your preferences.

```bash
bash-ai note "this project uses bash and perl; jq is optional"
bash-ai note "prefer rg over grep"
bash-ai brief
bash-ai forget
```

**Expected:** `bash-ai brief` shows `- this project uses bash and perl; jq is optional` and `- prefer rg over grep`. The file is `${XDG_CONFIG_HOME:-$HOME/.config}/bash-ai/brief.md`; you can edit it directly. bash-ai adds it to every request, capped at 1 KB and redacted. It does not log your commands or infer personal facts.

---

## 7. Need: I want answers from my installed tools, not generic web text

**Way to work:** keep `BASH_AI_LOCAL_DOCS=1` (default). bash-ai reads `--help` first, then `man`, then `README.md`, `Makefile`, and `package.json` from the current directory. Total context is capped at 4 KB and cached in shell memory for the session.

Compare the two modes:

```bash
BASH_AI_LOCAL_DOCS=1 bash-ai explain "find . -type f"
BASH_AI_LOCAL_DOCS=0 bash-ai explain "find . -type f"
```

**Expected:** with `1`, the model sees `find --help` and project files; with `0`, it does not. Web search still runs in teach mode when local docs are missing.

---

## 8. Need: I work with ble.sh and need keys that actually bind

**Way to work:** use the defaults `Ctrl-G`, `Ctrl-F`, `Alt-o`, `Alt-e`, `Alt-n`. Check them after sourcing:

```bash
declare -p | grep -o "EDIT_COMMAND '_bash_ai_[a-z_]*'" | sort -u
```

**Expected:** `_bash_ai_answer`, `_bash_ai_coach`, `_bash_ai_explain`, `_bash_ai_teach_depth_cycle`, `_bash_ai_trigger`.

If a key fails to bind, bash-ai prints `bash-ai: Warning: key binding for ... failed`. Set another `BASH_AI_*_KEY` before sourcing. Do not use `bind -x | grep` with ble.sh; its `bind -x` needs a key argument.

---

## 9. Need: I want to verify the helper works after an update

**Way to work:** run the self-checks in order.

```bash
./run-examples.sh          # 12 offline helping-hand checks, no API call
./run-tests-bash.sh        # 282 unit tests
bash -n bash-ai.plugin.bash
bash-ai --status
```

**Expected:** `12 passed, 0 failed`, `282 passed, 0 failed`, no syntax error, and the status line shows your config.

`run-examples.sh` sources the updated plugin, uses a mock provider, and cleans up its temp files. It never calls the real provider and never runs a generated command.

---

## 10. Need: I want to test each behavior step by step without API calls

**Way to work:** start with this harness block **in the same shell** before any manual check. It replaces only the provider call, so brief injection and mode dispatch still run.

```bash
cd /home/inxeoz/Work/2026-12-21-inxeoz-bash-ai
source ./bash-ai.plugin.bash
export BASH_AI_PROVIDER="custom"
export BASH_AI_SEARCH_BACKEND="off"
export BASH_AI_BRIEF_FILE="$(mktemp)"
export BASH_AI_PENDING_FILE="$(mktemp)"
export BASH_AI_CONVERSATION_FILE="$(mktemp)"
MOCK_STATE="$(mktemp)"
MOCK_QUERY="$(mktemp)"

_bash_ai_query_custom() {
    printf '%s\n%s\n' "$2" "${BASH_AI_CURL_MAX_TIME:-}" > "$MOCK_STATE"
    printf '%s\n' "$1" > "$MOCK_QUERY"
    printf '%s\n' "$MOCK_REPLY"
}
_teach_mode()    { sed -n '1p' "$MOCK_STATE"; }
_teach_timeout() { sed -n '2p' "$MOCK_STATE"; }
_teach_query()   { cat "$MOCK_QUERY"; }
echo "HARNESS_READY=${MOCK_STATE:+yes}"
```

**Expected:** `HARNESS_READY=yes`. If `HARNESS_READY` is empty, stop and run this block. If you skip it, `bash-ai note ...` goes to the real provider as a natural language query.

Now run the checks below. They match the `C1`–`C12` labels printed by `./run-examples.sh`.

### C1 — Need: my notes stay private in the brief

```bash
bash-ai note "project uses make test"
bash-ai brief
bash-ai note "token GROQ_API_KEY=gsk_secret12345"
grep -c 'gsk_secret12345' "$BASH_AI_BRIEF_FILE"
bash-ai forget
bash-ai brief
```

Expected: `bash-ai: note saved`, `- project uses make test`, `0`, `bash-ai: brief cleared`, `bash-ai: brief is empty ...`.

### C2 — Need: my brief reaches the model

```bash
bash-ai note "prefer rg over grep"
MOCK_REPLY='ls -la'
bash-ai "list files" >/dev/null
echo "MODE=$(_teach_mode)"
grep -q 'Session brief:' "$MOCK_QUERY" && echo BRIEF_IN_QUERY
grep -q 'prefer rg over grep' "$MOCK_QUERY" && echo NOTE_IN_QUERY
```

Expected: `MODE=command`, `BRIEF_IN_QUERY`, `NOTE_IN_QUERY`.

### C3 — Need: coaching stays short and never edits my line

```bash
BASH_AI_LOCAL_DOCS=0
MOCK_REPLY=$'line one\nline two\nline three\nline four'
READLINE_LINE='rm -rf ./build'
bash-ai coach "$READLINE_LINE"
echo "LINE=[$READLINE_LINE]"
echo "MODE=[$(_teach_mode)]"
```

Expected: three lines only (no `line four`), `LINE=[rm -rf ./build]`, `MODE=[coach]`.

### C4 — Need: explanation follows the chosen depth

```bash
BASH_AI_LOCAL_DOCS=0
BASH_AI_TEACH_LEVEL=2
MOCK_REPLY='flag breakdown'
bash-ai explain 'tar -xzf file.tar.gz' >/dev/null
echo "MODE=[$(_teach_mode)]"
_teach_query | grep -o 'depth 2'
```

Expected: `MODE=[explain]`, `depth 2`.

### C5 — Need: depth cycles without touching word deletion

```bash
BASH_AI_TEACH_LEVEL=1
_bash_ai_teach_depth_cycle
_bash_ai_teach_depth_cycle
_bash_ai_teach_depth_cycle
echo "LEVEL=$BASH_AI_TEACH_LEVEL"
```

Expected: `teach depth 2`, `3`, `1`, `LEVEL=1`.

### C6 — Need: a failed command stages a fix

```bash
BASH_AI_LOCAL_DOCS=0
BASH_AI_DEBRIEF_TIMEOUT=4
MOCK_REPLY=$'Cause: no such file\nFIX: ls missing.tar.gz'
_BASH_AI_LAST_COMMAND='tar -xzf missing.tar.gz'
_BASH_AI_LAST_STATUS=2
_BASH_AI_LAST_DURATION=1
bash-ai debrief
echo "MODE=[$(_teach_mode)] TIMEOUT=[$(_teach_timeout)]"
echo "STAGED=[$(_bash_ai_queue_pop)]"
```

Expected: `bash-ai: Cause: no such file`, `MODE=[debrief] TIMEOUT=[4]`, `STAGED=[ls missing.tar.gz]`.

### C7 — Need: no unsafe fix when none exists

```bash
BASH_AI_LOCAL_DOCS=0
MOCK_REPLY=$'Cause: bad state\nFIX: none'
bash-ai debrief
_bash_ai_queue_has && echo UNEXPECTED_FIX || echo NO_FIX_STAGED

MOCK_REPLY='Error: provider down'
bash-ai debrief
_bash_ai_queue_has && echo UNEXPECTED_FIX || echo STILL_NO_FIX
```

Expected: `NO_FIX_STAGED`, `bash-ai: debrief unavailable`, `STILL_NO_FIX`.

### C8 — Need: secrets do not leave the shell

```bash
_bash_ai_observe_redact \
  'Authorization: Bearer abc123XYZ gsk_1234567890 sk-proj-abcdef123456 GROQ_API_KEY=gsk_secret123'
```

Expected: all four secret values become `***REDACTED***`.

### C9 — Need: local docs come from this machine and stay cached

```bash
BASH_AI_LOCAL_DOCS=1
DIR="$(mktemp -d)"
printf '#!/usr/bin/env bash\necho "faketool --help output: use --alpha and --beta"\n' > "$DIR/faketool"
chmod +x "$DIR/faketool"
PATH="$DIR:$PATH"
_BASH_AI_DOCS_KEY=""
_BASH_AI_DOCS_VALUE=""
bash-ai note "project uses make test"
_bash_ai_local_docs_into 'faketool --alpha'
printf '%s\n' "$_BASH_AI_DOCS_VALUE" | head -n 3
rm -f "$DIR/faketool"
_bash_ai_local_docs_into 'faketool --alpha'
printf '%s\n' "$_BASH_AI_DOCS_VALUE" | grep -q -- '--alpha and --beta' && echo CACHED
rm -rf "$DIR"
```

Expected: `Local docs (faketool --help)`, `--alpha and --beta`, `CACHED` after the fake tool is removed.

### C10 — Need: each mode uses a sensible token budget

```bash
_bash_ai_provider_init 'q' 'coach';   echo "coach=$_bash_ai_provider_max_tokens"
_bash_ai_provider_init 'q' 'debrief'; echo "debrief=$_bash_ai_provider_max_tokens"
BASH_AI_TEACH_LEVEL=1; _bash_ai_provider_init 'q' 'teach'; echo "depth1=$_bash_ai_provider_max_tokens"
BASH_AI_TEACH_LEVEL=2; _bash_ai_provider_init 'q' 'teach'; echo "depth2=$_bash_ai_provider_max_tokens"
BASH_AI_TEACH_LEVEL=3; _bash_ai_provider_init 'q' 'teach'; echo "depth3=$_bash_ai_provider_max_tokens"
_bash_ai_provider_init 'q' 'answer';  echo "answer=$_bash_ai_provider_max_tokens"
```

Expected: `coach=120`, `debrief=200`, `depth1=256`, `depth2=1024`, `depth3=4096`, `answer=4096`.

### C11 — Need: risky commands get flagged

```bash
_bash_ai_is_risky 'rm -rf /'            && echo RISKY || echo SAFE
_bash_ai_is_risky 'mkfs.ext4 /dev/sda1' && echo RISKY || echo SAFE
_bash_ai_is_risky 'git push --force'    && echo RISKY || echo SAFE
_bash_ai_is_risky 'ls -la'              && echo RISKY || echo SAFE
```

Expected: `RISKY`, `RISKY`, `RISKY`, `SAFE`.

### C12 — Need: staged commands reach my prompt only when I ask

```bash
_bash_ai_queue_push 'echo staged-command'
_bash_ai_queue_has && echo HAS_PENDING
READLINE_LINE=''
_bash_ai_trigger
echo "LINE=[$READLINE_LINE]"
_bash_ai_queue_has && echo STILL_PENDING || echo QUEUE_CLEARED
```

Expected: `HAS_PENDING`, `LINE=[echo staged-command]`, `QUEUE_CLEARED`.

Cleanup for the manual harness:

```bash
rm -f "$BASH_AI_BRIEF_FILE" "$BASH_AI_PENDING_FILE" "$BASH_AI_CONVERSATION_FILE" "$MOCK_STATE" "$MOCK_QUERY"
```

---

## 11. Need: something does not work — find the cause fast

| Symptom | Likely cause | Way to work |
| --- | --- | --- |
| `unbound keyseq: M-o` | Old key `\e?` still in shell | Reload the plugin. Old `\e?` migrates to `\eo`. |
| `Alt-d` deletes a word | Old depth key `\ed` still in shell | Reload. Old `\ed` migrates to `\en`. |
| `ble.sh (bind): missing option argument for -x` | Ran `bind -x \| grep` | Use `declare -p \| grep -o "EDIT_COMMAND '_bash_ai_[a-z_]*'"`. |
| `bash-ai: Warning: key binding for ... failed` | Key invalid under ble.sh | Set another `BASH_AI_*_KEY` before sourcing. |
| Repeated debrief output | Older installed clone loaded first | Reload the updated plugin or copy updated `lib-bash/*.bash` into `~/.config/bash-ai/lib-bash/`. |
| No automatic debrief | `BASH_AI_HINTS=off`, or provider timed out | Use `BASH_AI_HINTS=errors`, or press `Alt-e` / run `bash-ai debrief`. |
| `what is ls` explained as a shell command | Used `Alt-o` for a question | Use `Ctrl-F` for questions; `Alt-o` explains literal commands. |
| `Ctrl-F` reply is too short | `BASH_AI_TEACH_LEVEL=1` | Press `Alt-n` or set `BASH_AI_TEACH_LEVEL=3`. |
| `bash-ai note ...` generated a command | Manual harness not loaded | Run `./run-examples.sh`, or run the harness block in section 10 first. |
| `API Error: Invalid API Key` | `GROQ_API_KEY` replaced or unset | Restore your real key and reload `~/.bashrc`. |
