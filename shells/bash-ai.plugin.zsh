#!/usr/bin/env zsh
# bash-ai zsh adapter — thin ZLE glue around the Rust `bash-ai` binary.

: "${BASH_AI_BIN:=bash-ai}"
: "${BASH_AI_PENDING_FILE:=/tmp/bash-ai-pending}"
export BASH_AI_PENDING_FILE

: "${_BASH_AI_LAST_COMMAND:=}"
: "${_BASH_AI_LAST_STATUS:=0}"
: "${_BASH_AI_DEBRIEF_LAST_KEY:=}"

: "${BASH_AI_TERMINAL_RECORD:=1}"
: "${BASH_AI_TERMINAL_INTERACTIVE:=}"
: "${BASH_AI_TERMINAL_LOG:=${XDG_CONFIG_HOME:-$HOME/.config}/bash-ai/terminal.jsonl}"
: "${BASH_AI_TERMINAL_OUTPUT_MAX:=2048}"
export BASH_AI_TERMINAL_RECORD BASH_AI_TERMINAL_INTERACTIVE BASH_AI_TERMINAL_LOG BASH_AI_TERMINAL_OUTPUT_MAX

# Parse `bash-ai --format json` into tab-separated fields:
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
    print -s -- "# $1" 2>/dev/null || true
}

_bash_ai_zle_trigger() {
    local orig="$BUFFER"
    local res ok mode output risky reason fix staged

    if [[ -z "$orig" ]]; then
        res="$("${BASH_AI_BIN}" --mode pop --shell zsh --format json 2>/dev/null)"
        IFS=$'\t' read -r ok mode output risky reason fix staged <<< "$(printf '%s' "$res" | _bash_ai_json_fields)"
        if [[ "$ok" == "true" && -n "$output" ]]; then
            if [[ "$risky" == "true" ]]; then
                printf '\n\033[31m⚠️  Risky staged command: %s\033[0m\n' "$output"
                [[ -n "$reason" ]] && printf '\033[31m   (%s)\033[0m\n' "$reason"
            fi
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


# --- Terminal recorder (assistant mode) ------------------------------------

_bash_ai_terminal_redact() {
    printf '%s' "$1" | perl -0777 -pe '
        s/(Bearer\s+)[A-Za-z0-9._\-]+/${1}***REDACTED***/g;
        s/\b((?:gsk|sk-ant|sk|xai|pk)[_-])[A-Za-z0-9_\-]{6,}/${1}***REDACTED***/g;
        s/\b([A-Za-z_][A-Za-z0-9_]*(?:KEY|TOKEN|SECRET|PASSWORD)\s*=\s*)([^\s;]+)/${1}***REDACTED***/gi;
    '
}

_bash_ai_terminal_skip_cmd() {
    local cmd="$1"
    [[ -z "$cmd" || "$cmd" == \#* ]] && return 0
    case "$cmd" in
        _bash_ai_*|bash-ai*|history*) return 0 ;;
    esac
    return 1
}

_bash_ai_terminal_program_name() {
    printf '%s' "$1" | sed -E 's/^[[:space:]]+//' | awk '{
        while ($1 ~ /^[A-Za-z_][A-Za-z0-9_]*=/ || $1 == "sudo" || $1 == "command" || $1 == "time" || $1 == "env") {
            $1 = ""; sub(/^[[:space:]]+/, "")
        }
        n = split($1, a, "/"); print a[n]
    }'
}

_bash_ai_terminal_interactive() {
    local name="$1" item
    local skip="less more vim vi nvim nano fzf htop top tmux ssh ${BASH_AI_TERMINAL_INTERACTIVE:-}"
    for item in $=skip; do
        [[ "$name" == "$item" ]] && return 0
    done
    return 1
}

_bash_ai_terminal_strip_marker() {
    BASH_AI_TERM_MARKER="$2" perl -0777 -ne '
        my $m = quotemeta($ENV{BASH_AI_TERM_MARKER});
        if (/\A.*?^$m\r?\n/ms) { print substr($_, $+[0]); }
    ' "$1" 2>/dev/null
}

_bash_ai_terminal_write() {
    local cmd="$1" name="$2" status="$3" cwd="$4" stdout="$5" stderr="$6" interactive="$7" started="$8"
    BASH_AI_TERM_CMD="$(_bash_ai_terminal_redact "$cmd")" \
    BASH_AI_TERM_NAME="$name" \
    BASH_AI_TERM_EXIT="$status" \
    BASH_AI_TERM_CWD="$(_bash_ai_terminal_redact "$cwd")" \
    BASH_AI_TERM_STDOUT="$(_bash_ai_terminal_redact "$stdout")" \
    BASH_AI_TERM_STDERR="$(_bash_ai_terminal_redact "$stderr")" \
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
    ' 2>/dev/null | "${BASH_AI_BIN}" --mode terminal-record --input - >/dev/null 2>&1 || true
}

_bash_ai_terminal_preexec() {
    [[ "${BASH_AI_TERMINAL_RECORD:-1}" != "0" ]] || return 0
    local cmd="$1"
    _BASH_AI_TERMINAL_CMD=""
    _BASH_AI_TERMINAL_ACTIVE=0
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

_bash_ai_zle_assistant() {
    local orig="$BUFFER"
    printf '\n%s\n' "$orig"
    _bash_ai_history_save "$orig"
    printf '⠋ Thinking…'
    local res
    res="$("${BASH_AI_BIN}" --mode assistant --stage --shell zsh --format json --input "$orig" 2>/dev/null)"
    printf '\r\033[K'
    if [[ -z "$res" ]]; then
        printf '\n\033[31m❌ Assistant failed\033[0m\n'
        zle reset-prompt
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
    BUFFER=""; CURSOR=0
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

zle -N _bash_ai_assistant _bash_ai_zle_assistant
zle -N _bash_ai_trigger _bash_ai_zle_trigger
zle -N _bash_ai_answer _bash_ai_zle_answer
zle -N _bash_ai_coach _bash_ai_zle_coach
zle -N _bash_ai_explain _bash_ai_zle_explain
zle -N _bash_ai_depth_cycle _bash_ai_zle_depth

_bash_ai_assistant_key="${BASH_AI_ASSISTANT_KEY:-^K}"
if [[ "$_bash_ai_assistant_key" == '\C-'* ]]; then
    _bash_ai_assistant_ch="${_bash_ai_assistant_key[-1]}"
    _bash_ai_assistant_key="^${(U)_bash_ai_assistant_ch}"
fi
bindkey "$_bash_ai_assistant_key" _bash_ai_assistant
bindkey "^G" _bash_ai_trigger
bindkey "${BASH_AI_ANSWER_KEY:-^F}" _bash_ai_answer
bindkey "${BASH_AI_COACH_KEY:-^[o}" _bash_ai_coach
bindkey "${BASH_AI_EXPLAIN_KEY:-^[e}" _bash_ai_explain
bindkey "${BASH_AI_DEPTH_KEY:-^[n}" _bash_ai_depth_cycle

if [[ "${BASH_AI_TERMINAL_RECORD:-1}" != "0" ]]; then
    preexec_functions=(${preexec_functions[@]:#_bash_ai_terminal_preexec} _bash_ai_terminal_preexec)
    precmd_functions=(${precmd_functions[@]:#_bash_ai_terminal_precmd} _bash_ai_terminal_precmd)
fi
if [[ "${BASH_AI_HINTS:-errors}" != "off" ]]; then
    precmd_functions=(${precmd_functions[@]:#_bash_ai_precmd} _bash_ai_precmd)
fi
