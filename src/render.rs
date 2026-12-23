use crate::config::Config;
use std::io::Write;
use std::process::{Command, Stdio};

fn find_in_path(prog: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join(prog))
        .find(|p| p.is_file())
}

pub fn theme(config: &Config) -> &'static str {
    match config.markdown_theme.as_str() {
        "light" | "dark" => return if config.markdown_theme == "light" { "light" } else { "dark" },
        _ => {}
    }
    let home = dirs::home_dir().unwrap_or_default();
    let theme_dir = home.join(".config/omarchy/current/theme");
    if theme_dir.join("light.mode").exists() {
        return "light";
    }
    if theme_dir.is_dir() {
        return "dark";
    }
    if let Ok(out) = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
    {
        let s = String::from_utf8_lossy(&out.stdout);
        if s.contains("prefer-light") {
            return "light";
        }
    }
    "dark"
}

pub fn render_markdown(config: &Config, text: &str) {
    let renderer = config.markdown_renderer.as_str();
    let cmd = if renderer == "auto" {
        ["glow", "mdcat", "bat"]
            .iter()
            .find_map(|c| find_in_path(c))
    } else if renderer != "off" && !renderer.is_empty() {
        find_in_path(renderer)
    } else {
        None
    };
    let Some(bin) = cmd else {
        print!("{text}");
        return;
    };
    let name = bin.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let child = match name {
        "glow" => Command::new(&bin)
            .args(["-s", theme(config), "-"])
            .stdin(Stdio::piped())
            .spawn(),
        "mdcat" => Command::new(&bin).stdin(Stdio::piped()).spawn(),
        "bat" => Command::new(&bin)
            .args(["--language=markdown", "--style=plain"])
            .stdin(Stdio::piped())
            .spawn(),
        _ => Command::new(&bin).stdin(Stdio::piped()).spawn(),
    };
    if let Ok(mut child) = child {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(format!("{text}\n").as_bytes());
        }
        if child.wait().is_err() {
            print!("{text}");
        }
    } else {
        print!("{text}");
    }
}
