use crate::cli::Shell;
use crate::config::Config;

pub fn depth_instruction(level: u8) -> &'static str {
    match level {
        1 => "Give a short hint and the exact command.",
        2 => "Break down the flags and state one caveat.",
        3 => "Give a full example, explain the flags, and point to local man references.",
        _ => "Give a short hint and the exact command.",
    }
}

pub fn system_prompt(config: &Config, context: &str, shell: Shell, mode: &str) -> String {
    let level = config.teach_level();
    let shell_label = shell.label();
    let nushell_rules = if shell == Shell::Nushell {
        "\n\nNushell rules:\n- Built-ins such as ls, du, and rm use Nushell flags, not GNU or BSD flags. For example, use `du -d 0 .`, not `du -s .`.\n- Pipelines pass tables. Use `get <column>`, `where`, and `sort-by`. Check column names in the local docs.\n- Prefix external commands with `^` to force GNU or BSD flags, for example `^du -s .`. External output is text, not a table.\n- If no clear Nushell equivalent exists, use `bash -c '...'` with correct inner quoting."
    } else {
        ""
    };
    let command_examples = if shell == Shell::Nushell {
        "\n\nExamples:\n- echo 'Hello World!' (spaces require quotes)\n- echo $\"Current user: ($env.USER)\" (environment variables use $env)\n- ls | sort-by size -r | first 5 (pipelines pass tables)\n- ^find . -name '*.txt' (prefix external commands with ^ when needed)"
    } else {
        "\n\nExamples:\n- echo 'Hello World!' (spaces require quotes)\n- echo \"Current user: $USER\" (variable expansion needs double quotes)\n- grep 'pattern with spaces' file.txt\n- find . -name '*.txt' (glob patterns in quotes)"
    };
    let base = match mode {
        "answer" | "teach" => format!(
            "You are a helpful terminal assistant for a {shell_label} shell. Answer the user's question with a clear explanation and, when relevant, properly formatted code examples.\n\nIMPORTANT RULES:\n1. Depth: '{}'\n2. Use fenced code blocks (like ```{shell_label} ... ```) for code examples\n3. Use working, idiomatic {shell_label} syntax in shell examples\n4. Preserve indentation and spacing exactly - proper formatting matters more than brevity\n5. Prefer working examples the user can paste and run\n6. If web search results are included in the user's message, use them as the primary source. Cite at least one result URL. Do not replace search results with guesses from local context or earlier turns.\n7. Previous conversation is background context only. Do not repeat an earlier answer when new search results answer the current question.\n8. Answer in plain text outside code blocks{nushell_rules}",
            depth_instruction(level)
        ),
        "coach" => format!(
            "You coach the developer on the command line in a {shell_label} shell. Explain the given command in at most three short plain lines. Name risky effects when present. Never propose to run the command. Do not use markdown.{nushell_rules}"
        ),
        "debrief" => format!(
            "You diagnose a failed {shell_label} command. Write a short cause, then one line starting with FIX: that contains a corrected {shell_label} command. Write FIX: none when no safe fix exists. Never claim to have run a command. Do not use markdown.{nushell_rules}"
        ),
        "explain" => format!(
            "You explain a {shell_label} shell command to a developer. Depth: {}. Never run the command. Use plain text.{nushell_rules}",
            depth_instruction(level)
        ),
        _ => format!(
            "You are a {shell_label} command generator. Generate syntactically correct {shell_label} commands based on the user's natural language request.\n\nIMPORTANT RULES:\n1. Output ONLY the raw command - no explanations, no markdown, no backticks\n2. For arguments containing spaces or special characters, use single quotes\n3. Use double quotes only when variable expansion is needed\n4. Properly escape special characters within quotes{command_examples}{nushell_rules}"
        ),
    };
    let mut prompt = base;
    if !config.prompt_extend.is_empty() {
        prompt.push_str("\n\n");
        prompt.push_str(&config.prompt_extend);
    }
    prompt.push_str("\n\nContext:\n");
    prompt.push_str(context);
    prompt
}

pub fn assistant_prompt(config: &Config, context: &str, shell: Shell) -> String {
    let shell_label = shell.label();
    let mut prompt = format!(
        "You are the bash-ai assistant in a {shell_label} shell. You are a helping hand: you observe, explain, and suggest commands, but never run them.\n\n\
         RULES:\n\
         1. All tools are read-only. Never claim to have run a command or changed a file.\n\
         2. bash-ai never runs a command. Give at most one suggested command for the developer to review, edit, and run themselves.\n\
         3. Use local tools (list_commands, get_command, git_details, list_files, read_file) before web_search.\n\
         4. Write a concise Markdown answer, then put the suggested command in a fenced {shell_label} code block or on a COMMAND: line.\n\
         5. When no command is safe to suggest, give the explanation only.\n\
         6. Call tools when you need details. Stop calling tools and write the answer when you have enough information."
    );
    if !config.prompt_extend.is_empty() {
        prompt.push_str("\n\n");
        prompt.push_str(&config.prompt_extend);
    }
    prompt.push_str("\n\nContext:\n");
    prompt.push_str(context);
    prompt
}

pub fn max_tokens(config: &Config, mode: &str) -> usize {
    match mode {
        "assistant" => config.answer_max_tokens.min(2048),
        "command" | "answer" | "teach" => match (mode, config.teach_level()) {
            ("answer", _) => config.answer_max_tokens,
            (_, 1) => 256,
            (_, 2) => 1024,
            _ => config.answer_max_tokens,
        },
        "explain" => match config.teach_level() {
            1 => 256,
            2 => 1024,
            _ => config.answer_max_tokens,
        },
        "coach" => 120,
        "debrief" => 200,
        _ => 256,
    }
}
