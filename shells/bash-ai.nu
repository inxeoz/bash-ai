# bash-ai.nu — Nushell adapter for the Rust `bash-ai` binary.
# Usage in config.nu:
#   use /path/to/bash-ai/shells/bash-ai.nu *
#   bash-ai setup
#
# The binary owns all query, provider, prompt, risk, and debrief logic.
# This module only binds keys, reads and sets the prompt line, and handles hooks.

def ai-bin []: nothing -> string {
    $env.BASH_AI_BIN? | default "bash-ai"
}

def ai-call [
    query: string = ""
    --mode: string = "command"
    --format: string = "json"
    --shell: string = "nushell"
    --input: string
    --last-command: string
    --exit-code: int
    --depth: int
    --stage
]: nothing -> any {
    mut args = ["--mode" $mode "--shell" $shell "--format" $format]
    if $stage { $args = ($args | append "--stage") }
    if $input != null { $args = ($args | append ["--input" $input]) }
    if $last_command != null { $args = ($args | append ["--last-command" $last_command]) }
    if $exit_code != null { $args = ($args | append ["--exit-code" ($exit_code | into string)]) }
    if $depth != null { $args = ($args | append ["--depth" ($depth | into string)]) }
    let b = (ai-bin)
    let out = if ($query | str trim) == "" {
        ^$b ...$args
    } else {
        ^$b ...$args $query
    }
    if $format == "json" { $out | from json } else { $out }
}

def ai-mask [text: string]: nothing -> string {
    $text
    | str replace --all --regex '(?i)(Bearer\s+)[A-Za-z0-9._\-]+' '$1***REDACTED***'
    | str replace --all --regex '\b((?:gsk|sk-ant|sk|xai|pk)[_-])[A-Za-z0-9_\-]{6,}' '$1***REDACTED***'
    | str replace --all --regex '(?i)\b([A-Za-z_][A-Za-z0-9_]*(?:KEY|TOKEN|SECRET|PASSWORD)\s*=\s*)([^\s;]+)' '$1***REDACTED***'
}

def ai-terminal-interactive [name: string]: nothing -> bool {
    let extra = ($env.BASH_AI_TERMINAL_INTERACTIVE? | default "" | str trim | split row --regex '\s+' | where {|x| $x != "" })
    let list = (['less' 'more' 'vim' 'vi' 'nvim' 'nano' 'fzf' 'htop' 'top' 'tmux' 'ssh'] | append $extra)
    $name in $list
}

def ai-terminal-program [cmd: string]: nothing -> string {
    let words = ($cmd | str trim | split row --regex '\s+' | where {|w| $w != "" })
    mut idx = 0
    while $idx < ($words | length) {
        let w = ($words | get $idx)
        if ($w =~ '^[A-Za-z_][A-Za-z0-9_]*=') or (['sudo' 'command' 'time' 'env'] | any {|p| $p == $w }) {
            $idx = $idx + 1
            continue
        }
        return ($w | str replace --regex '^.*/' '')
    }
    ""
}

# Ctrl-K: ask the assistant (read-only tools) and clear the prompt line.
export def "bash-ai-assistant" [] {
    let line = (commandline)
    let res = (ai-call --mode assistant --format json --stage --input $line)
    let text = if ($res.rendered? | default null) != null { $res.rendered } else { $res.output? | default "" }
    print $"\n-------------------------------\n($text)"
    let warning = ($res.warning? | default "")
    if ($warning | str length) > 0 {
        print $"\x1b[33m($warning)\x1b[0m"
    }
    print "-------------------------------\n"
    commandline edit -r ""
}

def ai-history-entry [] {
    try { history | last 1 | get 0? | default null } catch { null }
}

def ai-history-key [entry: any]: nothing -> string {
    let cols = ($entry | columns)
    if ("start_timestamp" in $cols) {
        $"ts:($entry.start_timestamp | into int)"
    } else if ("index" in $cols) {
        $"idx:($entry.index)"
    } else {
        $"cmd:($entry.command)"
    }
}

