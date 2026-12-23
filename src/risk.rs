use crate::cli::Shell;
use regex::Regex;
use std::sync::OnceLock;

struct Rule {
    pattern: &'static str,
    reason: &'static str,
}

const RULES: &[Rule] = &[
    Rule { pattern: r"rm[[:space:]]+[^;|&]*-.*r.*f[^;|&]*[[:space:]]+/(\*)?([[:space:]]|;|\||&|$)", reason: "recursive delete of root" },
    Rule { pattern: r"rm[[:space:]]+[^;|&]*-.*r.*f[^;|&]*[[:space:]]+~([/][*]?)?([[:space:]]|;|\||&|$)", reason: "recursive delete of home" },
    Rule { pattern: r"mkfs\.", reason: "filesystem format" },
    Rule { pattern: r"dd[[:space:]].*of=/dev/(sda|nvme|mmc)", reason: "direct disk write" },
    Rule { pattern: r":\(\)\{:\|:\&\};:", reason: "fork bomb" },
    Rule { pattern: r"(^|[;|&[:space:]])shutdown([[:space:]]|;|\||&|$)", reason: "shutdown" },
    Rule { pattern: r"(^|[;|&[:space:]])reboot([[:space:]]|;|\||&|$)", reason: "reboot" },
    Rule { pattern: r"(^|[;|&[:space:]])halt([[:space:]]|;|\||&|$)", reason: "halt" },
    Rule { pattern: r"(^|[;|&[:space:]])poweroff([[:space:]]|;|\||&|$)", reason: "poweroff" },
    Rule { pattern: r"init[[:space:]]+(0|6)([[:space:]]|;|\||&|$)", reason: "runlevel change" },
    Rule { pattern: r"git[[:space:]]+push.*--force", reason: "forced git push" },
    Rule { pattern: r"git[[:space:]]+reset[[:space:]]+--hard", reason: "hard git reset" },
    Rule { pattern: r"chmod[[:space:]]+.*-R.*777.*[[:space:]]+/[[:space:]]*$", reason: "world-writable recursive chmod on root" },
    Rule { pattern: r"chmod[[:space:]]+.*777.*[[:space:]]+/[[:space:]]*($|;)", reason: "world-writable chmod on root" },
    Rule { pattern: r"chmod.*-R.*777", reason: "recursive world-writable chmod" },
    Rule { pattern: r"chown[[:space:]]+.*-R", reason: "recursive chown" },
];

fn compiled() -> &'static [Regex] {
    static RES: OnceLock<Vec<Regex>> = OnceLock::new();
    RES.get_or_init(|| RULES.iter().map(|r| Regex::new(r.pattern).unwrap()).collect())
}

/// Returns a short reason when the command is risky.
pub fn risk_reason(cmd: &str, shell: Shell) -> Option<&'static str> {
    for (rule, re) in RULES.iter().zip(compiled().iter()) {
        if re.is_match(cmd) {
            return Some(rule.reason);
        }
    }
    if shell == Shell::Nushell {
        let lower = cmd.to_ascii_lowercase();
        if lower.contains("rm -r") && (lower.contains("/") || lower.contains("~")) {
            return Some("recursive delete");
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_dangerous_commands() {
        assert!(risk_reason("rm -rf /", Shell::Bash).is_some());
        assert!(risk_reason("mkfs.ext4 /dev/sda1", Shell::Bash).is_some());
        assert!(risk_reason("git push --force", Shell::Bash).is_some());
        assert!(risk_reason("find . -name '*.txt'", Shell::Bash).is_none());
    }
}
