use crate::brief;
use crate::cli::{Cli, Format, Mode as OpMode, Shell};
use crate::config::Config;
use crate::conversation;
use crate::localdocs::{local_docs_into, DocsCache};
use crate::output::Outcome;
use crate::prompt;
use crate::provider::{self, QueryRequest};
use crate::queue;
use crate::redact::redact;
use crate::render;
use crate::search;
use anyhow::Result;
use regex::Regex;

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
            let mut out = Outcome::success("pop", String::new());
            out.output = queue::pop(&config.pending_file)?;
            return Ok(out);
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
            if let Some(last) = conversation::last_question(config) {
                if last != query {
                    search_query = format!("{last} {query}");
                }
            }
            let mut user = query.clone();
            if backend != "gemini" {
                if let Some(web) = search::web_search(config, &resolved, &search_query, &backend) {
                    user.push_str("\n\n");
                    user.push_str(&web);
                }
            }
            if let Some(conv) = conversation::context(config) {
                user.push_str("\n\n");
                user.push_str(&conv);
            }
            if let Some(b) = brief_ctx {
                user.push_str("\n\n");
                user.push_str(&b);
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
            local_docs_into(config, &line, &mut cache);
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
            local_docs_into(config, &line, &mut cache);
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
            local_docs_into(config, &last, &mut cache);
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
