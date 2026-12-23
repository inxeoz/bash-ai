#!/usr/bin/env bash
# bash-ai bash adapter — thin readline glue around the Rust `bash-ai` binary.
# All query, provider, prompt, risk, history, and debrief logic lives in the binary.

: "${BASH_AI_BIN:=bash-ai}"
: "${BASH_AI_PENDING_FILE:=/tmp/bash-ai-pending}"
export BASH_AI_PENDING_FILE

: "${_BASH_AI_LAST_COMMAND:=}"
: "${_BASH_AI_LAST_STATUS:=0}"
: "${_BASH_AI_OBSERVE_START:=${SECONDS:-0}}"
: "${_BASH_AI_DEBRIEF_LAST_KEY:=}"

# Parse the JSON outcome from `bash-ai --format json` into tab-separated fields:
# ok | mode | output | risky | risk_reason | fix | staged
_bash_ai_json_fields() {
    perl -MJSON::PP -0777 -ne '
        my $d = eval { decode_json($_) } || {};
        for my $k (qw(ok mode output risky risk_reason fix staged)) {
            my $v = $d->{$k};
            $v = "" unless defined $v;
            $v = ($v ? "true" : "false") if ref($v) eq 'JSON::PP::Boolean';
            $v = "" if ref $v;
            $v =~ s/\t/ /g;
            $v =~ s/\r?\n/ /g;
            print "$v\t";
        }
    ' 2>/dev/null
}

_bash_ai_history_save() {
    local line="$1" old_histignore="${HISTIGNORE-}" old_histcontrol="${HISTCONTROL-}"
    HISTIGNORE=""; HISTCONTROL=""
    set -o history 2>/dev/null || true
    history -s "# $line" 2>/dev/null || true
    history -a 2>/dev/null || true
    HISTIGNORE="$old_histignore"; HISTCONTROL="$old_histcontrol"
}

_bash_ai_trigger() {
    local orig="${READLINE_LINE:-}"
    local res ok mode output risky reason fix staged

    if [[ -z "$orig" ]]; then
        res="$("$BASH_AI_BIN" --mode pop --shell bash --format json 2>/dev/null)"
        IFS=$'\t' read -r ok mode output risky reason fix staged <<< "$(printf '%s' "$res" | _bash_ai_json_fields)"
        if [[ "$ok" == "true" && -n "$output" ]]; then
            READLINE_LINE="$output"; READLINE_POINT="${#READLINE_LINE}"
        else
            printf '\n\033[33mType a request and press Ctrl-G, or use: bash-ai "query"\033[0m\n'
            printf '\033[33mType a question and press Ctrl-F to search the web\033[0m\n'
        fi
        return 0
    fi

    printf '\n%s\n' "$orig"
    _bash_ai_history_save "$orig"
    printf '⠋ Querying…'
    res="$("$BASH_AI_BIN" --mode command --shell bash --format json "$orig" 2>/dev/null)"
    printf '\r\033[K'
    IFS=$'\t' read -r ok mode output risky reason fix staged <<< "$(printf '%s' "$res" | _bash_ai_json_fields)"

    if [[ "$ok" == "true" && -n "$output" ]]; then
        if [[ "$risky" == "true" ]]; then
            printf '\n\033[31m⚠️  Risky command detected: %s\033[0m\n' "$output"
            [[ -n "$reason" ]] && printf '\033[31m   (%s)\033[0m\n' "$reason"
            local ans; read -rp "Continue? [y/N] " ans || ans=""
            if [[ "$ans" != [yY]* ]]; then
                READLINE_LINE="$orig"; READLINE_POINT="${#orig}"
                return 0
            fi
        fi
        READLINE_LINE="$output"; READLINE_POINT="${#READLINE_LINE}"
    else
        printf '\n\033[31m❌ Failed to generate command\033[0m\n'
        [[ -n "$output" ]] && printf '\033[31m%s\033[0m\n' "$output"
        printf '\n'
    fi
}

