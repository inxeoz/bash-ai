#!/usr/bin/env bash
# Offline self-check for bash-ai. Runs all 12 helping-hand examples with a
# mock provider. No API key, no network, no command execution from suggestions.

cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 1
source ./bash-ai.plugin.bash

export BASH_AI_PROVIDER="custom"
export BASH_AI_SEARCH_BACKEND="off"
export BASH_AI_BRIEF_FILE="$(mktemp)"
export BASH_AI_PENDING_FILE="$(mktemp)"
export BASH_AI_CONVERSATION_FILE="$(mktemp)"
MOCK_STATE="$(mktemp)"
MOCK_QUERY="$(mktemp)"
trap 'rm -f "$BASH_AI_BRIEF_FILE" "$BASH_AI_PENDING_FILE" "$BASH_AI_CONVERSATION_FILE" "$MOCK_STATE" "$MOCK_QUERY"' EXIT

_bash_ai_query_custom() {
    printf '%s\n%s\n' "$2" "${BASH_AI_CURL_MAX_TIME:-}" > "$MOCK_STATE"
    printf '%s\n' "$1" > "$MOCK_QUERY"
    printf '%s\n' "$MOCK_REPLY"
}
_teach_mode()    { sed -n '1p' "$MOCK_STATE"; }
_teach_timeout() { sed -n '2p' "$MOCK_STATE"; }
_teach_query()   { cat "$MOCK_QUERY"; }

PASS=0
FAIL=0
check() {
    local name="$1"
    shift
    if "$@"; then
        printf '✓ %s\n' "$name"
        PASS=$((PASS + 1))
    else
        printf '✗ %s\n' "$name"
        FAIL=$((FAIL + 1))
    fi
}