# Run an external command, print its output, and save a full terminal record.
# Usage: bash-ai-capture ls -la
#        bash-ai-capture sh -c 'ls | head -5'
export def --env "bash-ai-capture" [
    command: string
    ...args: string
] {
    let started = (^date -u +"%Y-%m-%dT%H:%M:%SZ" | str trim)
    let cwd = $env.PWD
    let bin = (ai-bin)
    let full = if ($args | is-empty) {
        $command
    } else {
        ([$command ...$args] | each { |a| if ($a | str contains ' ') { $'"($a)"' } else { $a } } | str join ' ')
    }
    let name = (ai-terminal-program $full)
    if (ai-terminal-interactive $name) {
        ^sh -c $full
        let code = ($env.LAST_EXIT_CODE? | default 0 | into int)
        let rec = {
            id: 0
            command: (ai-mask $full)
            command_name: $name
            exit_code: $code
            cwd: (ai-mask $cwd)
            stdout: null
            stderr: null
            interactive: true
            started_at: $started
        }
        ^$bin --mode terminal-record --input ($rec | to json -r) out+err> /dev/null
        $env.LAST_EXIT_CODE = $code
        return
    }
    let result = (^sh -c $full | complete)
    print -n $result.stdout
    print -n $result.stderr
    let rec = {
        id: 0
        command: (ai-mask $full)
        command_name: $name
        exit_code: $result.exit_code
        cwd: (ai-mask $cwd)
        stdout: (ai-mask $result.stdout)
        stderr: (ai-mask $result.stderr)
        interactive: false
        started_at: $started
    }
    ^$bin --mode terminal-record --input ($rec | to json -r) out+err> /dev/null
    $env.LAST_EXIT_CODE = $result.exit_code
}

# pre_execution hook: remember cwd before a command runs.
export def --env "bash-ai-terminal-preexec" [] {
    if (($env.BASH_AI_TERMINAL_RECORD? | default "1") == "0") { return }
    $env.BASH_AI_TERMINAL_CWD = $env.PWD
}

# pre_prompt hook: record the finished command as a terminal record.
# Plaintext history lags one prompt behind LAST_EXIT_CODE; SQLite history does
# not. Use the history exit_status when present, or the pending exit code.
# Hooks cannot capture stdout/stderr; non-interactive records have empty output.
export def --env "bash-ai-terminal-precmd" [] {
    if (($env.BASH_AI_TERMINAL_RECORD? | default "1") == "0") { return }
    let code = ($env.LAST_EXIT_CODE? | default 0 | into int)
    let entry = (ai-history-entry)
    if $entry == null {
        $env.BASH_AI_TERMINAL_PENDING_EXIT = $code
        if (($env.BASH_AI_TERMINAL_INIT? | default false) == true) {
            $env.BASH_AI_TERMINAL_INIT = false
            $env.BASH_AI_TERMINAL_HISTORY_START = ""
        }
        return
    }
    let cols = ($entry | columns)
    let exit_val = ($entry.exit_status?)
    let has_exit = ($exit_val != null)
    let pending_exit = if $has_exit {
        $code
    } else {
        let prev = ($env.BASH_AI_TERMINAL_PENDING_EXIT? | default $code | into int)
        $env.BASH_AI_TERMINAL_PENDING_EXIT = $code
        $prev
    }
    let key = (ai-history-key $entry)
    if (($env.BASH_AI_TERMINAL_INIT? | default false) == true) {
        $env.BASH_AI_TERMINAL_INIT = false
        $env.BASH_AI_TERMINAL_HISTORY_START = $key
        return
    }
    if $key == ($env.BASH_AI_TERMINAL_HISTORY_START? | default "") {
        return
    }
    $env.BASH_AI_TERMINAL_HISTORY_START = $key
    let cmd = ($entry.command | str trim)
    if ($cmd == "") or ($cmd | str starts-with "#") or ($cmd | str starts-with "_bash_ai_") or ($cmd | str starts-with "bash-ai") or ($cmd | str starts-with "bash-ai-capture") {
        return
    }
    let exit_code = if $has_exit { ($exit_val | into int) } else { $pending_exit }
    let name = (ai-terminal-program $cmd)
    let interactive = (ai-terminal-interactive $name)
    let cwd = if ("cwd" in $cols) and ($entry.cwd | str length) > 0 { $entry.cwd } else { ($env.BASH_AI_TERMINAL_CWD? | default $env.PWD) }
    let started = if ("start_timestamp" in $cols) {
        ($entry.start_timestamp | format date "%Y-%m-%dT%H:%M:%SZ")
    } else {
        (^date -u +"%Y-%m-%dT%H:%M:%SZ" | str trim)
    }
    let rec = {
        id: 0
        command: (ai-mask $cmd)
        command_name: $name
        exit_code: $exit_code
        cwd: (ai-mask $cwd)
        stdout: (if $interactive { null } else { "" })
        stderr: (if $interactive { null } else { "" })
        interactive: $interactive
        started_at: $started
    }
    let json = ($rec | to json -r)
    let bin = (ai-bin)
    ^$bin --mode terminal-record --input $json out+err> /dev/null
    if ($exit_code != 0) and (($env.BASH_AI_HINTS? | default "off") == "errors") {
        let key = $"($cmd)|($exit_code)"
        if ($env.BASH_AI_DEBRIEF_LAST_KEY? | default "") != $key {
            $env.BASH_AI_DEBRIEF_LAST_KEY = $key
            let res = (ai-call --mode debrief --stage --last-command (ai-mask $cmd) --exit-code $exit_code)
            if ($res.ok? | default false) {
                if $res.output != null and ($res.output | str trim) != "" {
                    print $"bash-ai: ($res.output)"
                }
                if $res.fix? != null and ($res.fix | str trim) != "" {
                    print 'bash-ai: fix staged - press Ctrl-G on an empty line to insert'
                }
            }
        }
    } else if ($exit_code == 0) {
        $env.BASH_AI_DEBRIEF_LAST_KEY = ""
    }
}

