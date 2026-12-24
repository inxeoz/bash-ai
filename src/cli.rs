use clap::{Parser, ValueEnum};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Mode {
    Command,
    Answer,
    Coach,
    Explain,
    Debrief,
    Status,
    Version,
    Help,
    Note,
    Brief,
    Forget,
    Reset,
    Depth,
    Pending,
    Pop,
    Assistant,
    Terminal,
    TerminalRecord,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Command => "command",
            Mode::Answer => "answer",
            Mode::Coach => "coach",
            Mode::Explain => "explain",
            Mode::Debrief => "debrief",
            Mode::Status => "status",
            Mode::Version => "version",
            Mode::Help => "help",
            Mode::Note => "note",
            Mode::Brief => "brief",
            Mode::Forget => "forget",
            Mode::Reset => "reset",
            Mode::Depth => "depth",
            Mode::Pending => "pending",
            Mode::Pop => "pop",
            Mode::Assistant => "assistant",
            Mode::Terminal => "terminal",
            Mode::TerminalRecord => "terminal-record",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        match word {
            "command" | "generate" => Some(Mode::Command),
            "answer" | "teach" => Some(Mode::Answer),
            "coach" => Some(Mode::Coach),
            "explain" => Some(Mode::Explain),
            "debrief" => Some(Mode::Debrief),
            "status" => Some(Mode::Status),
            "version" => Some(Mode::Version),
            "help" => Some(Mode::Help),
            "note" => Some(Mode::Note),
            "brief" => Some(Mode::Brief),
            "forget" => Some(Mode::Forget),
            "reset" => Some(Mode::Reset),
            "depth" => Some(Mode::Depth),
            "pending" | "staged" => Some(Mode::Pending),
            "pop" => Some(Mode::Pop),
            "assistant" => Some(Mode::Assistant),
            "terminal" => Some(Mode::Terminal),
            "terminal-record" => Some(Mode::TerminalRecord),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Shell {
    Bash,
    Zsh,
    Nushell,
    Fish,
    Powershell,
    Sh,
}

impl Shell {
    pub fn detect() -> Self {
        if std::env::var_os("ZSH_VERSION").is_some() {
            return Shell::Zsh;
        }
        if std::env::var_os("NU_VERSION").is_some()
            || std::env::var_os("NUSHELL_SHELLS").is_some()
        {
            return Shell::Nushell;
        }
        if std::env::var_os("BASH_VERSION").is_some() {
            return Shell::Bash;
        }
        if std::env::var_os("FISH_VERSION").is_some() {
            return Shell::Fish;
        }
        if std::env::var_os("PSModulePath").is_some() {
            return Shell::Powershell;
        }
        let path = std::env::var("SHELL").unwrap_or_default();
        let name = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
        match name.as_str() {
            "zsh" => Shell::Zsh,
            "nu" | "nushell" => Shell::Nushell,
            "fish" => Shell::Fish,
            "pwsh" | "powershell" => Shell::Powershell,
            "sh" | "dash" | "ash" => Shell::Sh,
            _ => Shell::Bash,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Shell::Bash => "bash",
            Shell::Zsh => "zsh",
            Shell::Nushell => "nushell",
            Shell::Fish => "fish",
            Shell::Powershell => "powershell",
            Shell::Sh => "sh",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Text,
    Json,
}

#[derive(Parser, Debug)]
#[command(
    name = "bash-ai",
    about = "Turn natural language into a staged shell command and teach the developer. Never runs commands.",
    disable_version_flag = true
)]
pub struct Cli {
    /// Operation to perform
    #[arg(short = 'm', long = "mode")]
    pub mode: Option<Mode>,

    /// Target shell for generated syntax
    #[arg(long)]
    pub shell: Option<Shell>,

    /// Output format
    #[arg(long, default_value = "text")]
    pub format: Format,

    /// Current prompt line or command text (use '-' to read stdin)
    #[arg(short = 'i', long = "input")]
    pub input: Option<String>,

    /// Last executed command for debrief
    #[arg(long)]
    pub last_command: Option<String>,

    /// Exit status of the last command
    #[arg(long)]
    pub exit_code: Option<i32>,

    /// Teach depth: 1, 2, or 3
    #[arg(long)]
    pub depth: Option<u8>,

    /// Atomically stage the result in the pending file
    #[arg(long)]
    pub stage: bool,

    /// Override the pending file path
    #[arg(long)]
    pub pending_file: Option<PathBuf>,

    /// Print the terminal log as a table
    #[arg(long, alias = "show-current-terminal-structre")]
    pub show_current_terminal_structure: bool,

    /// Maximum number of terminal records to show (0 shows all)
    #[arg(long)]
    pub limit: Option<usize>,

    /// Print full details and captured output of one terminal record by id
    #[arg(long, value_name = "ID")]
    pub show_command: Option<u64>,

    /// Disable web search for this call
    #[arg(long)]
    pub no_search: bool,

    /// Show version
    #[arg(short = 'v', long = "version")]
    pub version: bool,

    /// Show configuration status
    #[arg(long)]
    pub status: bool,

    /// Natural language query or subcommand arguments
    pub query: Vec<String>,
}

impl Cli {
    /// Parse argv and support drop-in aliases plus bash-style mode shortcuts.
    pub fn parse_argv() -> Result<Self, clap::Error> {
        let raw: Vec<String> = std::env::args().collect();
        let alias_mode = raw
            .first()
            .and_then(|p| p.rsplit('/').next())
            .and_then(|name| match name {
                "bash-ai-answer" => Some(Mode::Answer),
                "bash-ai-reset" => Some(Mode::Reset),
                _ => None,
            });
        let mut cli = Self::parse_from(raw);
        if cli.mode.is_none() {
            if let Some(m) = alias_mode {
                cli.mode = Some(m);
            } else if let Some(first) = cli.query.first() {
                if let Some(m) = Mode::from_word(first) {
                    cli.mode = Some(m);
                    cli.query.remove(0);
                }
            }
        }
        Ok(cli)
    }

    pub fn effective_mode(&self) -> Mode {
        if self.version {
            return Mode::Version;
        }
        if self.status {
            return Mode::Status;
        }
        if self.show_current_terminal_structure || self.show_command.is_some() {
            return Mode::Terminal;
        }
        self.mode.unwrap_or(Mode::Command)
    }

    pub fn query_text(&self) -> String {
        self.query.join(" ").trim().to_string()
    }

    pub fn input_text(&self) -> Result<Option<String>, std::io::Error> {
        match &self.input {
            None => Ok(None),
            Some(s) if s == "-" => {
                use std::io::Read;
                let mut buf = String::new();
                std::io::stdin().read_to_string(&mut buf)?;
                Ok(Some(buf.trim_end().to_string()))
            }
            Some(s) => Ok(Some(s.clone())),
        }
    }
}