t_brief() {
    bash-ai note "project uses make test" >/dev/null || return 1
    bash-ai note "token GROQ_API_KEY=gsk_secret12345" >/dev/null || return 1
    grep -q -- '- project uses make test' "$BASH_AI_BRIEF_FILE" || return 1
    grep -q '***REDACTED***' "$BASH_AI_BRIEF_FILE" || return 1
    grep -q 'gsk_secret12345' "$BASH_AI_BRIEF_FILE" && return 1
    bash-ai forget >/dev/null || return 1
    [[ ! -s "$BASH_AI_BRIEF_FILE" ]]
}
t_brief_injection() {
    bash-ai note "prefer rg over grep" >/dev/null || return 1
    MOCK_REPLY='ls -la'
    bash-ai "list files" >/dev/null || return 1
    grep -q 'Session brief:' "$MOCK_QUERY" || return 1
    grep -q 'prefer rg over grep' "$MOCK_QUERY"
}
t_coach() {
    BASH_AI_LOCAL_DOCS=0
    MOCK_REPLY=$'line one\nline two\nline three\nline four'
    READLINE_LINE='rm -rf ./build'
    local out; out="$(bash-ai coach "$READLINE_LINE")"
    [[ "$(_teach_mode)" == "coach" ]] || return 1
    [[ "$READLINE_LINE" == 'rm -rf ./build' ]] || return 1
    [[ "$out" == *'line one'* && "$out" == *'line three'* ]] || return 1
    [[ "$out" != *'line four'* ]]
}
t_explain_depth() {
    BASH_AI_LOCAL_DOCS=0
    BASH_AI_TEACH_LEVEL=2
    MOCK_REPLY='flag breakdown'
    bash-ai explain 'tar -xzf file.tar.gz' >/dev/null || return 1
    [[ "$(_teach_mode)" == "explain" ]] || return 1
    grep -q 'depth 2' "$MOCK_QUERY"
}
t_depth_cycle() {
    BASH_AI_TEACH_LEVEL=1
    _bash_ai_teach_depth_cycle >/dev/null || return 1
    [[ "$BASH_AI_TEACH_LEVEL" == "2" ]] || return 1
    _bash_ai_teach_depth_cycle >/dev/null || return 1
    [[ "$BASH_AI_TEACH_LEVEL" == "3" ]] || return 1
    _bash_ai_teach_depth_cycle >/dev/null || return 1
    [[ "$BASH_AI_TEACH_LEVEL" == "1" ]]
}
t_debrief_fix() {
    BASH_AI_LOCAL_DOCS=0
    BASH_AI_DEBRIEF_TIMEOUT=4
    MOCK_REPLY=$'Cause: no such file\nFIX: ls missing.tar.gz'
    _BASH_AI_LAST_COMMAND='tar -xzf missing.tar.gz'
    _BASH_AI_LAST_STATUS=2
    _BASH_AI_LAST_DURATION=1
    bash-ai debrief >/dev/null || return 1
    [[ "$(_teach_mode)" == "debrief" ]] || return 1
    [[ "$(_teach_timeout)" == "4" ]] || return 1
    [[ "$(_bash_ai_queue_pop)" == "ls missing.tar.gz" ]]
}
t_debrief_no_fix() {
    BASH_AI_LOCAL_DOCS=0
    MOCK_REPLY=$'Cause: bad state\nFIX: none'
    _BASH_AI_LAST_COMMAND='false'
    _BASH_AI_LAST_STATUS=1
    bash-ai debrief >/dev/null || return 1
    _bash_ai_queue_has && return 1
    MOCK_REPLY='Error: provider down'
    bash-ai debrief >/dev/null || return 1
    ! _bash_ai_queue_has
}
t_redact() {
    local out; out="$(_bash_ai_observe_redact \
        'Authorization: Bearer abc123XYZ gsk_1234567890 sk-proj-abcdef123456 GROQ_API_KEY=gsk_secret123')"
    [[ "$out" != *'abc123XYZ'* && "$out" != *'gsk_1234567890'* ]] || return 1
    [[ "$out" != *'sk-proj-abcdef123456'* && "$out" != *'gsk_secret123'* ]] || return 1
    [[ "$out" == *'***REDACTED***'* ]]
}
t_localdocs() {
    BASH_AI_LOCAL_DOCS=1
    local dir; dir="$(mktemp -d)" || return 1
    printf '#!/usr/bin/env bash\necho "faketool --help output: use --alpha and --beta"\n' > "$dir/faketool"
    chmod +x "$dir/faketool"
    local old_path="$PATH"
    PATH="$dir:$PATH"
    _BASH_AI_DOCS_KEY=""
    _BASH_AI_DOCS_VALUE=""
    bash-ai note "project uses make test" >/dev/null
    _bash_ai_local_docs_into 'faketool --alpha'
    local out="$_BASH_AI_DOCS_VALUE"
    rm -f "$dir/faketool"
    _bash_ai_local_docs_into 'faketool --alpha'
    local cached="$_BASH_AI_DOCS_VALUE"
    PATH="$old_path"
    rm -rf "$dir"
    [[ "$out" == *'Local docs (faketool --help)'* && "$out" == *'--alpha and --beta'* ]] || return 1
    [[ "$cached" == "$out" ]]
}
t_budgets() {
    _bash_ai_provider_init 'q' 'coach'
    [[ "$_bash_ai_provider_max_tokens" == "120" ]] || return 1
    _bash_ai_provider_init 'q' 'debrief'
    [[ "$_bash_ai_provider_max_tokens" == "200" ]] || return 1
    BASH_AI_TEACH_LEVEL=1; _bash_ai_provider_init 'q' 'teach'
    [[ "$_bash_ai_provider_max_tokens" == "256" ]] || return 1
    BASH_AI_TEACH_LEVEL=2; _bash_ai_provider_init 'q' 'teach'
    [[ "$_bash_ai_provider_max_tokens" == "1024" ]] || return 1
    BASH_AI_TEACH_LEVEL=3; _bash_ai_provider_init 'q' 'teach'
    [[ "$_bash_ai_provider_max_tokens" == "4096" ]] || return 1
    _bash_ai_provider_init 'q' 'answer'
    [[ "$_bash_ai_provider_max_tokens" == "4096" ]]
}
t_risk() {
    _bash_ai_is_risky 'rm -rf /' || return 1
    _bash_ai_is_risky 'mkfs.ext4 /dev/sda1' || return 1
    _bash_ai_is_risky 'git push --force' || return 1
    ! _bash_ai_is_risky 'ls -la'
}
t_queue() {
    _bash_ai_queue_push 'echo staged-command' || return 1
    _bash_ai_queue_has || return 1
    READLINE_LINE=''
    _bash_ai_trigger || return 1
    [[ "$READLINE_LINE" == 'echo staged-command' ]] || return 1
    ! _bash_ai_queue_has
}

echo "Running bash-ai offline examples..."
check "C1 brief and note redaction" t_brief
check "C2 brief injected into query" t_brief_injection
check "C3 coach limits lines and keeps input" t_coach
check "C4 explain uses chosen depth" t_explain_depth
check "C5 depth cycle" t_depth_cycle
check "C6 debrief stages a fix" t_debrief_fix
check "C7 debrief none and provider error" t_debrief_no_fix
check "C8 secret redaction" t_redact
check "C9 local docs and cache" t_localdocs
check "C10 provider token budgets" t_budgets
check "C11 risk classifier" t_risk
check "C12 queue and Ctrl-G insert" t_queue

printf 'Offline examples: %s passed, %s failed\n' "$PASS" "$FAIL"
(( FAIL == 0 ))