_bash_ai_answer() {
    local orig="${READLINE_LINE:-}"
    if [[ -z "$orig" ]]; then
        printf '\n\033[33mType a question and press Ctrl-F to search the web\033[0m\n'
        return 0
    fi
    printf '\n%s\n' "$orig"
    _bash_ai_history_save "$orig"
    printf '⠋ Searching…'
    local answer; answer="$("$BASH_AI_BIN" --mode answer --shell bash "$orig" 2>/dev/null)"
    local code=$?
    printf '\r\033[K'
    if (( code == 0 )) && [[ -n "$answer" ]] && [[ "$answer" != Error:* ]]; then
        printf '\n'; printf -- '-------------------------------\n'
        printf '%s\n' "$answer"
        printf -- '-------------------------------\n\n'
        READLINE_LINE=""; READLINE_POINT=0
    else
        printf '\n\033[31m❌ Failed to get an answer\033[0m\n'
        [[ -n "$answer" ]] && printf '\033[31m%s\033[0m\n' "$answer"
        printf '\n'
    fi
}

_bash_ai_coach() {
    local line="${READLINE_LINE:-}"
    if [[ -z "$line" ]]; then
        printf '\n\033[33mType a command and press Alt-o for coaching\033[0m\n'
        return 0
    fi
    "$BASH_AI_BIN" --mode coach --shell bash --input "$line" 2>/dev/null
}

_bash_ai_explain() {
    if _bash_ai_observe_failed 2>/dev/null; then
        "$BASH_AI_BIN" --mode debrief --shell bash \
            --last-command "$_BASH_AI_LAST_COMMAND" --exit-code "$_BASH_AI_LAST_STATUS" \
            --stage 2>/dev/null
        return 0
    fi
    local line="${READLINE_LINE:-}"
    if [[ -z "$line" ]] && [[ -s "$BASH_AI_PENDING_FILE" ]]; then
        line="$(cat "$BASH_AI_PENDING_FILE")"
    fi
    if [[ -z "$line" ]]; then
        printf '\n\033[33mType a command and press Alt-e to explain it\033[0m\n'
        return 0
    fi
    "$BASH_AI_BIN" --mode explain --shell bash --input "$line" 2>/dev/null
}

_bash_ai_observe_redact() {
    printf '%s' "$1" | perl -0777 -pe '
        s/(Bearer\s+)[A-Za-z0-9._\-]+/${1}***REDACTED***/g;
        s/\b((?:gsk|sk-ant|sk|xai|pk)[_-])[A-Za-z0-9_\-]{6,}/${1}***REDACTED***/g;
        s/\b([A-Za-z_][A-Za-z0-9_]*(?:KEY|TOKEN|SECRET|PASSWORD)\s*=\s*)([^\s;]+)/${1}***REDACTED***/gi;
    '
}

_bash_ai_observe_failed() {
    [[ -n "$_BASH_AI_LAST_COMMAND" ]] && (( _BASH_AI_LAST_STATUS != 0 ))
}

_bash_ai_observe_should_debrief() {
    local status="$1" cmd="$2" key="$2|$1"
    (( status != 0 )) || return 1
    [[ -n "$cmd" ]] || return 1
    [[ "${BASH_AI_HINTS:-errors}" == "errors" ]] || return 1
    [[ "$key" != "${_BASH_AI_DEBRIEF_LAST_KEY:-}" ]] || return 1
    [[ -z "${_BASH_AI_IN_DEBRIEF:-}" ]] || return 1
}

