//! A small client for stock Hex, with one explicit destination per request.
mod ask;
mod computer;
mod hex;
mod input;
mod process;

use anyhow::{Result, ensure};
use clap::{Parser, Subcommand};
use input::{Input, confirm};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::SeqCst)
}

#[derive(Parser)]
#[command(
    version,
    about,
    after_help = "Try 'flow doctor' to check the running Hex desktop app."
)]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Check the running Hex host without recording.
    Doctor {
        /// Emit a machine-readable compatibility report.
        #[arg(long)]
        json: bool,
    },
    /// Ask Codex one question in an explicitly trusted Git worktree.
    Ask {
        /// Select a checkout or any directory inside it.
        #[arg(long, value_name = "PATH")]
        repo: PathBuf,
        /// Allow Codex to read this repo and use its project instructions.
        #[arg(long)]
        trust_repo: bool,
        #[command(flatten)]
        input: Input,
    },
    /// Try an approved simulated action. No desktop access.
    Computer {
        #[command(flatten)]
        input: Input,
    },
}

fn main() -> Result<()> {
    let args = Cli::parse();
    ctrlc::set_handler(|| INTERRUPTED.store(true, Ordering::SeqCst))?;
    match args.command {
        Action::Doctor { json } => {
            let status = hex::Hex::discover()?.status()?;
            let cli = hex::cli::check(&status.version);
            if json {
                println!(
                    "{}",
                    serde_json::json!({
                        "hexVersion": status.version,
                        "apiVersion": status.api_version,
                        "serviceCapture": status.service_capture,
                        "dictationPartials": status.dictation_partials,
                        "cliCompatible": cli.is_ok()
                    })
                );
            } else {
                println!("Hex {} · local API {}", status.version, status.api_version);
                println!("Desktop capture  {}", status.service_capture);
                println!("Live partials    {}", status.dictation_partials);
                println!("Matching CLI     {}", cli.is_ok());
            }
            ensure!(status.service_capture, "Desktop capture unavailable");
            cli?;
        }
        Action::Ask {
            repo,
            trust_repo,
            input,
        } => {
            ensure!(
                trust_repo,
                "Ask can send project context to Codex. Select a trusted checkout and pass --trust-repo."
            );
            let workspace = ask::Workspace::open(&repo)?;
            eprintln!("Ask · Codex · {:?}", workspace.root());
            if workspace.directory() != workspace.root() {
                eprintln!("Project directory · {:?}", workspace.directory());
            }
            let Some(question) = input.read()? else {
                return Ok(());
            };
            if input.requires_review() && !confirm("Send this question to Codex", "send")? {
                eprintln!("Cancelled. Nothing sent.");
                return Ok(());
            }
            let answer = workspace.ask(&question)?;
            ensure!(!interrupted(), "Cancelled");
            println!("{}", input::display_text(&answer));
        }
        Action::Computer { input } => {
            let Some(command) = input.read()? else {
                return Ok(());
            };
            let mut task = computer::Task::propose(&command)?;
            if confirm(&task.preview(), "approve")? && !interrupted() {
                println!("{}", task.approve()?);
            } else {
                task.stop();
                eprintln!("Cancelled. No action taken.");
            }
        }
    }
    Ok(())
}
