#!/usr/bin/env bash
source "$(dirname "${BASH_SOURCE[0]}")/test_helper.bash"
source "${PLUGIN_DIR}/lib-bash/config.bash"
source "${PLUGIN_DIR}/lib-bash/observe.bash"
source "${PLUGIN_DIR}/lib-bash/brief.bash"
source "${PLUGIN_DIR}/lib-bash/utils.bash"

test_note_and_context() {
    setup_test_env
    bash-ai note "working on the groq provider"
    local out; out="$(_bash_ai_brief_context)"
    assert_contains "$out" "Session brief:"
    assert_contains "$out" "working on the groq provider"
    teardown_test_env
}

test_brief_redacts_tokens() {
    setup_test_env
    bash-ai note "token GROQ_API_KEY=gsk_secret12345"
    local out; out="$(cat "$BASH_AI_BRIEF_FILE")"
    assert_not_contains "$out" "gsk_secret12345"
    assert_contains "$out" "***REDACTED***"
    teardown_test_env
}

test_brief_context_cap() {
    setup_test_env
    BASH_AI_BRIEF_MAX=20
    bash-ai note "a long note that exceeds the configured brief cap"
    local out; out="$(_bash_ai_brief_context)"
    [[ ${#out} -le 40 ]] || return 1
    teardown_test_env
}

test_brief_forget() {
    setup_test_env
    bash-ai note "temporary note"
    bash-ai-forget >/dev/null
    [[ ! -s "$BASH_AI_BRIEF_FILE" ]] || return 1
    local out; out="$(bash-ai-brief)"
    assert_contains "$out" "brief is empty"
    teardown_test_env
}

echo "Running brief tests..."
run_test "Note saved and injected in context" test_note_and_context
run_test "Note redacts secrets" test_brief_redacts_tokens
run_test "Context respects size cap" test_brief_context_cap
run_test "Forget clears the brief" test_brief_forget
finish_tests
