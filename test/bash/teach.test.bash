#!/usr/bin/env bash
source "$(dirname "${BASH_SOURCE[0]}")/test_helper.bash"
source "${PLUGIN_DIR}/lib-bash/config.bash"
source "${PLUGIN_DIR}/lib-bash/context.bash"
source "${PLUGIN_DIR}/lib-bash/prompt.bash"
source "${PLUGIN_DIR}/lib-bash/queue.bash"
source "${PLUGIN_DIR}/lib-bash/observe.bash"
source "${PLUGIN_DIR}/lib-bash/brief.bash"
source "${PLUGIN_DIR}/lib-bash/localdocs.bash"
source "${PLUGIN_DIR}/lib-bash/teach.bash"
source "${PLUGIN_DIR}/lib-bash/providers/common.bash"

FAKE_STATE="$(mktemp)"
fake_query() {
    printf '%s\n%s\n%s\n' "$2" "${BASH_AI_CURL_MAX_TIME:-}" "$1" > "$FAKE_STATE"
    printf '%s' "$FAKE_REPLY"
}
_teach_mode() { sed -n '1p' "$FAKE_STATE"; }
_teach_timeout() { sed -n '2p' "$FAKE_STATE"; }
_teach_query() { sed -n '3p' "$FAKE_STATE"; }

test_coach_limits_lines_and_keeps_input() {
    setup_test_env
    BASH_AI_LOCAL_DOCS=0
    _bash_ai_query() { fake_query "$@"; }
    FAKE_REPLY=$'line one\nline two\nline three\nline four'
    READLINE_LINE='rm -rf ./build'
    local out; out="$(_bash_ai_teach_coach "$READLINE_LINE")"
    assert_equals "$(_teach_mode)" "coach"
    assert_contains "$out" "line one"
    assert_not_contains "$out" "line four"
    assert_equals "$READLINE_LINE" 'rm -rf ./build'
    teardown_test_env
}

test_explain_uses_depth_level() {
    setup_test_env
    BASH_AI_LOCAL_DOCS=0
    _bash_ai_query() { fake_query "$@"; }
    BASH_AI_TEACH_LEVEL=2
    FAKE_REPLY="flag breakdown"
    _bash_ai_teach_explain 'tar -xzf file.tar.gz' >/dev/null
    assert_equals "$(_teach_mode)" "explain"
    assert_contains "$(_teach_query)" "depth 2"
    teardown_test_env
}

test_depth_cycle() {
    setup_test_env
    BASH_AI_TEACH_LEVEL=1
    _bash_ai_teach_depth_cycle >/dev/null
    assert_equals "$BASH_AI_TEACH_LEVEL" "2"
    _bash_ai_teach_depth_cycle >/dev/null
    assert_equals "$BASH_AI_TEACH_LEVEL" "3"
    _bash_ai_teach_depth_cycle >/dev/null
    assert_equals "$BASH_AI_TEACH_LEVEL" "1"
    teardown_test_env
}

test_debrief_stages_fix() {
    setup_test_env
    BASH_AI_LOCAL_DOCS=0
    _bash_ai_query() { fake_query "$@"; }
    BASH_AI_DEBRIEF_TIMEOUT=4
    _BASH_AI_LAST_COMMAND='tar -xzf missing.tar.gz'
    _BASH_AI_LAST_STATUS=2
    _BASH_AI_LAST_DURATION=1
    FAKE_REPLY=$'Cause: no such file\nFIX: ls missing.tar.gz'
    local out; out="$(_bash_ai_teach_debrief 0)"
    assert_equals "$(_teach_mode)" "debrief"
    assert_equals "$(_teach_timeout)" "4"
    assert_contains "$out" "Cause: no such file"
    assert_equals "$(_bash_ai_queue_pop)" "ls missing.tar.gz"
    teardown_test_env
}

test_debrief_none_and_error() {
    setup_test_env
    BASH_AI_LOCAL_DOCS=0
    _bash_ai_query() { fake_query "$@"; }
    _BASH_AI_LAST_COMMAND='false'
    _BASH_AI_LAST_STATUS=1
    FAKE_REPLY=$'Cause: bad state\nFIX: none'
    _bash_ai_teach_debrief 0 >/dev/null
    ! _bash_ai_queue_has || return 1
    FAKE_REPLY='Error: provider down'
    local out; out="$(_bash_ai_teach_debrief 0)"
    assert_contains "$out" "debrief unavailable"
    ! _bash_ai_queue_has || return 1
    teardown_test_env
}

test_provider_mode_budgets() {
    setup_test_env
    _bash_ai_provider_init 'q' 'coach'
    assert_equals "$_bash_ai_provider_max_tokens" "120"
    _bash_ai_provider_init 'q' 'debrief'
    assert_equals "$_bash_ai_provider_max_tokens" "200"
    BASH_AI_TEACH_LEVEL=1
    _bash_ai_provider_init 'q' 'teach'
    assert_equals "$_bash_ai_provider_max_tokens" "256"
    BASH_AI_TEACH_LEVEL=2
    _bash_ai_provider_init 'q' 'teach'
    assert_equals "$_bash_ai_provider_max_tokens" "1024"
    BASH_AI_TEACH_LEVEL=3
    _bash_ai_provider_init 'q' 'teach'
    assert_equals "$_bash_ai_provider_max_tokens" "4096"
    teardown_test_env
}

echo "Running teach tests..."
run_test "Coach limits lines and keeps input" test_coach_limits_lines_and_keeps_input
run_test "Explain uses chosen depth" test_explain_uses_depth_level
run_test "Depth key cycles 1 to 3" test_depth_cycle
run_test "Debrief stages a fix" test_debrief_stages_fix
run_test "Debrief handles none and provider errors" test_debrief_none_and_error
run_test "Provider budgets match modes" test_provider_mode_budgets
finish_tests
