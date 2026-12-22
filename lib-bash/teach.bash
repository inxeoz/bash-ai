#!/usr/bin/env bash
# Teach module — coaching, explanation and error debrief.
# Interface: _bash_ai_teach_coach(line)
#            _bash_ai_teach_explain(line)
#            _bash_ai_teach_debrief([silent])
#            _bash_ai_teach_depth_cycle()
#            _bash_ai_hints_level() → off|errors|ambient

_bash_ai_teach_level() {
    local level="${BASH_AI_TEACH_LEVEL:-1}"
    case "$level" in
        1|2|3) printf '%s' "$level" ;;
        *) printf '1' ;;
    esac
}

_bash_ai_teach_depth_cycle() {
    local level; level="$(_bash_ai_teach_level)"
    if (( level >= 3 )); then level=1; else level=$((level + 1)); fi
    BASH_AI_TEACH_LEVEL="$level"
    printf 'bash-ai: teach depth %s\n' "$level"
}

_bash_ai_hints_level() {
    case "${BASH_AI_HINTS:-errors}" in
        off|errors|ambient) printf '%s' "${BASH_AI_HINTS:-errors}" ;;
        *) printf 'errors' ;;
    esac
}

_bash_ai_teach_coach() {
    local line="$1" q out
    [[ -n "$line" ]] || return 0
    _bash_ai_local_docs_into "$line"
    local docs="$_BASH_AI_DOCS_VALUE"
    q="Explain this shell command in at most three short plain lines. State any risky effect. Do not use markdown."
    q="$q"$'\n\n'"Command: $line"
    [[ -n "$docs" ]] && q="$q"$'\n\n'"$docs"
    out="$(_bash_ai_query "$q" "coach")"
    (( $? == 0 )) || return 0
    [[ -n "$out" && "$out" != Error:* && "$out" != "API Error:"* ]] || return 0
    printf '%s\n' "$out" | head -n 3 | perl -ne 'print "bash-ai: $_" if $. == 1; print "        $_" if $. > 1;'
}

_bash_ai_teach_explain() {
    local line="$1" q out
    [[ -n "$line" ]] || return 0
    local level; level="$(_bash_ai_teach_level)"
    _bash_ai_local_docs_into "$line"
    local docs="$_BASH_AI_DOCS_VALUE"
    q="Explain this shell command at depth $level. Depth 1 gives the exact command and a short note. Depth 2 breaks down flags and states one caveat. Depth 3 gives a full example and local man references."
    q="$q"$'\n\n'"Command: $line"
    [[ -n "$docs" ]] && q="$q"$'\n\n'"$docs"
    out="$(_bash_ai_query "$q" "explain")"
    (( $? == 0 )) || return 0
    [[ -n "$out" && "$out" != Error:* && "$out" != "API Error:"* ]] || return 0
    _bash_ai_print_separator
    printf '%s\n' "$out"
    _bash_ai_print_separator
}

_bash_ai_teach_debrief() {
    local silent="${1:-1}"
    _bash_ai_observe_failed || return 0

    local summary; summary="$(_bash_ai_observe_summary)"
    local extra="${READLINE_LINE:-}"
    extra="$(_bash_ai_observe_redact "$extra" | head -c "${BASH_AI_OBSERVE_OUTPUT_MAX:-2048}")"
    _bash_ai_local_docs_into "$_BASH_AI_LAST_COMMAND"
    local docs="$_BASH_AI_DOCS_VALUE"

    local q="You diagnose a failed shell command. Write a short cause, then one line starting with FIX: that contains a corrected command. Write FIX: none when no safe fix exists. Never claim to have run a command."
    q="$q"$'\n\n'"$summary"
    [[ -n "$extra" ]] && q="$q"$'\n'"Error output or notes from developer: $extra"
    [[ -n "$docs" ]] && q="$q"$'\n\n'"$docs"

    local out
    BASH_AI_CURL_MAX_TIME="${BASH_AI_DEBRIEF_TIMEOUT:-5}" BASH_AI_CURL_RETRY=0 \
        out="$(_bash_ai_query "$q" "debrief")"
    local status=$?
    if (( status != 0 )) || [[ -z "$out" || "$out" == Error:* || "$out" == "API Error:"* ]]; then
        (( silent == 0 )) && printf 'bash-ai: debrief unavailable\n'
        return 0
    fi

    local fix; fix="$(printf '%s\n' "$out" | perl -ne 'if (/^FIX:\s*(.+?)\s*$/) { print "$1\n"; exit }')"
    local body; body="$(printf '%s\n' "$out" | grep -v '^FIX:')"
    if [[ -n "$body" ]]; then
        printf 'bash-ai: %s\n' "$body"
    fi
    if [[ -n "$fix" && "$fix" != "none" ]]; then
        _bash_ai_queue_push "$fix" 2>/dev/null || true
        printf 'bash-ai: fix staged - press Ctrl-G on an empty line to insert\n'
    fi
    return 0
}
