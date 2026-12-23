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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_this_rust_project() {
        assert_eq!(project_type(), "rust");
    }
}
