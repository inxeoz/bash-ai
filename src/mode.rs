use crate::brief;
use crate::cli::{Cli, Format, Mode as OpMode, Shell};
use crate::config::Config;
use crate::conversation;
use crate::localdocs::{local_docs_into, DocsCache};
use crate::output::Outcome;
use crate::prompt;
use crate::provider::{
    self, AssistantTurn, QueryRequest, ToolCall, ToolMessage, ToolQuery, ToolResult, ToolSpec,
};
use crate::queue;
use crate::redact::redact;
use crate::registry::ResolvedProvider;
use crate::render;
use crate::search;
use crate::terminal::{self, CommandRecord};
use anyhow::Result;
use regex::Regex;
use serde_json::json;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const VERSION: &str = "0.6.0";

pub fn run(cli: &Cli, config: &Config) -> Result<Outcome> {
    let mode = cli.effective_mode();
    let shell = cli.shell.unwrap_or_else(Shell::detect);

    match mode {
        OpMode::Version => return Ok(Outcome::success("version", format!("bash-ai {VERSION}"))),
        OpMode::Help => return Ok(Outcome::success("help", <Cli as clap::CommandFactory>::command().render_help().to_string())),
        OpMode::Note => {
            let text = cli.query_text();
            return Ok(Outcome::success("note", brief::append(config, &text)?));
        }
        OpMode::Brief => return Ok(Outcome::success("brief", brief::show(config))),
        OpMode::Forget => return Ok(Outcome::success("forget", brief::forget(config)?)),
        OpMode::Reset => return Ok(Outcome::success("reset", conversation::reset(config)?)),
        OpMode::Depth => {
            let level = config.teach_level();
            return Ok(Outcome::success("depth", format!("bash-ai: teach depth {level}")));
        }
        OpMode::Status => return Ok(Outcome::success("status", config.status_text(None))),
        OpMode::Pending => {
            let exists = queue::has(&config.pending_file);
            let mut out = Outcome::success(
                "pending",
                if exists { "exists".to_string() } else { "none".to_string() },
            );
            out.staged = Some(config.pending_file.display().to_string());
            return Ok(out);
        }
        OpMode::Pop => {
            let shell = cli.shell.unwrap_or_else(Shell::detect);
            let cmd = queue::pop(&config.pending_file)?;
            let reason = cmd
                .as_deref()
                .and_then(|c| crate::risk::risk_reason(c, shell))
                .map(|s| s.to_string());
            let out = Outcome {
                ok: true,
                mode: "pop".into(),
                output: cmd,
                risky: Some(reason.is_some()),
                risk_reason: reason,
                ..Default::default()
            };
            return Ok(out);
        }
        OpMode::Terminal => {
            if let Some(id) = cli.show_command {
                let record = terminal::load(config).into_iter().find(|r| r.id == id);
                let text = match &record {
                    Some(r) => {
                        let output_text = |value: Option<&str>| match value {
                            None => "(none)".to_string(),
                            Some(s) if s.is_empty() => "(no captured output)".to_string(),
                            Some(s) => redact(s),
                        };
                        let stdout = output_text(r.stdout.as_deref());
                        let stderr = output_text(r.stderr.as_deref());
                        format!(
                            "#{} {}\ncommand: {}\nexit_code: {}\ncwd: {}\ninteractive: {}\nstarted_at: {}\n--- stdout ---\n{}\n--- stderr ---\n{}",
                            r.id,
                            redact(&r.command_name),
                            redact(&r.command),
                            r.exit_code,
                            redact(&r.cwd),
                            r.interactive,
                            r.started_at,
                            stdout,
                            stderr
                        )
                    }
                    None => format!("Command {id} not found."),
                };
                let out = Outcome {
                    ok: true,
                    mode: "terminal".into(),
                    output: Some(text),
                    records: record.map(|r| vec![r]),
                    ..Default::default()
                };
                return Ok(out);
            }
            let all = terminal::load(config);
            let limit = match cli.limit {
                Some(0) => all.len().min(1000),
                Some(n) => n.min(1000),
                None => config.terminal_context_commands.max(1),
            };
            let (shown, hidden) = terminal::select(&all, limit);
            let mut text = terminal::format_table(shown);
            if hidden > 0 {
                text.push_str(&format!(
                    "\n... ({hidden} more records; use --limit {})",
                    all.len()
                ));
            }
            let out = Outcome {
                ok: true,
                mode: "terminal".into(),
                output: Some(text),
                records: Some(shown.to_vec()),
                ..Default::default()
            };
            return Ok(out);
        }
        OpMode::TerminalRecord => {
            let raw = cli.input_text()?.unwrap_or_default();
            if raw.is_empty() {
                return Ok(Outcome::failure("terminal-record", "No terminal record provided".into()));
            }
            let record: CommandRecord = serde_json::from_str(&raw)
                .map_err(|e| anyhow::anyhow!("Invalid terminal record: {e}"))?;
            terminal::append(config, &record)?;
            return Ok(Outcome::success("terminal-record", String::new()));
        }
        _ => {}
    }

    let resolved = match config.validate() {
        Ok(r) => r,
        Err(e) => return Ok(Outcome::failure(mode.as_str(), e.to_string())),
    };
    let backend = search::backend_string(config);
    let context = crate::context::build(shell);
    let brief_ctx = brief::context(config);
    let provider_mode = match mode {
        OpMode::Answer => "answer",
        OpMode::Coach => "coach",
        OpMode::Explain => "explain",
        OpMode::Debrief => "debrief",
        _ => "command",
    };
    let system = prompt::system_prompt(config, &context, shell, provider_mode);
    let req = |user: String| QueryRequest {
        system: system.clone(),
        user,
        mode: provider_mode.to_string(),
        max_tokens: prompt::max_tokens(config, provider_mode),
        backend: if backend == "gemini" { "gemini" } else { "ddg" },
    };

    if mode == OpMode::Assistant {
        return assistant(cli, config, &resolved);
    }

    match mode {
        OpMode::Command => {
            let query = cli.query_text();
            if query.is_empty() {
                return Ok(Outcome::success(
                    "command",
                    "Type a request and press Ctrl-G, or use: bash-ai \"query\"".to_string(),
                ));
            }
            let mut user = query;
            if let Some(b) = brief_ctx {
                user.push_str("\n\n");
                user.push_str(&b);
            }
            let cmd = provider::query(config, &resolved, &req(user))?;
            let reason = crate::risk::risk_reason(&cmd, shell).map(|s| s.to_string());
            let mut out = Outcome {
                ok: true,
                mode: "command".into(),
                output: Some(cmd.clone()),
                risky: Some(reason.is_some()),
                risk_reason: reason,
                ..Default::default()
            };
            if cli.stage {
                queue::push(&config.pending_file, &cmd)?;
                out.staged = Some(config.pending_file.display().to_string());
            }
            Ok(out)
        }
        OpMode::Answer => {
            let query = cli.query_text();
            if query.is_empty() {
                return Ok(Outcome::success(
                    "answer",
                    "Type a question and press Ctrl-F to search the web".to_string(),
                ));
            }
            let mut search_query = query.clone();
            if is_short_followup(&query) {
                if let Some(last) = conversation::last_question(config) {
                    if last != query {
                        search_query = format!("{last} {query}");
                    }
                }
            }
            let mut user = query.clone();
            let mut web_results: Option<String> = None;
            if backend != "gemini" {
                if let Some(web) = search::web_search(config, &resolved, &search_query, &backend) {
                    let source = web
                        .lines()
                        .next()
                        .and_then(|line| line.split_once('('))
                        .and_then(|(_, rest)| rest.split_once(')'))
                        .map(|(name, _)| name.to_ascii_lowercase())
                        .unwrap_or_else(|| backend.to_string());
                    eprintln!("\nbash-ai: Web search: {source}");
                    web_results = Some(web);
                } else if backend != "off" {
                    eprintln!("\nbash-ai: Web search failed ({backend}); using local docs only");
                }
            }
            let followup = is_short_followup(&query);
            if web_results.is_none() || followup {
                if let Some(conv) = conversation::context(config) {
                    user.push_str("\n\n");
                    user.push_str(&conv);
                }
            }
            if let Some(b) = brief_ctx {
                user.push_str("\n\n");
                user.push_str(&b);
            }
            if let Some(web) = web_results {
                user.push_str("\n\n");
                user.push_str(&web);
            }
            let answer = provider::query(config, &resolved, &req(user))?;
            conversation::append(config, &query, &answer)?;
            Ok(Outcome::success("answer", answer))
        }
        OpMode::Coach => {
            let line = match cli.input_text()? {
                Some(s) if !s.is_empty() => s,
                _ => cli.query_text(),
            };
            if line.is_empty() {
                return Ok(Outcome::success(
                    "coach",
                    "Type a command and press Alt-o for coaching".to_string(),
                ));
            }
            let mut cache = DocsCache::default();
            local_docs_into(config, shell, &line, &mut cache);
            let mut q = "Explain this shell command in at most three short plain lines. State any risky effect. Do not use markdown.\n\nCommand: ".to_string();
            q.push_str(&line);
            if !cache.value.is_empty() {
                q.push_str("\n\n");
                q.push_str(&cache.value);
            }
            if let Some(b) = brief_ctx {
                q.push_str("\n\n");
                q.push_str(&b);
            }
            let raw = provider::query(config, &resolved, &req(q))?;
            let lines: Vec<&str> = raw.lines().take(3).collect();
            let text = lines
                .iter()
                .enumerate()
                .map(|(i, l)| format!("{}{l}", if i == 0 { "bash-ai: " } else { "        " }))
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::success("coach", text))
        }
        OpMode::Explain => {
            let line = match cli.input_text()? {
                Some(s) if !s.is_empty() => s,
                _ => cli.query_text(),
            };
            if line.is_empty() {
                return Ok(Outcome::success(
                    "explain",
                    "Type a command and press Alt-e to explain it".to_string(),
                ));
            }
            let level = config.teach_level();
            let mut cache = DocsCache::default();
            local_docs_into(config, shell, &line, &mut cache);
            let mut q = format!(
                "Explain this shell command at depth {level}. Depth 1 gives the exact command and a short note. Depth 2 breaks down flags and states one caveat. Depth 3 gives a full example and local man references.\n\nCommand: {line}"
            );
            if !cache.value.is_empty() {
                q.push_str("\n\n");
                q.push_str(&cache.value);
            }
            if let Some(b) = brief_ctx {
                q.push_str("\n\n");
                q.push_str(&b);
            }
            let text = provider::query(config, &resolved, &req(q))?;
            Ok(Outcome::success("explain", text))
        }
        OpMode::Debrief => {
            let last = cli.last_command.clone().unwrap_or_default();
            let status = cli.exit_code.unwrap_or(1);
            let extra_input = cli.input_text()?;
            let fallback = cli.query_text();
            let extra = extra_input
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(fallback.as_str());
            if last.is_empty() && extra.is_empty() {
                return Ok(Outcome::success(
                    "debrief",
                    "Pass --last-command, --exit-code, or --input to run a debrief".to_string(),
                ));
            }
            let summary = format!(
                "Command: {}\nExit status: {status}\nDuration: 0s",
                redact(&last)
            );
            let mut q = "You diagnose a failed shell command. Write a short cause, then one line starting with FIX: that contains a corrected command. Write FIX: none when no safe fix exists. Never claim to have run a command. Do not use markdown.\n\n".to_string();
            q.push_str(&summary);
            if !extra.is_empty() {
                let mut e = redact(extra);
                if e.len() > config.observe_output_max {
                    e.truncate(config.observe_output_max);
                }
                q.push_str(&format!("\nError output or notes from developer: {e}"));
            }
            let mut cache = DocsCache::default();
            local_docs_into(config, shell, &last, &mut cache);
            if !cache.value.is_empty() {
                q.push_str("\n\n");
                q.push_str(&cache.value);
            }
            if let Some(b) = brief_ctx {
                q.push_str("\n\n");
                q.push_str(&b);
            }
            let raw = provider::query(config, &resolved, &req(q))?;
            let fix_re = Regex::new(r"(?m)^FIX:\s*(.+?)\s*$").unwrap();
            let fix = fix_re
                .captures(&raw)
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().to_string())
                .filter(|s| s != "none");
            let body = raw
                .lines()
                .filter(|l| !l.starts_with("FIX:"))
                .collect::<Vec<_>>()
                .join("\n")
                .trim()
                .to_string();
            let mut out = Outcome {
                ok: true,
                mode: "debrief".into(),
                output: Some(body),
                fix: fix.clone(),
                ..Default::default()
            };
            if let Some(f) = &fix {
                if cli.stage {
                    queue::push(&config.pending_file, f)?;
                    out.staged = Some(config.pending_file.display().to_string());
                }
            }
            Ok(out)
        }
        _ => Ok(Outcome::success("status", config.status_text(None))),
    }
}

