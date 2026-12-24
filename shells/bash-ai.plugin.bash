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

: "${BASH_AI_TERMINAL_RECORD:=1}"
: "${BASH_AI_TERMINAL_INTERACTIVE:=}"
: "${BASH_AI_TERMINAL_LOG:=${XDG_CONFIG_HOME:-$HOME/.config}/bash-ai/terminal.jsonl}"
: "${BASH_AI_TERMINAL_OUTPUT_MAX:=2048}"
export BASH_AI_TERMINAL_RECORD BASH_AI_TERMINAL_INTERACTIVE BASH_AI_TERMINAL_LOG BASH_AI_TERMINAL_OUTPUT_MAX

# Parse the JSON outcome from `bash-ai --format json` into tab-separated fields:
# ok | mode | output | risky | risk_reason | fix | staged | warning
_bash_ai_json_fields() {
    perl -MJSON::PP -0777 -ne '
        my $d = eval { decode_json($_) } || {};
        for my $k (qw(ok mode output risky risk_reason fix staged warning)) {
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
            if [[ "$risky" == "true" ]]; then
                printf '\n\033[31m⚠️  Risky staged command: %s\033[0m\n' "$output"
                [[ -n "$reason" ]] && printf '\033[31m   (%s)\033[0m\n' "$reason"
            fi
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

# --- Terminal recorder (assistant mode) ------------------------------------

_bash_ai_terminal_skip_cmd() {
    local cmd="$1"
    [[ -z "$cmd" || "$cmd" == \#* ]] && return 0
    case "$cmd" in
        _bash_ai_*|bash-ai*|history*) return 0 ;;
    esac
    return 1
}

_bash_ai_terminal_program_name() {
    local rest="$1" word
    while :; do
        rest="${rest#"${rest%%[![:space:]]*}"}"
        [[ -z "$rest" ]] && return 0
        word="${rest%%[[:space:]]*}"
        if [[ "$word" == *=* || "$word" == sudo || "$word" == command || "$word" == time || "$word" == env ]]; then
            rest="${rest#"$word"}"
            continue
        fi
        printf '%s' "${word##*/}"
        return 0
    done
}

_bash_ai_terminal_interactive() {
    local name="$1" item
    local skip="less more vim vi nvim nano fzf htop top tmux ssh ${BASH_AI_TERMINAL_INTERACTIVE:-}"
    local -a items=()
    read -r -a items <<< "$skip"
    for item in "${items[@]}"; do
        [[ "$name" == "$item" ]] && return 0
    done
    return 1
}

_bash_ai_terminal_history_cmd() {
    local line
    line="$(history 1 2>/dev/null)" || line=""
    line="$(printf '%s' "$line" | sed -e 's/^[[:space:]]*[0-9][0-9]*[[:space:]]*//' -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//')"
    if [[ -z "$line" ]]; then
        printf '%s' "$1"
    else
        printf '%s' "$line"
    fi
}

_bash_ai_terminal_strip_marker() {
    BASH_AI_TERM_MARKER="$2" perl -0777 -ne '
        my $m = quotemeta($ENV{BASH_AI_TERM_MARKER});
        if (/\A.*?^$m\r?\n/ms) { print substr($_, $+[0]); }
    ' "$1" 2>/dev/null
}

_bash_ai_terminal_write() {
    local cmd="$1" name="$2" status="$3" cwd="$4" stdout="$5" stderr="$6" interactive="$7" started="$8"
    BASH_AI_TERM_CMD="$(_bash_ai_observe_redact "$cmd")" \
    BASH_AI_TERM_NAME="$name" \
    BASH_AI_TERM_EXIT="$status" \
    BASH_AI_TERM_CWD="$(_bash_ai_observe_redact "$cwd")" \
    BASH_AI_TERM_STDOUT="$(_bash_ai_observe_redact "$stdout")" \
    BASH_AI_TERM_STDERR="$(_bash_ai_observe_redact "$stderr")" \
    BASH_AI_TERM_INTERACTIVE="$interactive" \
    BASH_AI_TERM_STARTED="$started" \
    perl -MJSON::PP -MEncode=decode_utf8 -e '
        my $d = sub { decode_utf8($ENV{$_[0]} // "") };
        my $is_interactive = ($ENV{BASH_AI_TERM_INTERACTIVE} // "") eq "true";
        my %r = (
            id => 0,
            command => $d->("BASH_AI_TERM_CMD"),
            command_name => $d->("BASH_AI_TERM_NAME"),
            exit_code => int($ENV{BASH_AI_TERM_EXIT} // 0),
            cwd => $d->("BASH_AI_TERM_CWD"),
            stdout => $is_interactive ? undef : $d->("BASH_AI_TERM_STDOUT"),
            stderr => $is_interactive ? undef : $d->("BASH_AI_TERM_STDERR"),
            interactive => $is_interactive ? JSON::PP::true : JSON::PP::false,
            started_at => $d->("BASH_AI_TERM_STARTED"),
        );
        print JSON::PP->new->utf8->encode(\%r), "\n";
    ' 2>/dev/null | "$BASH_AI_BIN" --mode terminal-record --input - >/dev/null 2>&1 || true
}

_bash_ai_terminal_preexec() {
    [[ "${_BASH_AI_TERMINAL_ARMED:-0}" == "1" ]] || return 0
    _BASH_AI_TERMINAL_ARMED=0
    [[ $- == *i* ]] || return 0
    [[ "${BASH_AI_TERMINAL_RECORD:-1}" != "0" ]] || return 0
    _BASH_AI_TERMINAL_CMD=""
    _BASH_AI_TERMINAL_ACTIVE=0
    [[ "${FUNCNAME[1]:-}" == _bash_ai_* ]] && return 0
    [[ "$BASH_COMMAND" == _bash_ai_* || "$BASH_COMMAND" == bash-ai* ]] && return 0

    local cmd; cmd="$(_bash_ai_terminal_history_cmd "$BASH_COMMAND")"
    _bash_ai_terminal_skip_cmd "$cmd" && return 0

    _BASH_AI_TERMINAL_CMD="$cmd"
    _BASH_AI_TERMINAL_NAME="$(_bash_ai_terminal_program_name "$cmd")"
    _BASH_AI_TERMINAL_CWD="$PWD"
    _BASH_AI_TERMINAL_STARTED="$(date -u +"%Y-%m-%dT%H:%M:%SZ" 2>/dev/null)"
    _BASH_AI_TERMINAL_INTERACTIVE=false
    _BASH_AI_TERMINAL_MARKER=""

    if _bash_ai_terminal_interactive "$_BASH_AI_TERMINAL_NAME"; then
        _BASH_AI_TERMINAL_INTERACTIVE=true
        return 0
    fi

    local tmpdir="${TMPDIR:-/tmp}"
    _BASH_AI_TERMINAL_OUT="$(mktemp "$tmpdir/bash-ai-terminal-out.XXXXXX")" || return 0
    _BASH_AI_TERMINAL_ERR="$(mktemp "$tmpdir/bash-ai-terminal-err.XXXXXX")" || {
        rm -f "$_BASH_AI_TERMINAL_OUT"
        return 0
    }
    _BASH_AI_TERMINAL_MARKER="$(head -c 16 /dev/urandom 2>/dev/null | od -An -tx1 2>/dev/null | tr -d ' \n')"
    [[ -n "$_BASH_AI_TERMINAL_MARKER" ]] || _BASH_AI_TERMINAL_MARKER="BASHAI-${RANDOM}-${RANDOM}-$$"
    : > "$_BASH_AI_TERMINAL_OUT"
    : > "$_BASH_AI_TERMINAL_ERR"
    printf '%s\n' "$_BASH_AI_TERMINAL_MARKER" >> "$_BASH_AI_TERMINAL_OUT"
    printf '%s\n' "$_BASH_AI_TERMINAL_MARKER" >> "$_BASH_AI_TERMINAL_ERR"

    exec {_BASH_AI_TERMINAL_FD_OUT}>&1 {_BASH_AI_TERMINAL_FD_ERR}>&2
    exec > >(tee -a "$_BASH_AI_TERMINAL_OUT" >&${_BASH_AI_TERMINAL_FD_OUT})
    _BASH_AI_TERMINAL_TEE_OUT_PID=$!
    exec 2> >(tee -a "$_BASH_AI_TERMINAL_ERR" >&${_BASH_AI_TERMINAL_FD_ERR})
    _BASH_AI_TERMINAL_TEE_ERR_PID=$!
    _BASH_AI_TERMINAL_ACTIVE=1
}

_bash_ai_terminal_precmd() {
    local status=$?
    _BASH_AI_TERMINAL_ARMED=0
    if [[ "${_BASH_AI_TERMINAL_ACTIVE:-0}" == "1" ]]; then
        exec 1>&${_BASH_AI_TERMINAL_FD_OUT} 2>&${_BASH_AI_TERMINAL_FD_ERR}
        exec {_BASH_AI_TERMINAL_FD_OUT}>&- {_BASH_AI_TERMINAL_FD_ERR}>&-
        wait "$_BASH_AI_TERMINAL_TEE_OUT_PID" 2>/dev/null || true
        wait "$_BASH_AI_TERMINAL_TEE_ERR_PID" 2>/dev/null || true
        local cap="${BASH_AI_TERMINAL_OUTPUT_MAX:-2048}"
        local cap2=$(( cap * 4 ))
        local out err
        out="$(_bash_ai_terminal_strip_marker "$_BASH_AI_TERMINAL_OUT" "$_BASH_AI_TERMINAL_MARKER" | head -c "$cap2")"
        err="$(_bash_ai_terminal_strip_marker "$_BASH_AI_TERMINAL_ERR" "$_BASH_AI_TERMINAL_MARKER" | head -c "$cap2")"
        rm -f "$_BASH_AI_TERMINAL_OUT" "$_BASH_AI_TERMINAL_ERR"
        _bash_ai_terminal_write "$_BASH_AI_TERMINAL_CMD" "$_BASH_AI_TERMINAL_NAME" "$status" \
            "$_BASH_AI_TERMINAL_CWD" "$out" "$err" "$_BASH_AI_TERMINAL_INTERACTIVE" "$_BASH_AI_TERMINAL_STARTED"
        _BASH_AI_TERMINAL_ACTIVE=0
    elif [[ -n "${_BASH_AI_TERMINAL_CMD:-}" && "${_BASH_AI_TERMINAL_INTERACTIVE:-}" == "true" ]]; then
        _bash_ai_terminal_write "$_BASH_AI_TERMINAL_CMD" "$_BASH_AI_TERMINAL_NAME" "$status" \
            "$_BASH_AI_TERMINAL_CWD" "" "" true "$_BASH_AI_TERMINAL_STARTED"
    fi
    _BASH_AI_TERMINAL_CMD=""
    return "$status"
}

_bash_ai_terminal_arm() {
    if [[ $- == *i* && "${BASH_AI_TERMINAL_RECORD:-1}" != "0" ]]; then
        _BASH_AI_TERMINAL_ARMED=1
        trap '_bash_ai_terminal_preexec' DEBUG
    else
        _BASH_AI_TERMINAL_ARMED=0
    fi
}

_bash_ai_assistant() {
    local orig="${READLINE_LINE:-}"
    printf '\n%s\n' "$orig"
    _bash_ai_history_save "$orig"
    printf '⠋ Thinking…'
    local res
    res="$("$BASH_AI_BIN" --mode assistant --stage --shell bash --format json --input "$orig" 2>/dev/null)"
    printf '\r\033[K'
    if [[ -z "$res" ]]; then
        printf '\n\033[31m❌ Assistant failed\033[0m\n'
        return 0
    fi
    printf '%s' "$res" | perl -MJSON::PP -0777 -ne '
        my $d = eval { decode_json($_) } || {};
        my $text = defined $d->{rendered} ? $d->{rendered} : ($d->{output} // "");
        print "\n-------------------------------\n", $text, "\n";
        if (defined $d->{warning} && length $d->{warning}) {
            print "\033[33m$d->{warning}\033[0m\n";
        }
        print "-------------------------------\n\n";
    ' 2>/dev/null
    READLINE_LINE=""; READLINE_POINT=0
}

_bash_ai_verify_bindings() {
    declare -F ble/builtin/bind >/dev/null 2>&1 || return 0
    local widget var found
    local -a names=(
        _bash_ai_trigger _bash_ai_answer _bash_ai_assistant
        _bash_ai_coach _bash_ai_explain _bash_ai_depth_cycle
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
    local assistant_key="${BASH_AI_ASSISTANT_KEY:-\C-k}"

    bind -x '"\C-g": _bash_ai_trigger'
    bind -x "\"$answer_key\": _bash_ai_answer"
    bind -x "\"$assistant_key\": _bash_ai_assistant"
    bind -x "\"$coach_key\": _bash_ai_coach"
    bind -x "\"$explain_key\": _bash_ai_explain"
    bind -x "\"$depth_key\": _bash_ai_depth_cycle"
    if set -o | grep -qE '^vi[[:space:]]+on'; then
        bind -m vi-insert -x '"\C-g": _bash_ai_trigger'
        bind -m vi-insert -x "\"$answer_key\": _bash_ai_answer"
        bind -m vi-insert -x "\"$assistant_key\": _bash_ai_assistant"
        bind -m vi-insert -x "\"$coach_key\": _bash_ai_coach"
        bind -m vi-insert -x "\"$explain_key\": _bash_ai_explain"
        bind -m vi-insert -x "\"$depth_key\": _bash_ai_depth_cycle"
    fi
    local pre=""
    if [[ "${BASH_AI_TERMINAL_RECORD:-1}" != "0" ]]; then
        pre="_bash_ai_terminal_precmd"
    fi
    if [[ "${BASH_AI_HINTS:-errors}" != "off" ]]; then
        pre="${pre:+${pre};}_bash_ai_observe_hook"
    fi
    if [[ -n "$pre" && "$PROMPT_COMMAND" != *"_bash_ai_terminal_precmd"* ]]; then
        PROMPT_COMMAND="${pre}${PROMPT_COMMAND:+;$PROMPT_COMMAND}"
    fi
    if [[ "${BASH_AI_TERMINAL_RECORD:-1}" != "0" && "$PROMPT_COMMAND" != *"_bash_ai_terminal_arm"* ]]; then
        PROMPT_COMMAND="${PROMPT_COMMAND:+${PROMPT_COMMAND};}_bash_ai_terminal_arm"
    fi
    _bash_ai_verify_bindings
}

_bash_ai_init_widget
