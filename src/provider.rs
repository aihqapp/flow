//! The host and bundled helper share one local CLI id, never a command string.
use std::{env, fs, io, path::PathBuf};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cli {
    Codex,
    Claude,
    OpenCode,
    Kiro,
    Kimi,
    Antigravity,
}

pub const ALL: [Cli; 6] = [
    Cli::Codex,
    Cli::Claude,
    Cli::Antigravity,
    Cli::Kiro,
    Cli::OpenCode,
    Cli::Kimi,
];

impl Cli {
    pub fn id(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
            Self::Kiro => "kiro-cli",
            Self::Kimi => "kimi",
            Self::Antigravity => "agy",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
            Self::OpenCode => "OpenCode",
            Self::Kiro => "Kiro CLI",
            Self::Kimi => "Kimi Code",
            Self::Antigravity => "Antigravity",
        }
    }
    pub fn parse(id: &str) -> io::Result<Self> {
        ALL.into_iter()
            .find(|cli| cli.id() == id)
            .ok_or_else(|| io::Error::other("Choose a supported CLI in AI provider."))
    }
    pub fn rewrite(self) -> bool {
        true
    }
    pub fn executable(self) -> io::Result<PathBuf> {
        let mut paths: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .filter(|p| p.is_absolute())
            .collect();
        // The Windows shell reports the signed-in account even when a
        // disposable process has an explicitly isolated user profile.
        #[cfg(windows)]
        let home = env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(dirs::home_dir);
        #[cfg(unix)]
        let home = dirs::home_dir();
        if let Some(home) = home {
            // Claude Mode changes profiles. Use the underlying native CLI.
            if self == Self::Claude {
                paths.retain(|p| *p != home.join(".local/share/claude-mode/bin"));
            }
            for folder in [
                ".local/bin",
                ".opencode/bin",
                ".npm-global/bin",
                ".bun/bin",
                ".volta/bin",
                "Library/pnpm",
            ] {
                paths.push(home.join(folder));
            }
        }
        #[cfg(unix)]
        if env::var_os(crate::flow_profile::OVERRIDE).is_none() {
            paths.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
        }
        paths
            .into_iter()
            .map(|p| p.join(format!("{}{}", self.id(), env::consts::EXE_SUFFIX)))
            .find(|p| {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    p.metadata()
                        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                }
                #[cfg(windows)]
                p.is_file()
            })
            .ok_or_else(|| {
                io::Error::other(format!(
                    "{} is unavailable. Check AI provider in General.",
                    self.label()
                ))
            })
    }
}

pub const FILE: &str = "ai-provider";

pub fn selected() -> io::Result<Cli> {
    let path = crate::flow_profile::directory()?.join(FILE);
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Cli::Codex),
        Err(e) => return Err(e),
        Ok(m) if !m.is_file() || m.len() > 64 => {
            return Err(io::Error::other("Choose an AI provider again."));
        }
        Ok(_) => (),
    }
    Cli::parse(fs::read_to_string(path)?.trim())
}
