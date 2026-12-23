use std::path::{Path, PathBuf};

pub fn push(path: &Path, cmd: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp: PathBuf = PathBuf::from(format!("{}.tmp.{}.{}", path.display(), std::process::id(), stamp));
    std::fs::write(&tmp, format!("{cmd}\n"))?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn pop(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(s) if !s.is_empty() => {
            std::fs::remove_file(path)?;
            Ok(Some(s.trim_end_matches('\n').to_string()))
        }
        _ => Ok(None),
    }
}

pub fn has(path: &Path) -> bool {
    std::fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false)
}