def ai-print-warning [msg: string] {
    print $"\n($msg)"
}

def ai-print-error [msg: string] {
    print $"\nERROR: ($msg)"
}

# Direct CLI entry: bash-ai "query", or bash-ai --mode answer "question".
# bash-ai never runs a command for you: review the line, then press Enter.
#
# Keybindings (installed by `bash-ai setup` in config.nu; active in emacs,
# vi_insert, and helix_insert modes):
#
#   Ctrl-G  Generate a command from the request on the prompt line.
#           Use when you know the goal but not the exact syntax or flags.
#             $ show top 5 largest files here   # press Ctrl-G
#             $ ls -la | sort-by size -r | first 5
#           On an empty line, inserts the staged command or failure fix instead.
#
#   Ctrl-F  Answer a question in place with formatted examples (local docs,
#           then web search). Use for "what is ...", "how do I ...", and
#           concept questions, not for generating a single command.
#             $ what is a Nushell range        # press Ctrl-F -> printed answer
#
#   Ctrl-K  Assistant mode: investigate with read-only tools (history,
#           terminal log, files, git, web), print a Markdown answer, and
#           stage one suggested command for Ctrl-G on an empty line.
#           Use when you need context before choosing a command. Set
#           BASH_AI_ASSISTANT_KEY to remap it and keep readline kill-line.
#             $ why did the last test fail     # press Ctrl-K, then Ctrl-G
#
#   Alt-o   Coach on the current line in at most three plain lines; the line
#           stays unchanged. Use to check effects and risk before running a
#           command you already typed.
#             $ rm -rf ./build                 # press Alt-o
#
#   Alt-e   Explain the current command at the current teach depth, or the
#           staged command when the line is empty (consumes the staged item).
#           Use for flag breakdowns, caveats, and expanding a debrief.
#             $ tar -xzf archive.tar.gz        # press Alt-e
#             $ <pasted error text>            # press Alt-e after a failure
#
#   Alt-n   Cycle teach depth 1 -> 2 -> 3 -> 1 (short hint / flags + caveat /
#           full example + man references). Use before Alt-e or Ctrl-F to
#           control answer length. Check with `^$env.BASH_AI_BIN --status`.
#
# Failed commands: set BASH_AI_HINTS=errors to print a short debrief and stage
# a fix on failure. Press Ctrl-G on an empty line to insert the fix, read it,
# then press Enter.
#
# Direct examples (call the binary as ^$env.BASH_AI_BIN because `bash-ai`
# resolves to this module inside Nushell):
#   bash-ai "show top 5 largest files here"            # generate and stage a command
#   bash-ai --mode answer "what is a Nushell table"    # teach / web search answer
#   bash-ai --mode coach --input "rm -rf ./build"      # three-line coaching
#   bash-ai --mode explain --input "tar -xzf archive.tar.gz" --depth 2
#   ^$env.BASH_AI_BIN --status                         # provider, hints, teach depth
#
# Setup in config.nu:
#   use /path/to/bash-ai/shells/bash-ai.nu *; bash-ai setup
export def main [
    query: string = "" # Natural language query or subcommand arguments
    --mode: string = "command" # Mode: command, answer, coach, explain, debrief, assistant, status
    --format: string = "text" # Output format: text or json
    --shell: string = "nushell" # Target shell for generated syntax
    --input: string # Current prompt line or command text ('-' reads stdin)
    --last-command: string # Last executed command for debrief
    --exit-code: int # Exit status of the last command
    --depth: int # Teach depth: 1, 2, or 3
    --stage # Atomically stage the result in the pending file
]: nothing -> any {
    ai-call $query --mode $mode --format $format --shell $shell --input $input --last-command $last_command --exit-code $exit_code --depth $depth --stage=$stage
}

