//! Flow Voice workspace helper, with one explicit destination per request.
mod ask;
mod computer;
mod desktop;
#[path = "hex/profile.rs"]
mod flow_profile;
mod hex;
mod input;
mod isolated;
#[cfg(windows)]
mod local_pipe;
mod privacy;
#[cfg(windows)]
mod private_fs;
mod process;
mod provider;
mod providers;
mod shortcut;
mod takeover;
mod visual;

use anyhow::{Result, ensure};
use clap::{Parser, Subcommand};
use input::{Input, confirm};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::SeqCst) || desktop::disconnected()
}

#[derive(Parser)]
#[command(
    version,
    about,
    after_help = "Try 'flow doctor' to check the Flow Voice desktop."
)]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Serve one request from the native Flow app over JSON lines.
    #[command(hide = true)]
    Desktop {
        /// Require a planned task even if its protocol field is absent.
        #[arg(long, hide = true)]
        plans_only: bool,
    },
    /// Check the Flow Voice engine without recording.
    Doctor {
        /// Emit a machine-readable compatibility report.
        #[arg(long)]
        json: bool,
        /// Also check the trusted native helper's Accessibility permission.
        #[arg(long, value_name = "ABSOLUTE_PATH")]
        controller: Option<PathBuf>,
    },
    /// Ask the selected CLI in a trusted Git worktree. Named conversations use Codex.
    Ask {
        /// Select a checkout or any directory inside it.
        #[arg(long, value_name = "PATH")]
        repo: PathBuf,
        /// Allow the selected CLI to read this repo and use its project instructions.
        #[arg(long)]
        trust_repo: bool,
        /// Persist a named Codex thread or resume it in the same directory.
        #[arg(long, value_name = "NAME")]
        conversation: Option<String>,
        #[command(flatten)]
        input: Input,
    },
    /// List local conversation names for a directory, or forget a name.
    Conversations {
        /// Supply the same project directory used for Ask.
        #[arg(long)]
        repo: PathBuf,
        /// Remove only the local link. Codex retains its own session.
        #[arg(long, value_name = "NAME")]
        forget: Option<String>,
    },
    /// Simulate a click, or press a named macOS button via --controller and --pid.
    Computer {
        /// Trusted flow-control executable. Requires --pid.
        #[arg(long, requires = "pid", value_name = "ABSOLUTE_PATH")]
        controller: Option<PathBuf>,
        /// Target process with exactly one visible application window.
        #[arg(long, requires="controller", value_parser=clap::value_parser!(u32).range(1..=2147483647))]
        pid: Option<u32>,
        #[command(flatten)]
        input: Input,
    },
}

fn main() -> Result<()> {
    let args = Cli::parse();
    ctrlc::set_handler(|| INTERRUPTED.store(true, Ordering::SeqCst))?;
    match args.command {
        Action::Desktop { plans_only } => desktop::run(plans_only)?,
        Action::Doctor { json, controller } => {
            let status = hex::Hex::discover()?.status()?;
            let cli = hex::cli::check(&status.version);
            let native = controller.as_deref().map(computer::native::check);
            if json {
                println!(
                    "{}",
                    serde_json::json!({
                        "hexVersion": status.version,
                        "apiVersion": status.api_version,
                        "serviceCapture": status.service_capture,
                        "dictationPartials": status.dictation_partials,
                        "cliCompatible": cli.is_ok(),
                        "nativeController": native.as_ref().map(Result::is_ok)
                    })
                );
            } else {
                println!(
                    "Voice engine {} · local API {}",
                    status.version, status.api_version
                );
                println!("Desktop capture  {}", status.service_capture);
                println!("Live partials    {}", status.dictation_partials);
                println!("Matching CLI     {}", cli.is_ok());
                if let Some(check) = &native {
                    println!("Native controller {}", check.is_ok());
                }
            }
            ensure!(status.service_capture, "Desktop capture unavailable");
            cli?;
            native.transpose()?;
        }
        Action::Ask {
            repo,
            trust_repo,
            conversation,
            input,
        } => {
            ensure!(
                trust_repo,
                "Ask can share project context with the selected CLI. Select a trusted checkout and pass --trust-repo."
            );
            let workspace = ask::Workspace::open(&repo)?;
            let cli = provider::selected()?;
            ensure!(
                conversation.is_none() || cli == provider::Cli::Codex,
                "Named conversations require Codex. Choose Codex in AI provider or ask a one-off question."
            );
            eprintln!("Ask · {} · {:?}", cli.label(), workspace.root());
            if workspace.directory() != workspace.root() {
                eprintln!("Project directory · {:?}", workspace.directory());
            }
            if let Some(name) = &conversation {
                eprintln!("Persistent Codex conversation · {name:?}");
            }
            let Some(question) = input.read()? else {
                return Ok(());
            };
            if input.requires_review()
                && !confirm(&format!("Send this question to {}", cli.label()), "send")?
            {
                eprintln!("Cancelled. Nothing sent.");
                return Ok(());
            }
            let answer = workspace.ask_for(
                cli,
                &question,
                conversation.as_deref(),
                ask::ThreadSelection::ByName,
            )?;
            ensure!(!interrupted(), "Cancelled");
            println!("{}", input::display_text(&answer.text));
        }
        Action::Conversations { repo, forget } => {
            let workspace = ask::Workspace::open(&repo)?;
            if let Some(name) = forget {
                workspace.forget(&name)?;
                println!("Forgot {name}. Codex session data is unchanged.");
            } else {
                let list = workspace.conversations()?;
                if list.skipped {
                    eprintln!("Skipped unreadable or invalid conversation mappings.");
                }
                for name in list.threads.keys() {
                    println!("{name}");
                }
            }
        }
        Action::Computer {
            input,
            controller,
            pid,
        } => {
            let Some(command) = input.read()? else {
                return Ok(());
            };
            let mut task: Box<dyn computer::Reviewed> = match (controller, pid) {
                (Some(path), Some(pid)) => {
                    Box::new(computer::native::Task::propose(&path, pid, &command)?)
                }
                (None, None) => Box::new(computer::Task::propose(&command)?),
                _ => anyhow::bail!("Both --controller and --pid are required for native mode"),
            };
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
