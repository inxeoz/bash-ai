#!/usr/bin/env bash
source "$(dirname "${BASH_SOURCE[0]}")/test_helper.bash"

PLUGIN="$PLUGIN_DIR/shells/bash-ai.plugin.bash"
export BASH_AI_BIN="$PLUGIN_DIR/target/debug/bash-ai"
if [[ ! -x "$BASH_AI_BIN" ]]; then
    BASH_AI_BIN="$(command -v bash-ai || true)"
fi
source "$PLUGIN"

test_marker_stripping() {
    local file; file="$(mktemp)"
    printf 'stale output\nBASHAI-MARK-1\nfresh stdout\n' > "$file"
    local out; out="$(_bash_ai_terminal_strip_marker "$file" 'BASHAI-MARK-1')"
    assert_equals "$out" 'fresh stdout'
    local missing; missing="$(_bash_ai_terminal_strip_marker "$file" 'OTHER-MARK')"
    assert_equals "$missing" ''
    rm -f "$file"
}

test_program_name_and_interactive_skip() {
    assert_equals "$(_bash_ai_terminal_program_name 'sudo FOO=1 /usr/bin/less README.md')" 'less'
    assert_equals "$(_bash_ai_terminal_program_name 'echo hi')" 'echo'
    _bash_ai_terminal_interactive 'less' || return 1
    _bash_ai_terminal_interactive 'vim' || return 1
    ! _bash_ai_terminal_interactive 'echo' || return 1
    local old="${BASH_AI_TERMINAL_INTERACTIVE:-}"
    BASH_AI_TERMINAL_INTERACTIVE='myfullscreen'
    _bash_ai_terminal_interactive 'myfullscreen' || return 1
    BASH_AI_TERMINAL_INTERACTIVE="$old"
}

test_shell_masking() {
    local out; out="$(_bash_ai_observe_redact 'Bearer abc123 gsk_1234567890 sk-proj-abcdef123456 GROQ_API_KEY=secret123')"
    assert_not_contains "$out" 'abc123'
    assert_not_contains "$out" 'gsk_1234567890'
    assert_not_contains "$out" 'sk-proj-abcdef123456'
    assert_not_contains "$out" 'secret123'
    assert_contains "$out" '***REDACTED***'
}

test_interactive_record_write() {
    local log; log="$(mktemp)"
    local old_log="$BASH_AI_TERMINAL_LOG"
    export BASH_AI_TERMINAL_LOG="$log"
    _BASH_AI_TERMINAL_CMD='less README.md'
    _BASH_AI_TERMINAL_NAME='less'
    _BASH_AI_TERMINAL_CWD='/tmp'
    _BASH_AI_TERMINAL_STARTED='2026-12-23T10:00:00Z'
    _BASH_AI_TERMINAL_INTERACTIVE=true
    _BASH_AI_TERMINAL_ACTIVE=0
    ( exit 7 )
    _bash_ai_terminal_precmd
    assert_equals "$(wc -l < "$log" | tr -d ' ')" '1'
    assert_contains "$(cat "$log")" '"interactive":true'
    assert_contains "$(cat "$log")" '"stdout":null'
    assert_contains "$(cat "$log")" '"exit_code":7'
    assert_contains "$(cat "$log")" '"id":1'
    export BASH_AI_TERMINAL_LOG="$old_log"
    rm -f "$log"
}

test_hook_captures_stdout_stderr_and_masks() {
    local log; log="$(mktemp)"
    local init; init="$(mktemp)"
    cat > "$init" <<EOF
export BASH_AI_BIN="$BASH_AI_BIN"
export BASH_AI_TERMINAL_LOG="$log"
export BASH_AI_HINTS=off
export BASH_AI_TERMINAL_RECORD=1
PS1='TEST> '
source "$PLUGIN"
EOF
    printf 'echo out-marker\necho GROQ_API_KEY=gsk_1234567890 >&2\nfalse\nexit\n' \
        | script -qec "bash --rcfile '$init' -i" /dev/null >/dev/null 2>&1
    local lines; lines="$(wc -l < "$log" | tr -d ' ')"
    assert_equals "$lines" '3'
    assert_contains "$(cat "$log")" '"stdout":"out-marker"'
    assert_contains "$(cat "$log")" 'GROQ_API_KEY=***REDACTED***'
    assert_contains "$(cat "$log")" '"exit_code":1'
    assert_not_contains "$(cat "$log")" 'gsk_1234567890'
    rm -f "$log" "$init"
}

