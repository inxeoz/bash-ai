#!/usr/bin/env zsh
# bash-ai zsh adapter — thin ZLE glue around the Rust `bash-ai` binary.

: "${BASH_AI_BIN:=bash-ai}"
: "${BASH_AI_PENDING_FILE:=/tmp/bash-ai-pending}"
export BASH_AI_PENDING_FILE

: "${_BASH_AI_LAST_COMMAND:=}"
: "${_BASH_AI_LAST_STATUS:=0}"
: "${_BASH_AI_DEBRIEF_LAST_KEY:=}"

# Parse `bash-ai --format json` into tab-separated fields:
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
    print -s -- "# $1" 2>/dev/null || true
}

_bash_ai_zle_trigger() {
    local orig="$BUFFER"
    local res ok mode output risky reason fix staged

    if [[ -z "$orig" ]]; then
        res="$("${BASH_AI_BIN}" --mode pop --shell zsh --format json 2>/dev/null)"
        IFS=$'\t' read -r ok mode output risky reason fix staged <<< "$(printf '%s' "$res" | _bash_ai_json_fields)"
        if [[ "$ok" == "true" && -n "$output" ]]; then
            BUFFER="$output"; CURSOR=${#BUFFER}
        else
            printf '\n\033[33mType a request and press Ctrl-G, or use: bash-ai "query"\033[0m\n'
        fi
        zle reset-prompt
        return 0
    fi

    printf '\n%s\n' "$orig"
    _bash_ai_history_save "$orig"
    printf '⠋ Querying…'
    res="$("${BASH_AI_BIN}" --mode command --shell zsh --format json "$orig" 2>/dev/null)"
    printf '\r\033[K'
    IFS=$'\t' read -r ok mode output risky reason fix staged <<< "$(printf '%s' "$res" | _bash_ai_json_fields)"

    if [[ "$ok" == "true" && -n "$output" ]]; then
        if [[ "$risky" == "true" ]]; then
            printf '\n\033[31m⚠️  Risky command detected: %s\033[0m\n' "$output"
            [[ -n "$reason" ]] && printf '\033[31m   (%s)\033[0m\n' "$reason"
            local ans; read -rp "Continue? [y/N] " ans || ans=""
            if [[ "$ans" != [yY]* ]]; then
                BUFFER="$orig"; CURSOR=${#orig}
                zle reset-prompt
                return 0
            fi
        fi
        BUFFER="$output"; CURSOR=${#BUFFER}
    else
        printf '\n\033[31m❌ Failed to generate command\033[0m\n'
        [[ -n "$output" ]] && printf '\033[31m%s\033[0m\n' "$output"
        printf '\n'
    fi
    zle reset-prompt
}

_bash_ai_zle_answer() {
    local orig="$BUFFER"
    if [[ -z "$orig" ]]; then
        printf '\n\033[33mType a question and press Ctrl-F to search the web\033[0m\n'
        return 0
    fi
    printf '\n%s\n' "$orig"
    _bash_ai_history_save "$orig"
    printf '⠋ Searching…'
    local answer; answer="$("${BASH_AI_BIN}" --mode answer --shell zsh "$orig" 2>/dev/null)"
    local code=$?
    printf '\r\033[K'
    if (( code == 0 )) && [[ -n "$answer" ]]; then
        printf '\n'; printf -- '-------------------------------\n'
        printf '%s\n' "$answer"
        printf -- '-------------------------------\n\n'
        BUFFER=""; CURSOR=0
    else
        printf '\n\033[31m❌ Failed to get an answer\033[0m\n'
        [[ -n "$answer" ]] && printf '\033[31m%s\033[0m\n' "$answer"
        printf '\n'
    fi
    zle reset-prompt
}

_bash_ai_zle_coach() {
    if [[ -z "$BUFFER" ]]; then
        printf '\n\033[33mType a command and press Alt-o for coaching\033[0m\n'
        return 0
    fi
    printf '\n'
    "${BASH_AI_BIN}" --mode coach --shell zsh --input "$BUFFER" 2>/dev/null
    zle reset-prompt
}

_bash_ai_zle_explain() {
    local line="$BUFFER"
    if [[ -z "$line" ]] && [[ -s "$BASH_AI_PENDING_FILE" ]]; then
        line="$(cat "$BASH_AI_PENDING_FILE")"
    fi
    if [[ -z "$line" ]]; then
        printf '\n\033[33mType a command and press Alt-e to explain it\033[0m\n'
        return 0
    fi
    printf '\n'
    "${BASH_AI_BIN}" --mode explain --shell zsh --input "$line" 2>/dev/null
    zle reset-prompt
}

_bash_ai_zle_depth() {
    local level="${BASH_AI_TEACH_LEVEL:-1}"
    if (( level >= 3 )); then level=1; else level=$((level + 1)); fi
    BASH_AI_TEACH_LEVEL="$level"
    export BASH_AI_TEACH_LEVEL
    printf 'bash-ai: teach depth %s\n' "$level"
    zle reset-prompt
}

_bash_ai_precmd() {
    local code=$?
    local cmd; cmd="$(fc -ln -1 2>/dev/null | sed 's/^[[:space:]]*//')"
    case "$cmd" in
        ""|\#*|_bash_ai_*|bash-ai*|history*) cmd="" ;;
    esac
    _BASH_AI_LAST_COMMAND="$cmd"
    _BASH_AI_LAST_STATUS="$code"
    local key="$cmd|$code"
    if (( code != 0 )) && [[ -n "$cmd" ]] && \
       [[ "${BASH_AI_HINTS:-errors}" == "errors" ]] && \
       [[ "$key" != "${_BASH_AI_DEBRIEF_LAST_KEY:-}" ]] && \
       [[ -z "${_BASH_AI_IN_DEBRIEF:-}" ]]; then
        _BASH_AI_DEBRIEF_LAST_KEY="$key"
        _BASH_AI_IN_DEBRIEF=1
        local res ok mode output risky reason fix staged
        res="$("${BASH_AI_BIN}" --mode debrief --shell zsh --format json --stage \
            --last-command "$cmd" --exit-code "$code" 2>/dev/null)"
        IFS=$'\t' read -r ok mode output risky reason fix staged <<< "$(printf '%s' "$res" | _bash_ai_json_fields)"
        if [[ "$ok" == "true" ]]; then
            [[ -n "$output" ]] && printf 'bash-ai: %s\n' "$output"
            [[ -n "$fix" ]] && printf 'bash-ai: fix staged - press Ctrl-G on an empty line to insert\n'
        fi
        unset _BASH_AI_IN_DEBRIEF
    elif (( code == 0 )); then
        _BASH_AI_DEBRIEF_LAST_KEY=""
    fi
}

zle -N _bash_ai_trigger _bash_ai_zle_trigger
zle -N _bash_ai_answer _bash_ai_zle_answer
zle -N _bash_ai_coach _bash_ai_zle_coach
zle -N _bash_ai_explain _bash_ai_zle_explain
zle -N _bash_ai_depth_cycle _bash_ai_zle_depth

bindkey "^G" _bash_ai_trigger
bindkey "${BASH_AI_ANSWER_KEY:-^F}" _bash_ai_answer
bindkey "${BASH_AI_COACH_KEY:-^[o}" _bash_ai_coach
bindkey "${BASH_AI_EXPLAIN_KEY:-^[e}" _bash_ai_explain
bindkey "${BASH_AI_DEPTH_KEY:-^[n}" _bash_ai_depth_cycle

if [[ "${BASH_AI_HINTS:-errors}" != "off" ]]; then
    precmd_functions=(${precmd_functions[@]:#_bash_ai_precmd} _bash_ai_precmd)
fi