# Ctrl-G: replace the prompt line with a generated command, or pop a staged fix.
export def "bash-ai-trigger" [] {
    let line = (commandline)
    if ($line | str trim) == "" {
        let res = (ai-call --mode pop)
        if $res.output != null and ($res.output | str length) > 0 {
            if ($res.risky? | default false) {
                ai-print-error $"⚠️  Risky staged command: ($res.output)"
                if ($res.risk_reason? | default "") != "" {
                    ai-print-error $"   (($res.risk_reason))"
                }
            }
            commandline edit -r $res.output
            commandline set-cursor -e
        } else {
            ai-print-warning 'Type a request and press Ctrl-G, or use: bash-ai "query"'
        }
        return
    }
    let res = (ai-call $line --mode command)
    if ($res.ok? | default false) and $res.output != null and ($res.output | str length) > 0 {
        if ($res.risky? | default false) {
            ai-print-error $"⚠️  Risky command detected: ($res.output)"
            if ($res.risk_reason? | default "") != "" {
                ai-print-error $"   (($res.risk_reason))"
            }
            ai-print-warning 'Review the command above and run it manually.'
            return
        }
        commandline edit -r $res.output
        commandline set-cursor -e
    } else {
        ai-print-error '❌ Failed to generate command'
        if $res.output != null { ai-print-error $res.output }
    }
}

# Ctrl-F: answer a question in place with formatted output.
export def "bash-ai-answer" [] {
    let line = (commandline)
    if ($line | str trim) == "" {
        ai-print-warning 'Type a question and press Ctrl-F to search the web'
        return
    }
    let out = (ai-call $line --mode answer --format text)
    print $"\n($out)"
    commandline edit -r ""
}

# Alt-o: coach on the current line without changing it.
export def "bash-ai-coach" [] {
    let line = (commandline)
    if ($line | str trim) == "" {
        ai-print-warning 'Type a command and press Alt-o for coaching'
        return
    }
    let out = (ai-call --mode coach --format text --input $line)
    print $"\n($out)"
}

# Alt-e: explain the current line or a staged command.
export def "bash-ai-explain" [] {
    let line = (commandline)
    if ($line | str trim) == "" {
        let res = (ai-call --mode pop)
        if $res.output != null and ($res.output | str length) > 0 {
            let out = (ai-call --mode explain --format text --input $res.output)
            print $"\n($out)"
        } else {
            ai-print-warning 'Type a command and press Alt-e to explain it'
        }
        return
    }
    let out = (ai-call --mode explain --format text --input $line)
    print $"\n($out)"
}