_bash_ai_observe_hook() {
    local status="$?"
    if [[ -n "${_ble_edit_exec_lastexit+x}" ]]; then
        status="$_ble_edit_exec_lastexit"
    fi
    local now="${SECONDS:-0}" cmd=""
    if [[ $- == *i* ]]; then
        local line; line="$(history 1 2>/dev/null)"
        cmd="$(printf '%s' "$line" | sed -e 's/^[[:space:]]*[0-9][0-9]*[[:space:]]*//' -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//')"
    fi
    case "$cmd" in
        ""|\#*|_bash_ai_*|bash-ai*|history*) cmd="" ;;
    esac
    _BASH_AI_LAST_COMMAND="$cmd"
    _BASH_AI_LAST_STATUS="$status"
    _BASH_AI_OBSERVE_START="$now"

    if _bash_ai_observe_should_debrief "$status" "$cmd"; then
        _BASH_AI_DEBRIEF_LAST_KEY="$cmd|$status"
        _BASH_AI_IN_DEBRIEF=1
        local res ok mode output risky reason fix staged
        res="$("$BASH_AI_BIN" --mode debrief --shell bash --format json --stage \
            --last-command "$(_bash_ai_observe_redact "$cmd")" --exit-code "$status" 2>/dev/null)"
        IFS=$'\t' read -r ok mode output risky reason fix staged <<< "$(printf '%s' "$res" | _bash_ai_json_fields)"
        if [[ "$ok" == "true" ]]; then
            [[ -n "$output" ]] && printf 'bash-ai: %s\n' "$output"
            [[ -n "$fix" ]] && printf 'bash-ai: fix staged - press Ctrl-G on an empty line to insert\n'
        fi
        unset _BASH_AI_IN_DEBRIEF
    elif (( status == 0 )); then
        _BASH_AI_DEBRIEF_LAST_KEY=""
    fi
    return "$status"
}

_bash_ai_verify_bindings() {
    declare -F ble/builtin/bind >/dev/null 2>&1 || return 0
    local widget var found
    local -a names=(
        _bash_ai_trigger _bash_ai_answer _bash_ai_coach
        _bash_ai_explain _bash_ai_depth_cycle
    )
    for widget in "${names[@]}"; do
        found=0
        for var in $(compgen -v _ble_decode_ | grep '_kmap_$'); do
            if declare -p "$var" 2>/dev/null | grep -q "EDIT_COMMAND '$widget'"; then
                found=1
                break
            fi
        done
        if (( found == 0 )); then
            printf 'bash-ai: Warning: key binding for %s failed. Set another BASH_AI_*_KEY.\n' "$widget" >&2
        fi
    done
}

_bash_ai_depth_cycle() {
    local level="${BASH_AI_TEACH_LEVEL:-1}"
    if (( level >= 3 )); then level=1; else level=$((level + 1)); fi
    BASH_AI_TEACH_LEVEL="$level"
    export BASH_AI_TEACH_LEVEL
    printf 'bash-ai: teach depth %s\n' "$level"
}

_bash_ai_init_widget() {
    [[ $- == *i* ]] || return 0
    local coach_key="${BASH_AI_COACH_KEY:-\eo}"
    local explain_key="${BASH_AI_EXPLAIN_KEY:-\ee}"
    local depth_key="${BASH_AI_DEPTH_KEY:-\en}"
    local answer_key="${BASH_AI_ANSWER_KEY:-\C-f}"

    bind -x '"\C-g": _bash_ai_trigger'
    bind -x "\"$answer_key\": _bash_ai_answer"
    bind -x "\"$coach_key\": _bash_ai_coach"
    bind -x "\"$explain_key\": _bash_ai_explain"
    bind -x "\"$depth_key\": _bash_ai_depth_cycle"
    if set -o | grep -qE '^vi[[:space:]]+on'; then
        bind -m vi-insert -x '"\C-g": _bash_ai_trigger'
        bind -m vi-insert -x "\"$answer_key\": _bash_ai_answer"
        bind -m vi-insert -x "\"$coach_key\": _bash_ai_coach"
        bind -m vi-insert -x "\"$explain_key\": _bash_ai_explain"
        bind -m vi-insert -x "\"$depth_key\": _bash_ai_depth_cycle"
    fi
    if [[ "${BASH_AI_HINTS:-errors}" != "off" ]] && \
       [[ "$PROMPT_COMMAND" != *"_bash_ai_observe_hook"* ]]; then
        PROMPT_COMMAND="_bash_ai_observe_hook${PROMPT_COMMAND:+;$PROMPT_COMMAND}"
    fi
    _bash_ai_verify_bindings
}

_bash_ai_init_widget
