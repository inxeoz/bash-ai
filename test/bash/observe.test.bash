#!/usr/bin/env bash
source "$(dirname "${BASH_SOURCE[0]}")/test_helper.bash"
source "${PLUGIN_DIR}/lib-bash/config.bash"
source "${PLUGIN_DIR}/lib-bash/observe.bash"

test_redact_secrets() {
    local raw='Authorization: Bearer abc123XYZ token gsk_1234567890 sk-proj-abcdef123456 GROQ_API_KEY=gsk_secret123'
    local out; out="$(_bash_ai_observe_redact "$raw")"
    assert_not_contains "$out" "abc123XYZ"
    assert_not_contains "$out" "gsk_1234567890"
    assert_not_contains "$out" "sk-proj-abcdef123456"
    assert_not_contains "$out" "gsk_secret123"
    assert_contains "$out" "***REDACTED***"
}

test_summary_redacts_command() {
    _BASH_AI_LAST_COMMAND='curl -H "Authorization: Bearer secret123" https://example.com'
    _BASH_AI_LAST_STATUS=22
    _BASH_AI_LAST_DURATION=3
    local out; out="$(_bash_ai_observe_summary)"
    assert_not_contains "$out" "secret123"
    assert_contains "$out" "Exit status: 22"
    assert_contains "$out" "Duration: 3s"
}

test_failed_predicate() {
    _BASH_AI_LAST_COMMAND='false'
    _BASH_AI_LAST_STATUS=0
    ! _bash_ai_observe_failed || return 1
    _BASH_AI_LAST_STATUS=1
    _bash_ai_observe_failed || return 1
    _BASH_AI_LAST_COMMAND=''
    ! _bash_ai_observe_failed || return 1
}

test_hook_records_status() {
    _BASH_AI_LAST_COMMAND=''
    _BASH_AI_LAST_STATUS=0
    _BASH_AI_OBSERVE_START="$SECONDS"
    ( exit 7 )
    _bash_ai_observe_hook
    assert_equals "$_BASH_AI_LAST_STATUS" "7"
    [[ "$_BASH_AI_LAST_DURATION" -ge 0 ]] || return 1
}

test_init_installs_hook_once() {
    local old_pc="${PROMPT_COMMAND:-}"
    local old_hints="${BASH_AI_HINTS:-}"
    PROMPT_COMMAND=""
    unset BASH_AI_HINTS
    _bash_ai_observe_init
    assert_equals "$PROMPT_COMMAND" ""
    export BASH_AI_HINTS="errors"
    _bash_ai_observe_init
    assert_contains "$PROMPT_COMMAND" "_bash_ai_observe_hook"
    _bash_ai_observe_init
    [[ "$(printf '%s' "$PROMPT_COMMAND" | grep -c '_bash_ai_observe_hook')" -eq 1 ]] || return 1
    PROMPT_COMMAND="$old_pc"
    if [[ -z "$old_hints" ]]; then unset BASH_AI_HINTS; else BASH_AI_HINTS="$old_hints"; fi
}

test_hook_skips_repeated_failure() {
    local old_hints="${BASH_AI_HINTS:-}"
    export BASH_AI_HINTS="errors"
    _bash_ai_teach_debrief() { :; }
    _BASH_AI_DEBRIEF_LAST_KEY=""

    _bash_ai_observe_should_debrief 3 'cat bro.md' || return 1
    _BASH_AI_DEBRIEF_LAST_KEY='cat bro.md|3'
    ! _bash_ai_observe_should_debrief 3 'cat bro.md' || return 1
    _bash_ai_observe_should_debrief 2 'grep -q brp bro.md' || return 1
    _BASH_AI_DEBRIEF_LAST_KEY='grep -q brp bro.md|2'
    ! _bash_ai_observe_should_debrief 0 'echo ok' || return 1

    unset -f _bash_ai_teach_debrief
    BASH_AI_HINTS="$old_hints"
}

echo "Running observe tests..."
run_test "Redacts tokens and secrets" test_redact_secrets
run_test "Summary redacts command and shows status" test_summary_redacts_command
run_test "Failed predicate checks status and command" test_failed_predicate
run_test "Hook records exit status" test_hook_records_status
run_test "Init installs hook once" test_init_installs_hook_once
run_test "Hook skips repeated failure" test_hook_skips_repeated_failure
finish_tests
