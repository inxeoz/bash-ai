#!/usr/bin/env bash
# Local grounding — gather --help, man pages and project files as context.
# Interface: _bash_ai_local_docs(command) → bounded, redacted text block

# Re-sourcing must replace functions from an older install; keep cache intact.
: "${_BASH_AI_DOCS_KEY:=}"
: "${_BASH_AI_DOCS_VALUE:=}"

_bash_ai_local_docs_program() {
    local cmd="$1" word expect_arg=0
    # Drop leading wrappers such as "sudo" or "env VAR=value".
    for word in $cmd; do
        if (( expect_arg )); then expect_arg=0; continue; fi
        case "$word" in
            sudo|command|builtin|env|time) continue ;;
            -u|-C) expect_arg=1; continue ;;
            -*|*=*) continue ;;
        esac
        if [[ "$word" =~ ^[A-Za-z0-9_./][A-Za-z0-9_./+-]*$ ]]; then
            printf '%s' "${word##*/}"
            return 0
        fi
        return 1
    done
    return 1
}

_bash_ai_local_docs_into() {
    [[ "${BASH_AI_LOCAL_DOCS:-1}" == "0" ]] && { _BASH_AI_DOCS_VALUE=""; return 0; }
    local cmd="$1" prog
    prog="$(_bash_ai_local_docs_program "$cmd")" || return 0
    [[ -n "$prog" ]] || return 0

    local key="$PWD|$prog"
    if [[ "$_BASH_AI_DOCS_KEY" == "$key" ]]; then
        return 0
    fi

    local max="${BASH_AI_LOCAL_DOCS_MAX:-4096}"
    local out="" part=""

    if command -v "$prog" >/dev/null 2>&1 && command -v timeout >/dev/null 2>&1; then
        part="$(timeout 3 "$prog" --help 2>&1 | head -c 2048)"
        if (( ${#part} >= 20 )); then
            out="Local docs ($prog --help):"$'\n'"$part"
        fi
    fi

    if [[ -z "$out" ]] && command -v man >/dev/null 2>&1; then
        if command -v col >/dev/null 2>&1; then
            part="$(MANWIDTH=80 man "$prog" 2>/dev/null | col -b | head -c 1536)"
        else
            part="$(MANWIDTH=80 man "$prog" 2>/dev/null | head -c 1536)"
        fi
        if (( ${#part} >= 20 )); then
            out="Local docs (man $prog):"$'\n'"$part"
        fi
    fi

    local file label nl=$'\n'
    for file in README.md Makefile package.json; do
        if [[ -f "$file" ]]; then
            part="$(head -c 512 "$file" 2>/dev/null)"
            if [[ -n "$part" ]]; then
                label="${file}:${nl}${part}"
                if [[ -n "$out" ]]; then out="${out}${nl}${label}"; else out="$label"; fi
            fi
        fi
    done

    out="$(printf '%s' "$out" | head -c "$max")"
    out="$(_bash_ai_observe_redact "$out")"
    _BASH_AI_DOCS_KEY="$key"
    _BASH_AI_DOCS_VALUE="$out"
    return 0
}

_bash_ai_local_docs() {
    _bash_ai_local_docs_into "$1"
    [[ -n "$_BASH_AI_DOCS_VALUE" ]] && printf '%s' "$_BASH_AI_DOCS_VALUE"
    return 0
}
