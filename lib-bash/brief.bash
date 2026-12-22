#!/usr/bin/env bash
# Brief module — user-owned session brief hiding file path and size cap.
# Interface: _bash_ai_brief_file()     → path
#            _bash_ai_brief_context()  → redacted brief, capped
#            bash-ai note "text"       append a note
#            bash-ai brief             show the brief
#            bash-ai forget            remove the brief

_bash_ai_brief_file() {
    printf '%s' "${BASH_AI_BRIEF_FILE:-${XDG_CONFIG_HOME:-$HOME/.config}/bash-ai/brief.md}"
}

_bash_ai_brief_append() {
    local text="$1"
    [[ -n "$text" ]] || return 1
    local file; file="$(_bash_ai_brief_file)"
    mkdir -p "$(dirname "$file")" 2>/dev/null || return 1
    local safe; safe="$(_bash_ai_observe_redact "$text" | tr '\n' ' ' | sed 's/[[:space:]]*$//')"
    printf -- '- %s\n' "$safe" >> "$file"
    printf 'bash-ai: note saved\n'
}

_bash_ai_brief_context() {
    local max="${BASH_AI_BRIEF_MAX:-1024}"
    (( max < 1 )) && return 0
    local file; file="$(_bash_ai_brief_file)"
    [[ -s "$file" ]] || return 0
    local body; body="$(head -c "$max" "$file" 2>/dev/null)"
    [[ -n "$body" ]] || return 0
    printf 'Session brief:\n%s' "$(_bash_ai_observe_redact "$body")"
}

bash-ai-brief() {
    local file; file="$(_bash_ai_brief_file)"
    if [[ -s "$file" ]]; then
        cat "$file"
    else
        printf 'bash-ai: brief is empty (add notes with: bash-ai note "text")\n'
    fi
}

bash-ai-forget() {
    local file; file="$(_bash_ai_brief_file)"
    rm -f "$file"
    printf 'bash-ai: brief cleared\n'
}
