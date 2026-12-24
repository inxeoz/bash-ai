mod brief;
mod cli;
mod config;
mod context;
mod conversation;
mod http;
mod localdocs;
mod mode;
mod output;
mod prompt;
mod provider;
mod queue;
mod redact;
mod registry;
mod render;
mod risk;
mod search;
mod terminal;

use clap::CommandFactory;
use cli::{Cli, Format};
use config::Config;

fn main() {
    let mut cli = match Cli::parse_argv() {
        Ok(c) => c,
        Err(e) => {
            e.exit();
        }
    };
    if cli.mode.is_none()
        && cli.query.is_empty()
        && !cli.version
        && !cli.status
        && !cli.show_current_terminal_structure
        && cli.show_command.is_none()
    {
        let _ = Cli::command().print_help();
        println!();
        std::process::exit(1);
    }

    let mut config = Config::load();
    config.no_search = cli.no_search;
    config.depth_override = cli.depth;
    if let Some(path) = cli.pending_file.take() {
        config.pending_file = path;
    }

    match mode::run(&cli, &config) {
        Ok(outcome) => {
            if let Err(e) = mode::print_outcome(&cli, &config, &outcome) {
                if e.kind() != std::io::ErrorKind::BrokenPipe {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
            if !outcome.ok {
                std::process::exit(1);
            }
        }
        Err(err) => {
            let msg = err.to_string();
            if cli.format == Format::Json {
                println!(
                    "{}",
                    serde_json::to_string(&output::Outcome::failure(
                        cli.effective_mode().as_str(),
                        msg.clone()
                    ))
                    .unwrap_or_else(|_| "{\"ok\":false}".into())
                );
            }
            eprintln!("{msg}");
            std::process::exit(1);
        }
    }
}
