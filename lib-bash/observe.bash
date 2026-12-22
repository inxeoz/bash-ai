#!/usr/bin/env bash
# Observe module — record the last interactive command, exit status and duration.
# Interface: _bash_ai_observe_init()       install PROMPT_COMMAND hook
#            _bash_ai_observe_hook()       capture state (call first in PROMPT_COMMAND)
#            _bash_ai_observe_failed()     0 when the last command failed
#            _bash_ai_observe_summary()    redacted command, status, duration
#            _bash_ai_observe_redact(str)  mask secrets in text

[[ -n "${_BASH_AI_OBSERVE_LOADED:-}" ]] && return 0
_BASH_AI_OBSERVE_LOADED=1

_BASH_AI_LAST_COMMAND=""
_BASH_AI_LAST_STATUS=0
_BASH_AI_LAST_DURATION=0
_BASH_AI_OBSERVE_START="${SECONDS:-0}"

_bash_ai_observe_redact() {
    printf '%s' "$1" | perl -0777 -pe '
        s/(Bearer\s+)[A-Za-z0-9._\-]+/${1}***REDACTED***/g;
        s/\b((?:gsk|sk-ant|sk|xai|pk)[_-])[A-Za-z0-9_\-]{6,}/${1}***REDACTED***/g;
        s/\b([A-Za-z_][A-Za-z0-9_]*(?:KEY|TOKEN|SECRET|PASSWORD)\s*=\s*)([^\s;]+)/${1}***REDACTED***/gi;
    '
}

_bash_ai_observe_hook() {
    local status="$?"
    # ble.sh resets $? before PROMPT_COMMAND; it stores the real exit status here.
    if [[ -n "${_ble_edit_exec_lastexit+x}" ]]; then
        status="$_ble_edit_exec_lastexit"
    fi
    local now="${SECONDS:-0}"
    local cmd=""
    local line

    if [[ $- == *i* ]]; then
        line="$(history 1 2>/dev/null)"
        cmd="$(printf '%s' "$line" | sed -e 's/^[[:space:]]*[0-9][0-9]*[[:space:]]*//' -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//')"
    fi

    # Ignore commented prompts and bash-ai's own history entries.
    case "$cmd" in
        ""|\#*|_bash_ai_*|bash-ai*|history*) cmd="" ;;
    esac

    _BASH_AI_LAST_COMMAND="$cmd"
    _BASH_AI_LAST_STATUS="$status"
    _BASH_AI_LAST_DURATION=$(( now - _BASH_AI_OBSERVE_START ))
    (( _BASH_AI_LAST_DURATION < 0 )) && _BASH_AI_LAST_DURATION=0
    _BASH_AI_OBSERVE_START="$now"

    if (( status != 0 )) && [[ -n "$cmd" ]] && \
       [[ "${BASH_AI_HINTS:-errors}" == "errors" ]] && \
       [[ -z "${_BASH_AI_IN_DEBRIEF:-}" ]] && \
       declare -F _bash_ai_teach_debrief >/dev/null 2>&1; then
        _BASH_AI_IN_DEBRIEF=1
        _bash_ai_teach_debrief >/dev/tty 2>/dev/null || true
        unset _BASH_AI_IN_DEBRIEF
    fi
    return "$status"
}

_bash_ai_observe_failed() {
    [[ -n "$_BASH_AI_LAST_COMMAND" ]] && (( _BASH_AI_LAST_STATUS != 0 ))
}

_bash_ai_observe_summary() {
    local cmd; cmd="$(_bash_ai_observe_redact "$_BASH_AI_LAST_COMMAND")"
    printf 'Command: %s\nExit status: %s\nDuration: %ss\n' \
        "$cmd" "$_BASH_AI_LAST_STATUS" "$_BASH_AI_LAST_DURATION"
}

_bash_ai_observe_init() {
    if [[ "${BASH_AI_HINTS:-errors}" != "off" ]] && \
       [[ "$PROMPT_COMMAND" != *"_bash_ai_observe_hook"* ]]; then
        PROMPT_COMMAND="_bash_ai_observe_hook${PROMPT_COMMAND:+;$PROMPT_COMMAND}"
    fi
}