/// True when a short query depends on the previous question for context.
fn is_short_followup(query: &str) -> bool {
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() || words.len() > 5 {
        return false;
    }
    let first = words[0]
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_ascii_lowercase();
    let lower = query.to_ascii_lowercase();
    if lower.starts_with("what about ") || lower.starts_with("how about ") {
        return true;
    }
    if words.len() > 2
        && matches!(
            first.as_str(),
            "what"
                | "who"
                | "when"
                | "where"
                | "why"
                | "how"
                | "which"
                | "is"
                | "are"
                | "does"
                | "do"
                | "can"
                | "should"
                | "tell"
                | "explain"
                | "show"
                | "find"
                | "list"
        )
    {
        return false;
    }
    true
}

const MAX_TOOL_TURNS: usize = 20;

fn tool_spec(name: &str, description: &str, parameters: serde_json::Value) -> ToolSpec {
    ToolSpec {
        name: name.to_string(),
        description: description.to_string(),
        parameters,
    }
}

/// The six read-only tools exposed in assistant mode.
pub fn assistant_tools(config: &Config) -> Vec<ToolSpec> {
    let mut specs = vec![
        tool_spec(
            "get_command",
            "Full details of one recorded terminal command: command, stdout, stderr, exit code, cwd, and interactive.",
            json!({"type": "object", "properties": {"id": {"type": "integer", "description": "Command id from list_commands"}}, "required": ["id"]}),
        ),
        tool_spec(
            "list_commands",
            "Recent command names, ids, and exit codes from the terminal log.",
            json!({"type": "object", "properties": {"limit": {"type": "integer", "description": "Maximum number of recent commands (default 8)"}}}),
        ),
        tool_spec(
            "git_details",
            "Full git state: branch, status, changed files, diff stat, recent log, and remotes.",
            json!({"type": "object", "properties": {}}),
        ),
        tool_spec(
            "list_files",
            "Directory entries, capped at 100.",
            json!({"type": "object", "properties": {"dir": {"type": "string", "description": "Directory path (default '.')"}}}),
        ),
        tool_spec(
            "read_file",
            "File text, capped at BASH_AI_LOCAL_DOCS bytes.",
            json!({"type": "object", "properties": {"path": {"type": "string", "description": "File path to read"}}, "required": ["path"]}),
        ),
    ];
    if search::backend_string(config) != "off" {
        specs.push(tool_spec(
            "web_search",
            "Search the web for documentation or error messages. Use local tools first.",
            json!({"type": "object", "properties": {"query": {"type": "string", "description": "Search query"}}, "required": ["query"]}),
        ));
    }
    specs
}

