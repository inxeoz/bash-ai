#!/usr/bin/env bash
# Widget — thin adapter for readline. Delegates to deep modules:
#   Risk (is_risky), History (save), Queue (pending), Orchestration (query)

_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
for _f in risk history queue prompt conversation observe brief localdocs teach; do
    [[ -f "${_dir}/${_f}.bash" ]] && source "${_dir}/${_f}.bash"
done
[[ -f "${_dir}/context.bash" ]] && source "${_dir}/context.bash" 2>/dev/null || true
[[ -f "${_dir}/search.bash" ]] && source "${_dir}/search.bash" 2>/dev/null || true
[[ -f "${_dir}/utils.bash" ]] && source "${_dir}/utils.bash" 2>/dev/null || true
unset _dir _f

# Fallback if risk/history not loaded (standalone sourcing)
if ! declare -F _bash_ai_is_risky >/dev/null 2>&1; then
    _bash_ai_is_risky() { return 1; }
fi
if ! declare -F _bash_ai_history_save >/dev/null 2>&1; then
    _bash_ai_history_save() {
        local _line="$1"; local _old_histignore="${HISTIGNORE-}" _old_histcontrol="${HISTCONTROL-}"
        HISTIGNORE=""; HISTCONTROL=""; set -o history 2>/dev/null || true
        history -s "# $_line" 2>/dev/null || true; history -a 2>/dev/null || true
        HISTIGNORE="$_old_histignore"; HISTCONTROL="$_old_histcontrol"
    }
fi

_bash_ai_trigger() {
    local line="${READLINE_LINE:-}"
    if [[ -z "$line" ]] && _bash_ai_queue_has 2>/dev/null; then
        READLINE_LINE="$(_bash_ai_queue_pop 2>/dev/null)"
        READLINE_POINT="${#READLINE_LINE}"
        return 0
    fi
    if [[ -z "$line" ]]; then
        printf '\n\033[33mType a request and press Ctrl-G, or use: ,, query\033[0m\n'
        printf '\033[33mType a question and press Ctrl-F to search the web\033[0m\n'
        return 0
    fi
    printf '\n%s\n' "$line"
    _bash_ai_history_save "$line"
    printf '⠋ Querying…'
    local cmd; cmd="$(_bash_ai_query "$line" 2>/dev/null)"
    local exit_code=$?
    printf '\r\033[K'
    if (( exit_code == 0 )) && [[ -n "$cmd" ]] && [[ "$cmd" != "Error:"* ]] && [[ "$cmd" != "API Error:"* ]]; then
        if _bash_ai_is_risky "$cmd"; then
            printf '\n\033[31m⚠️  Risky command detected: %s\033[0m\n' "$cmd"
            local ans; read -rp "Continue? [y/N] " ans || ans=""
            if [[ "$ans" != [yY]* ]]; then READLINE_LINE="$line"; READLINE_POINT="${#line}"; return 0; fi
        fi
        READLINE_LINE="$cmd"; READLINE_POINT="${#cmd}"
    else
        printf '\n\033[31m❌ Failed to generate command\033[0m\n'
        [[ -n "$cmd" ]] && printf '\033[31m%s\033[0m\n' "$cmd"
        printf '\n'
    fi
}

_bash_ai_answer() {
    local line="${READLINE_LINE:-}"
    if [[ -z "$line" ]]; then
        printf '\n\033[33mType a question and press Ctrl-F to search the web\033[0m\n'
        return 0
    fi
    printf '\n%s\n' "$line"
    _bash_ai_history_save "$line"
    printf '⠋ Searching…'
    local answer; answer="$(_bash_ai_query "$line" "teach" 2>/dev/null)"
    local exit_code=$?
    printf '\r\033[K'
    if (( exit_code == 0 )) && [[ -n "$answer" ]] && [[ "$answer" != "Error:"* ]] && [[ "$answer" != "API Error:"* ]]; then
        _bash_ai_conv_append "$line" "$answer"
        printf '\n'; _bash_ai_print_separator; _bash_ai_render_markdown "$answer"; printf '\n'; _bash_ai_print_separator; printf '\n'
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
    _bash_ai_teach_coach "$line"
}

_bash_ai_explain() {
    if _bash_ai_observe_failed 2>/dev/null; then
        _bash_ai_teach_debrief 0
        return 0
    fi
    local line="${READLINE_LINE:-}"
    if [[ -z "$line" ]] && _bash_ai_queue_has 2>/dev/null; then
        line="$(cat "$BASH_AI_PENDING_FILE")"
    fi
    if [[ -z "$line" ]]; then
        printf '\n\033[33mType a command and press Alt-e to explain it\033[0m\n'
        return 0
    fi
    _bash_ai_teach_explain "$line"
}

# ble.sh can accept bind -x without creating a keymap entry (for example "\e?").
# Warn once at startup so a bad key never fails silently.
_bash_ai_verify_bindings() {
    declare -F ble/builtin/bind >/dev/null 2>&1 || return 0
    local widget var found
    local -a names=(
        _bash_ai_trigger _bash_ai_answer _bash_ai_coach
        _bash_ai_explain _bash_ai_teach_depth_cycle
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

_bash_ai_init_widget() {
    if [[ $- != *i* ]]; then return 0; fi
    local coach_key="${BASH_AI_COACH_KEY:-\eo}"
    local explain_key="${BASH_AI_EXPLAIN_KEY:-\ee}"
    local depth_key="${BASH_AI_DEPTH_KEY:-\en}"
    local answer_key="${BASH_AI_ANSWER_KEY:-\C-f}"

    bind -x '"\C-g": _bash_ai_trigger'
    bind -x "\"$answer_key\": _bash_ai_answer"
    bind -x "\"$coach_key\": _bash_ai_coach"
    bind -x "\"$explain_key\": _bash_ai_explain"
    bind -x "\"$depth_key\": _bash_ai_teach_depth_cycle"
    if set -o | grep -qE '^vi[[:space:]]+on'; then
        bind -m vi-insert -x '"\C-g": _bash_ai_trigger'
        bind -m vi-insert -x "\"$answer_key\": _bash_ai_answer"
        bind -m vi-insert -x "\"$coach_key\": _bash_ai_coach"
        bind -m vi-insert -x "\"$explain_key\": _bash_ai_explain"
        bind -m vi-insert -x "\"$depth_key\": _bash_ai_teach_depth_cycle"
    fi
    if [[ "$PROMPT_COMMAND" != *"_bash_ai_conv_keep_or_clear"* ]]; then
        PROMPT_COMMAND="${PROMPT_COMMAND:+$PROMPT_COMMAND;}_bash_ai_conv_keep_or_clear"
    fi
    if declare -F _bash_ai_observe_init >/dev/null 2>&1; then
        _bash_ai_observe_init
    fi
    _bash_ai_verify_bindings
}
