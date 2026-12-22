#!/usr/bin/env bash
# Prompt module — deep interface hides escaping + system prompt building.
# Interface: _bash_ai_escape_json(str) → escaped
#            _bash_ai_get_system_prompt(context, mode) → prompt
#            _bash_ai_print_separator()

_bash_ai_escape_json() {
    printf '%s' "$1" | perl -0777 -pe 's/\\/\\\\/g; s/"/\\"/g; s/\t/\\t/g; s/\r/\\r/g; s/\n/\\n/g; s/\f/\\f/g; s/\x08/\\b/g; s/[\x00-\x07\x0B\x0E-\x1F]//g'
}

_bash_ai_depth_instruction() {
    local level="$1"
    case "$level" in
        1) printf 'Give a short hint and the exact command.' ;;
        2) printf 'Break down the flags and state one caveat.' ;;
        3) printf 'Give a full example, explain the flags, and point to local man references.' ;;
        *) printf 'Give a short hint and the exact command.' ;;
    esac
}

_bash_ai_get_system_prompt() {
    local context="$1" mode="${2:-command}" base_prompt=""
    local level; level="$(_bash_ai_teach_level 2>/dev/null || printf '1')"
    if [[ "$mode" == "answer" || "$mode" == "teach" ]]; then
        base_prompt='You are a helpful terminal assistant. Answer the user'"'"'s question with a clear explanation and, when relevant, properly formatted code examples.

IMPORTANT RULES:
1. Depth: '"'"'$(_bash_ai_depth_instruction "$level")'"'"'
2. Use fenced code blocks (like ```python ... ```) for code examples
3. Preserve indentation and spacing exactly - proper formatting matters more than brevity
4. Prefer working, idiomatic examples the user can paste and run
5. If web search results are included in the user'"'"'s message, use them as the primary source and cite their URLs
6. If a previous conversation is included in the user'"'"'s message, it is context: interpret the current question as a follow-up to it
7. Answer in plain text outside code blocks'
    elif [[ "$mode" == "coach" ]]; then
        base_prompt='You coach the developer on the command line. Explain the given command in at most three short plain lines. Name risky effects when present. Never propose to run the command. Do not use markdown.'
    elif [[ "$mode" == "debrief" ]]; then
        base_prompt='You diagnose a failed shell command. Write a short cause, then one line starting with FIX: that contains a corrected command. Write FIX: none when no safe fix exists. Never claim to have run a command. Do not use markdown.'
    elif [[ "$mode" == "explain" ]]; then
        base_prompt='You explain a shell command to a developer. Depth: '"'"'$(_bash_ai_depth_instruction "$level")'"'"'. Never run the command. Use plain text.'
    else
        base_prompt='You are a bash command generator. Generate syntactically correct bash commands based on the user'"'"'s natural language request.

IMPORTANT RULES:
1. Output ONLY the raw command - no explanations, no markdown, no backticks
2. For arguments containing spaces or special characters, use single quotes
3. Use double quotes only when variable expansion is needed
4. Properly escape special characters within quotes

Examples:
- echo '"'"'Hello World!'"'"' (spaces require quotes)
- echo "Current user: $USER" (variable expansion needs double quotes)
- grep '"'"'pattern with spaces'"'"' file.txt
- find . -name '"'"'*.txt'"'"' (glob patterns in quotes)'
    fi
    printf '%b' "$base_prompt"
    if [[ -n "$BASH_AI_PROMPT_EXTEND" ]]; then
        printf '\n\n%b' "$BASH_AI_PROMPT_EXTEND"
    fi
    printf '\n\nContext:\n%s' "$context"
}

_bash_ai_print_separator() {
    printf -- '-------------------------------\n'
}