fn arg_str(args: &serde_json::Value, key: &str) -> String {
    match args.get(key) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(v) if v.is_number() => v.to_string(),
        _ => String::new(),
    }
}

fn arg_usize(args: &serde_json::Value, key: &str, default: usize, max: usize) -> usize {
    match args.get(key) {
        Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(default as u64) as usize,
        Some(serde_json::Value::String(s)) => s.parse::<usize>().unwrap_or(default),
        _ => default,
    }
    .clamp(1, max)
}

/// Run one read-only tool and return its text content for the provider.
pub fn dispatch_tool(
    config: &Config,
    resolved: &ResolvedProvider,
    call: &ToolCall,
) -> String {
    let out = match call.name.as_str() {
        "get_command" => {
            let id = arg_usize(&call.arguments, "id", 0, u64::MAX as usize) as u64;
            match terminal::load(config).into_iter().find(|r| r.id == id) {
                Some(r) => {
                    let stdout = r.stdout.unwrap_or_else(|| "(none)".to_string());
                    let stderr = r.stderr.unwrap_or_else(|| "(none)".to_string());
                    format!(
                        "#{} command: {}\nexit_code: {}\ncwd: {}\ninteractive: {}\nstarted_at: {}\nstdout:\n{}\nstderr:\n{}",
                        r.id, r.command, r.exit_code, r.cwd, r.interactive, r.started_at, stdout, stderr
                    )
                }
                None => format!("Command {id} not found."),
            }
        }
        "list_commands" => {
            let limit = arg_usize(&call.arguments, "limit", config.terminal_context_commands, 50);
            let records = terminal::load(config);
            if records.is_empty() {
                "No terminal commands recorded.".to_string()
            } else {
                let recent = &records[records.len().saturating_sub(limit)..];
                recent
                    .iter()
                    .map(|r| format!(
                        "#{} {} | exit={} | cwd={} | {}",
                        r.id,
                        r.command_name,
                        r.exit_code,
                        r.cwd,
                        terminal::truncate_bytes(&r.command, 300)
                    ))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        }
        "git_details" => crate::context::git_details()
            .unwrap_or_else(|| "Not inside a git work tree.".to_string()),
        "list_files" => {
            let dir = arg_str(&call.arguments, "dir");
            let dir = if dir.is_empty() { "." } else { &dir };
            let mut entries: Vec<String> = std::fs::read_dir(dir)
                .map(|rd| {
                    rd.filter_map(|e| e.ok())
                        .map(|e| {
                            let name = e.file_name().to_string_lossy().into_owned();
                            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                                format!("{name}/")
                            } else {
                                name
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            entries.sort();
            entries.truncate(100);
            format!("{} entries in {dir}:\n{}", entries.len(), entries.join("\n"))
        }
        "read_file" => {
            let path = arg_str(&call.arguments, "path");
            if path.is_empty() {
                "Missing path.".to_string()
            } else {
                match std::fs::File::open(&path) {
                    Ok(mut f) => {
                        use std::io::Read;
                        let cap = config.local_docs_max;
                        let mut buf = Vec::new();
                        let _ = f.by_ref().take(cap as u64 + 1).read_to_end(&mut buf);
                        let text = String::from_utf8_lossy(&buf);
                        let text = terminal::truncate_bytes(&text, cap);
                        if text.is_empty() { "(empty file)".to_string() } else { text }
                    }
                    Err(e) => format!("Unable to read {path}: {e}"),
                }
            }
        }
        "web_search" => {
            let query = arg_str(&call.arguments, "query");
            if query.is_empty() {
                "Missing query.".to_string()
            } else {
                let backend = search::backend_string(config);
                search::web_search_with(config, resolved, &query, &backend, config.assistant_max_seconds)
                    .unwrap_or_else(|| "No web results.".to_string())
            }
        }
        other => format!("Unknown tool: {other}"),
    };
    redact(&terminal::truncate_bytes(&out, config.terminal_output_max.saturating_mul(4).max(4096)))
}

/// Extract the last fenced shell block or `COMMAND:` line from an assistant answer.
pub fn extract_suggested_command(answer: &str) -> Option<String> {
    static FENCE: OnceLock<Regex> = OnceLock::new();
    static COMMAND_LINE: OnceLock<Regex> = OnceLock::new();
    let fence = FENCE.get_or_init(|| Regex::new(r"(?s)```([^\n]*)\n(.*?)```").unwrap());
    let command_line = COMMAND_LINE.get_or_init(|| Regex::new(r"(?im)^\s*COMMAND:\s*(.+?)\s*$").unwrap());

    let clean = |raw: &str| -> Option<String> {
        for line in raw.lines() {
            let s = line.trim().trim_start_matches("$ ").trim();
            if s.is_empty() || s.starts_with('#') {
                continue;
            }
            let s = s.trim_matches('`').trim();
            if !s.is_empty() {
                return Some(s.to_string());
            }
        }
        None
    };

    for caps in fence.captures_iter(answer).collect::<Vec<_>>().into_iter().rev() {
        let lang = caps.get(1).map(|m| m.as_str().trim().to_ascii_lowercase()).unwrap_or_default();
        let shell_lang = matches!(
            lang.as_str(),
            "" | "bash" | "sh" | "shell" | "zsh" | "nu" | "nushell" | "console" | "terminal"
        );
        if shell_lang {
            if let Some(cmd) = clean(caps.get(2).map(|m| m.as_str()).unwrap_or("")) {
                return Some(cmd);
            }
        }
    }
    for caps in command_line.captures_iter(answer).collect::<Vec<_>>().into_iter().rev() {
        if let Some(cmd) = clean(caps.get(1).map(|m| m.as_str()).unwrap_or("")) {
            return Some(cmd);
        }
    }
    None
}

/// Assistant mode: a bounded, read-only tool loop with no conversation history between calls.
fn assistant(cli: &Cli, config: &Config, resolved: &ResolvedProvider) -> Result<Outcome> {
    let shell = cli.shell.unwrap_or_else(Shell::detect);
    let query = match cli.input_text()? {
        Some(s) if !s.is_empty() => s,
        _ => cli.query_text(),
    };
    if query.is_empty() {
        return Ok(Outcome::success(
            "assistant",
            "Type a request and press Ctrl-K to get help".to_string(),
        ));
    }

    let mut ctx = crate::context::build_assistant(shell);
    if let Some(term_ctx) = terminal::context(config) {
        ctx.push_str("\n\n");
        ctx.push_str(&term_ctx);
    }
    let system = prompt::assistant_prompt(config, &ctx, shell);
    let tools = assistant_tools(config);
    let backend = if search::backend_string(config) == "gemini" { "gemini" } else { "ddg" };
    let deadline = Instant::now() + Duration::from_secs(config.assistant_max_seconds.max(1));
    let mut history = vec![ToolMessage::User(query)];
    let mut last_text = String::new();
    let mut timed_out = false;
    let mut final_answer: Option<String> = None;

    for _ in 0..MAX_TOOL_TURNS {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            timed_out = true;
            break;
        }
        let req = ToolQuery {
            system: system.clone(),
            messages: history.clone(),
            tools: tools.clone(),
            max_tokens: prompt::max_tokens(config, "assistant"),
            max_seconds: remaining.as_secs().max(1),
            backend,
        };
        let turn: AssistantTurn = match provider::tool_query(config, resolved, &req) {
            Ok(t) => t,
            Err(e) => {
                if last_text.is_empty() {
                    return Ok(Outcome::failure("assistant", e.to_string()));
                }
                timed_out = true;
                break;
            }
        };
        last_text = turn.text.clone();
        if turn.tool_calls.is_empty() {
            final_answer = Some(turn.text);
            break;
        }
        history.push(ToolMessage::Assistant {
            text: turn.text,
            tool_calls: turn.tool_calls.clone(),
        });
        for call in &turn.tool_calls {
            if Instant::now() >= deadline {
                timed_out = true;
                break;
            }
            let content = dispatch_tool(config, resolved, call);
            history.push(ToolMessage::Tool(ToolResult {
                call_id: call.id.clone(),
                name: call.name.clone(),
                content,
            }));
        }
        if timed_out {
            break;
        }
    }

    let answer = final_answer.unwrap_or(last_text);
    let suggested = extract_suggested_command(&answer);
    let warning = if timed_out {
        Some(format!(
            "bash-ai: assistant stopped after {}s; nothing staged",
            config.assistant_max_seconds
        ))
    } else if suggested.is_none() {
        Some("bash-ai: no suggested command found; nothing staged".to_string())
    } else {
        None
    };

    let mut outcome = Outcome {
        ok: true,
        mode: "assistant".into(),
        output: Some(answer.clone()),
        rendered: Some(render::render_markdown_string(config, &answer)),
        warning,
        ..Default::default()
    };
    if let Some(cmd) = suggested {
        let reason = crate::risk::risk_reason(&cmd, shell).map(|s| s.to_string());
        outcome.risky = Some(reason.is_some());
        outcome.risk_reason = reason;
        if !timed_out && cli.stage {
            queue::push(&config.pending_file, &cmd)?;
            outcome.staged = Some(config.pending_file.display().to_string());
        }
    }
    Ok(outcome)
}

pub fn print_outcome(cli: &Cli, config: &Config, outcome: &Outcome) -> std::io::Result<()> {
    use std::io::Write;
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    if cli.format == Format::Json {
        writeln!(out, "{}", serde_json::to_string(outcome).unwrap_or_else(|_| "{\"ok\":false}".into()))?;
        return Ok(());
    }
    match outcome.mode.as_str() {
        "command" => {
            if cli.stage {
                writeln!(out, "Command ready. Press Ctrl-G to insert:")?;
            }
            if let Some(text) = &outcome.output {
                writeln!(out, "{text}")?;
            }
        }
        "answer" => {
            writeln!(out)?;
            writeln!(out, "-------------------------------")?;
            if let Some(text) = &outcome.output {
                render::render_markdown(config, text);
            }
            writeln!(out)?;
            writeln!(out, "-------------------------------")?;
            writeln!(out)?;
        }
        "assistant" => {
            writeln!(out)?;
            writeln!(out, "-------------------------------")?;
            if let Some(text) = &outcome.rendered {
                print!("{text}");
                if !text.ends_with('\n') {
                    writeln!(out)?;
                }
            } else if let Some(text) = &outcome.output {
                render::render_markdown(config, text);
            }
            if let Some(warning) = &outcome.warning {
                writeln!(out, "{warning}")?;
            }
            writeln!(out, "-------------------------------")?;
            writeln!(out)?;
        }
        "explain" => {
            writeln!(out, "-------------------------------")?;
            if let Some(text) = &outcome.output {
                writeln!(out, "{text}")?;
            }
            writeln!(out, "-------------------------------")?;
        }
        "debrief" => {
            if let Some(body) = &outcome.output {
                if !body.is_empty() {
                    writeln!(out, "bash-ai: {body}")?;
                }
            }
            if outcome.staged.is_some() {
                writeln!(out, "bash-ai: fix staged - press Ctrl-G on an empty line to insert")?;
            }
        }
        _ => {
            if let Some(text) = &outcome.output {
                writeln!(out, "{text}")?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn test_config(tag: &str) -> Config {
        let mut config = Config::load();
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!("bash-ai-mode-{}-{}-{}", tag, std::process::id(), id));
        config.terminal_log = base.with_extension("jsonl");
        config.pending_file = base.with_extension("pending");
        config.brief_file = base.with_extension("brief.md");
        config.conversation_file = base.with_extension("conv.log");
        let _ = std::fs::remove_file(&config.terminal_log);
        let _ = std::fs::remove_file(&config.pending_file);
        config
    }

    #[test]
    fn detects_short_followups() {
        assert!(is_short_followup("why?"));
        assert!(is_short_followup("and then?"));
        assert!(is_short_followup("what about zsh"));
        assert!(!is_short_followup("who is inxeoz"));
        assert!(!is_short_followup("what is the latest nushell version"));
        assert!(!is_short_followup("how do I install nushell"));
    }

    #[test]
    fn extracts_last_shell_fence_or_command_line() {
        let answer = "First:\n```python\nprint(1)\n```\nThen:\n```bash\necho first\n```\nFinally:\n```sh\necho last\n```";
        assert_eq!(extract_suggested_command(answer).as_deref(), Some("echo last"));
        assert_eq!(
            extract_suggested_command("Use this:\nCOMMAND: git status --short").as_deref(),
            Some("git status --short")
        );
        assert_eq!(extract_suggested_command("No command here."), None);
    }

    #[test]
    fn dispatches_local_tools_and_redacts() {
        let mut config = test_config("tools");
        config.terminal_output_max = 2048;
        terminal::append(
            &config,
            &CommandRecord {
                id: 0,
                command: "echo GROQ_API_KEY=gsk_secret123456".into(),
                command_name: "echo".into(),
                exit_code: 0,
                cwd: "/tmp".into(),
                stdout: Some("Bearer abc.def-123".into()),
                stderr: None,
                interactive: false,
                started_at: "2026-12-23T10:00:00Z".into(),
            },
        )
        .unwrap();
        let resolved = config.validate().unwrap_or_else(|_| {
            // Tests run without an API key; tool dispatch only needs provider metadata.
            crate::registry::ResolvedProvider::resolve("ollama", &config).unwrap()
        });

        let get = dispatch_tool(
            &config,
            &resolved,
            &ToolCall {
                id: "1".into(),
                name: "get_command".into(),
                arguments: json!({"id": 1}),
            },
        );
        assert!(get.contains("echo GROQ_API_KEY=***REDACTED***"));
        assert!(get.contains("Bearer ***REDACTED***"));
        assert!(get.contains("exit_code: 0"));

        let list = dispatch_tool(
            &config,
            &resolved,
            &ToolCall { id: "2".into(), name: "list_commands".into(), arguments: json!({"limit": 5}) },
        );
        assert!(list.contains("#1 echo"));

        let dir = std::env::temp_dir();
        let file = config.terminal_log.clone();
        let listed = dispatch_tool(
            &config,
            &resolved,
            &ToolCall { id: "3".into(), name: "list_files".into(), arguments: json!({"dir": dir.to_string_lossy()}) },
        );
        assert!(listed.contains("entries in"));

        let read = dispatch_tool(
            &config,
            &resolved,
            &ToolCall { id: "4".into(), name: "read_file".into(), arguments: json!({"path": file.to_string_lossy()}) },
        );
        assert!(read.contains("GROQ_API_KEY=***REDACTED***"));

        let git = dispatch_tool(
            &config,
            &resolved,
            &ToolCall { id: "5".into(), name: "git_details".into(), arguments: json!({}) },
        );
        assert!(git.contains("Git branch:"));

        let unknown = dispatch_tool(
            &config,
            &resolved,
            &ToolCall { id: "6".into(), name: "delete_file".into(), arguments: json!({}) },
        );
        assert!(unknown.contains("Unknown tool"));

        let _ = std::fs::remove_file(&config.terminal_log);
    }

    #[test]
    fn web_search_tool_disabled_by_config() {
        let mut config = test_config("tools-off");
        config.search_backend = "off".into();
        let specs = assistant_tools(&config);
        let names: Vec<&str> = specs.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names.len(), 5);
        assert!(!names.contains(&"web_search"));
        config.search_backend = "ddg".into();
        let specs = assistant_tools(&config);
        let names: Vec<&str> = specs.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names.len(), 6);
        assert!(names.contains(&"web_search"));
    }
}
