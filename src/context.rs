use crate::cli::Shell;
use std::process::Command;

pub fn build(shell: Shell) -> String {
    let mut ctx = directory_context();
    ctx.push_str(&format!("\nProject type: {}", project_type()));
    if let Some(git) = git_context() {
        ctx.push_str(&format!("\n{git}"));
    }
    ctx.push_str(&format!("\nOS: {}", std::env::consts::OS));
    ctx.push_str(&format!("\nShell: {}", shell.label()));
    ctx
}

fn directory_context() -> String {
    let cwd = std::env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| ".".to_string());
    let mut out = format!("Current directory: {cwd}");
    let entries: Vec<String> = std::fs::read_dir(".")
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    if entries.len() <= 20 {
        let files = entries.iter().take(10).cloned().collect::<Vec<_>>().join(", ");
        if !files.is_empty() {
            out.push_str(&format!("\nFiles: {files}"));
            if entries.len() > 10 {
                out.push_str(&format!(" ... and {} more", entries.len() - 10));
            }
        }
    } else {
        out.push_str(&format!("\nFiles: {} files in directory", entries.len()));
    }
    out
}

pub fn project_type() -> &'static str {
    let files = [
        ("package.json", "node"),
        ("Cargo.toml", "rust"),
        ("requirements.txt", "python"),
        ("setup.py", "python"),
        ("pyproject.toml", "python"),
        ("Gemfile", "ruby"),
        ("go.mod", "go"),
        ("composer.json", "php"),
        ("pom.xml", "java"),
        ("build.gradle", "java"),
        ("docker-compose.yml", "docker"),
        ("Dockerfile", "docker"),
    ];
    for (file, kind) in files {
        if std::path::Path::new(file).exists() {
            return kind;
        }
    }
    "unknown"
}

fn git_context() -> Option<String> {
    let inside = Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .ok()?;
    if !inside.status.success() {
        return None;
    }
    let branch = Command::new("git")
        .args(["branch", "--show-current"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let status_out = Command::new("git")
        .args(["status", "--porcelain"])
        .output()
        .ok()?;
    let state = if status_out.stdout.is_empty() { "clean" } else { "dirty" };
    Some(format!("Git: branch={branch}, status={state}"))
}

fn git_output(args: &[&str]) -> String {
    Command::new("git")
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// Full git state for the assistant: branch, status, changed files, diff stat, log, and remotes.
pub fn git_details() -> Option<String> {
    let inside = Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .ok()?;
    if !inside.status.success() {
        return None;
    }
    let branch = git_output(&["branch", "--show-current"]);
    let status = git_output(&["status", "--porcelain"]);
    let changed: Vec<&str> = status
        .lines()
        .filter_map(|line| line.get(3..).map(str::trim))
        .filter(|s| !s.is_empty())
        .collect();
    let diff = git_output(&["diff", "--stat"]);
    let log = git_output(&["log", "-5", "--oneline"]);
    let remotes = git_output(&["remote", "-v"]);

    let mut out = format!("Git branch: {branch}\nGit status (porcelain):\n{status}");
    out.push_str(&format!("\nChanged files: {}", changed.join(", ")));
    if !diff.is_empty() {
        out.push_str(&format!("\nGit diff --stat:\n{diff}"));
    }
    if !log.is_empty() {
        out.push_str(&format!("\nRecent git log:\n{log}"));
    }
    if !remotes.is_empty() {
        out.push_str(&format!("\nGit remotes:\n{remotes}"));
    }
    Some(crate::terminal::truncate_bytes(&out, 8192))
}

/// Bounded `ls -la` listing for the assistant context.
pub fn ls_la_output() -> String {
    let text = Command::new("ls")
        .arg("-la")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| format!("ls -la:\n{}", String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default();
    crate::terminal::truncate_bytes(&text, 4096)
}

/// Context used by assistant mode: base context, full git details, and `ls -la`.
pub fn build_assistant(shell: Shell) -> String {
    let mut ctx = build(shell);
    if let Some(git) = git_details() {
        ctx.push_str("\n\n");
        ctx.push_str(&git);
    }
    let listing = ls_la_output();
    if !listing.is_empty() {
        ctx.push_str("\n\n");
        ctx.push_str(&listing);
    }
    ctx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_this_rust_project() {
        assert_eq!(project_type(), "rust");
    }

    #[test]
    fn git_details_and_assistant_context() {
        let git = git_details().expect("this repo is a git work tree");
        assert!(git.contains("Git branch:"));
        assert!(git.contains("Git status (porcelain):"));
        assert!(git.contains("Changed files:"));
        assert!(git.contains("Recent git log:"));
        let ctx = build_assistant(Shell::Bash);
        assert!(ctx.contains("ls -la:"));
        assert!(ctx.contains("Shell: bash"));
    }
}
