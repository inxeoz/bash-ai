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

def ai-print-warning [msg: string] {
    print $msg
}

def ai-print-error [msg: string] {
    print $"ERROR: ($msg)"
}

# Direct CLI entry: bash-ai "query", or bash-ai --mode answer "question"
export def main [
    query: string = ""
    --mode: string = "command"
    --format: string = "text"
    --shell: string = "nushell"
    --input: string
    --last-command: string
    --exit-code: int
    --depth: int
    --stage
]: nothing -> any {
    ai-call $query --mode $mode --format $format --shell $shell --input $input --last-command $last_command --exit-code $exit_code --depth $depth --stage=$stage
}

# Ctrl-G: replace the prompt line with a generated command, or pop a staged fix.
export def "bash-ai-trigger" [] {
    let line = (commandline)
    if ($line | str trim) == "" {
        let res = (ai-call --mode pop)
        if $res.output != null and ($res.output | str length) > 0 {
            commandline edit -r $res.output
            commandline set-cursor -e
        } else {
            ai-print-warning 'Type a request and press Ctrl-G, or use: bash-ai "query"'
        }
        return
    }
    ai-print-warning $line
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
    ai-print-warning $line
    let out = (ai-call $line --mode answer --format text)
    print $out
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
    print $out
}

# Alt-e: explain the current line or a staged command.
export def "bash-ai-explain" [] {
    let line = (commandline)
    if ($line | str trim) == "" {
        let res = (ai-call --mode pop)
        if $res.output != null and ($res.output | str length) > 0 {
            let out = (ai-call --mode explain --format text --input $res.output)
            print $out
        } else {
            ai-print-warning 'Type a command and press Alt-e to explain it'
        }
        return
    }
    let out = (ai-call --mode explain --format text --input $line)
    print $out
}

# Alt-n: cycle teach depth.
export def "bash-ai-depth" [] {
    let current = ($env.BASH_AI_TEACH_LEVEL? | default "1" | into int)
    let next = if $current >= 3 { 1 } else { $current + 1 }
    $env.BASH_AI_TEACH_LEVEL = ($next | into string)
    print $"bash-ai: teach depth ($next)"
}

# pre_prompt hook: debrief after a failed command and stage a fix.
export def "bash-ai-precmd" [] {
    let code = ($env.LAST_EXIT_CODE? | default 0 | into int)
    if $code == 0 { return }
    if ($env.BASH_AI_HINTS? | default "errors") != "errors" { return }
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
    let bindings = [
        { name: "bash_ai_trigger", modifier: "control", keycode: "char_g", mode: $modes, event: { send: "ExecuteHostCommand", cmd: "bash-ai-trigger" } }
        { name: "bash_ai_answer", modifier: "control", keycode: "char_f", mode: $modes, event: { send: "ExecuteHostCommand", cmd: "bash-ai-answer" } }
        { name: "bash_ai_coach", modifier: "alt", keycode: "char_o", mode: $modes, event: { send: "ExecuteHostCommand", cmd: "bash-ai-coach" } }
        { name: "bash_ai_explain", modifier: "alt", keycode: "char_e", mode: $modes, event: { send: "ExecuteHostCommand", cmd: "bash-ai-explain" } }
        { name: "bash_ai_depth", modifier: "alt", keycode: "char_n", mode: $modes, event: { send: "ExecuteHostCommand", cmd: "bash-ai-depth" } }
    ]
    $env.config.keybindings = ($env.config.keybindings | append $bindings)
    if ($env.BASH_AI_HINTS? | default "errors") != "off" {
        let hooks = ($env.config.hooks.pre_prompt | default [])
        if not ("bash-ai-precmd" in $hooks) {
            $env.config.hooks.pre_prompt = ($hooks | append "bash-ai-precmd")
        }
    }
    print 'bash-ai: bindings installed (Ctrl-G, Ctrl-F, Alt-o, Alt-e, Alt-n)'
}