test_record_disabled() {
    local log; log="$(mktemp)"
    local init; init="$(mktemp)"
    cat > "$init" <<EOF
export BASH_AI_BIN="$BASH_AI_BIN"
export BASH_AI_TERMINAL_LOG="$log"
export BASH_AI_HINTS=off
export BASH_AI_TERMINAL_RECORD=0
PS1='TEST> '
source "$PLUGIN"
EOF
    printf 'echo should-not-record; exit\n' \
        | script -qec "bash --rcfile '$init' -i" /dev/null >/dev/null 2>&1
    assert_equals "$(cat "$log")" ''
    rm -f "$log" "$init"
}

test_ctrl_k_binding() {
    local stub; stub="$(mktemp)"
    cat > "$stub" <<'EOF'
#!/usr/bin/env bash
printf '{"ok":true,"mode":"assistant","output":"Use echo hi","rendered":"ASSISTANT-BOUND-CONTROL-K"}\n'
EOF
    chmod +x "$stub"
    local init; init="$(mktemp)"
    cat > "$init" <<EOF
export BASH_AI_BIN="$stub"
export BASH_AI_TERMINAL_RECORD=0
PS1='TEST> '
source "$PLUGIN"
EOF
    local out; out="$(printf 'help\x0bexit\n' | script -qec "bash --rcfile '$init' -i" /dev/null 2>&1)"
    assert_contains "$out" 'ASSISTANT-BOUND-CONTROL-K'

    local override; override="$(mktemp)"
    cat > "$override" <<EOF
export BASH_AI_BIN="$stub"
export BASH_AI_TERMINAL_RECORD=0
export BASH_AI_ASSISTANT_KEY='\C-t'
PS1='TEST> '
source "$PLUGIN"
EOF
    local custom; custom="$(printf 'help\x14exit\n' | script -qec "bash --rcfile '$override' -i" /dev/null 2>&1)"
    assert_contains "$custom" 'ASSISTANT-BOUND-CONTROL-K'
    rm -f "$stub" "$init" "$override"
}

test_assistant_widget_renders_and_clears_line() {
    local stub; stub="$(mktemp)"
    cat > "$stub" <<'EOF'
#!/usr/bin/env bash
printf '{"ok":true,"mode":"assistant","output":"Use echo hi","rendered":"Rendered echo hi","warning":"bash-ai: no suggested command found; nothing staged"}\n'
EOF
    chmod +x "$stub"
    local old_bin="$BASH_AI_BIN"
    export BASH_AI_BIN="$stub"
    READLINE_LINE='show greeting'
    READLINE_POINT=13
    local outfile; outfile="$(mktemp)"
    _bash_ai_assistant > "$outfile" 2>&1
    assert_equals "$READLINE_LINE" ''
    assert_contains "$(cat "$outfile")" 'Rendered echo hi'
    assert_contains "$(cat "$outfile")" 'nothing staged'
    export BASH_AI_BIN="$old_bin"
    rm -f "$stub" "$outfile"
}

test_risky_pop_warns() {
    local pending; pending="$(mktemp)"
    local linefile; linefile="$(mktemp)"
    printf 'git push --force\n' > "$pending"
    local driver; driver="$(mktemp)"
    cat > "$driver" <<EOF
source "$PLUGIN"
_bash_ai_trigger
printf '%s' "\$READLINE_LINE" > "$linefile"
EOF
    local out; out="$(BASH_AI_BIN="$BASH_AI_BIN" BASH_AI_PENDING_FILE="$pending" \
        BASH_AI_TERMINAL_RECORD=0 bash --norc -ic "source '$driver'" 2>/dev/null)"
    assert_contains "$out" 'Risky staged command'
    assert_contains "$out" 'forced git push'
    assert_equals "$(cat "$linefile")" 'git push --force'
    rm -f "$pending" "$linefile" "$driver"
}

echo "Running terminal recorder tests..."
run_test "Marker stripping" test_marker_stripping
run_test "Program name and interactive skip list" test_program_name_and_interactive_skip
run_test "Shell masking" test_shell_masking
run_test "Interactive record write" test_interactive_record_write
run_test "Hook captures stdout, stderr, and masks" test_hook_captures_stdout_stderr_and_masks
run_test "BASH_AI_TERMINAL_RECORD=0 disables capture" test_record_disabled
run_test "Ctrl-K binding and override" test_ctrl_k_binding
run_test "Assistant widget renders and clears line" test_assistant_widget_renders_and_clears_line
run_test "Risky staged command warns on pop" test_risky_pop_warns
finish_tests