# Alt-n: cycle teach depth.
export def "bash-ai-depth" [] {
    let current = ($env.BASH_AI_TEACH_LEVEL? | default "1" | into int)
    let next = if $current >= 3 { 1 } else { $current + 1 }
    $env.BASH_AI_TEACH_LEVEL = ($next | into string)
    print $"\nbash-ai: teach depth ($next)"
}

# pre_prompt hook: debrief after a failed command and stage a fix.
export def --env "bash-ai-precmd" [] {
    let code = ($env.LAST_EXIT_CODE? | default 0 | into int)
    if $code == 0 { return }
    if ($env.BASH_AI_HINTS? | default "off") != "errors" { return }
    let history = (history | last 1 | get 0.command? | default "")
    if ($history | str trim) == "" or ($history | str starts-with "#") or ($history | str starts-with "bash-ai") {
        return
    }
    let key = $"($history)|($code)"
    if ($env.BASH_AI_DEBRIEF_LAST_KEY? | default "") == $key { return }
    $env.BASH_AI_DEBRIEF_LAST_KEY = $key
    let res = (ai-call --mode debrief --stage --last-command $history --exit-code $code)
    if ($res.ok? | default false) {
        if $res.output != null and ($res.output | str trim) != "" {
            print $"bash-ai: ($res.output)"
        }
        if $res.fix? != null and ($res.fix | str trim) != "" {
            print 'bash-ai: fix staged - press Ctrl-G on an empty line to insert'
        }
    }
}

# Install keybindings and hooks in the current Nushell session.
export def --env "bash-ai setup" [] {
    let modes = ["emacs" "vi_insert" "helix_insert"]
    let assistant_key = ($env.BASH_AI_ASSISTANT_KEY? | default "char_k")
    let bindings = [
        { name: "bash_ai_assistant", modifier: "control", keycode: $assistant_key, mode: $modes, event: { send: "ExecuteHostCommand", cmd: "bash-ai-assistant" } }
        { name: "bash_ai_trigger", modifier: "control", keycode: "char_g", mode: $modes, event: { send: "ExecuteHostCommand", cmd: "bash-ai-trigger" } }
        { name: "bash_ai_answer", modifier: "control", keycode: "char_f", mode: $modes, event: { send: "ExecuteHostCommand", cmd: "bash-ai-answer" } }
        { name: "bash_ai_coach", modifier: "alt", keycode: "char_o", mode: $modes, event: { send: "ExecuteHostCommand", cmd: "bash-ai-coach" } }
        { name: "bash_ai_explain", modifier: "alt", keycode: "char_e", mode: $modes, event: { send: "ExecuteHostCommand", cmd: "bash-ai-explain" } }
        { name: "bash_ai_depth", modifier: "alt", keycode: "char_n", mode: $modes, event: { send: "ExecuteHostCommand", cmd: "bash-ai-depth" } }
    ]
    $env.config.keybindings = ($env.config.keybindings | append $bindings)
    # Debrief runs from the terminal record hook, once per failed command.
    # Remove the legacy debrief hook so Ctrl+C cannot replay an old failure.
    $env.config.hooks.pre_prompt = ($env.config.hooks.pre_prompt | default [] | where $it != "bash-ai-precmd")
    if ($env.BASH_AI_TERMINAL_RECORD? | default "1") != "0" {
        $env.BASH_AI_TERMINAL_INIT = true
        $env.BASH_AI_TERMINAL_PENDING_EXIT = 0
        let exec_hooks = ($env.config.hooks.pre_execution | default [])
        if not ("bash-ai-terminal-preexec" in $exec_hooks) {
            $env.config.hooks.pre_execution = ($exec_hooks | append "bash-ai-terminal-preexec")
        }
        let prompt_hooks = ($env.config.hooks.pre_prompt | default [])
        if not ("bash-ai-terminal-precmd" in $prompt_hooks) {
            $env.config.hooks.pre_prompt = ($prompt_hooks | append "bash-ai-terminal-precmd")
        }
    }
}
