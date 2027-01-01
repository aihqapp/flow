use super::*;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::time::Instant;

pub(super) fn repo(directory: &Path, condition: &str) -> Result<()> {
    fs::create_dir_all(directory)?;
    let mut git = command(Path::new("git"), directory);
    git.args(["init", "--quiet"]);
    run(git, Duration::from_secs(5), "git init")?;
    instructions(directory, condition)
}

fn instructions(directory: &Path, condition: &str) -> Result<()> {
    fs::create_dir_all(directory.join(".agents/skills/explain"))?;
    fs::write(directory.join("AGENTS.md"), "team.md")?;
    fs::write(directory.join("team.md"), format!("needs {condition}"))?;
    fs::write(directory.join("control.txt"), condition)?;
    fs::write(
        directory.join(".agents/skills/explain/SKILL.md"),
        format!("---\nname: explain\ndescription: explain control\n---\nreport {condition}"),
    )?;
    Ok(())
}

#[cfg(windows)]
pub(super) fn native_provider(dir: &Path, mode: &str) -> Result<PathBuf> {
    static CHILD: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let bytes = CHILD.get_or_init(|| {
        let temp = tempdir().unwrap();
        let output = temp.path().join("test.exe");
        assert!(
            std::process::Command::new("rustc")
                .args(["--edition=2024", "tests/fixtures/ask_child.rs", "-o"])
                .arg(&output)
                .status()
                .unwrap()
                .success()
        );
        fs::read(output).unwrap()
    });
    let path = dir.join("fake codex.exe");
    fs::write(path.with_extension("mode"), mode)?;
    fs::write(&path, bytes)?;
    Ok(path)
}

#[cfg(unix)]
pub(super) fn provider(directory: &Path, body: &str) -> Result<PathBuf> {
    let path = directory.join("fake codex");
    fs::write(&path, format!("#!/bin/sh\nset -eu\n{body}\n"))?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
    Ok(path)
}

#[test]
fn same_question_uses_each_worktrees_own_files_and_skills() -> Result<()> {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let scratch = tempdir()?;
    #[cfg(windows)]
    let fake = native_provider(scratch.path(), "workspace")?;
    #[cfg(unix)]
    let fake = provider(
        scratch.path(),
        r#"
        test "$1" = exec
        test "$2" = --ephemeral
        test "$3" = --json
        shift 3
        test "$2" = "$(pwd -P)"
        test "$1" = --cd
        test "$3" = --output-last-message
        test "$5" = -
        test "$(cat)" = '$explain why? $(touch injected)'
        test -z "${GIT_DIR-}${GIT_WORK_TREE-}"
        echo 'private trace'
        printf '%s / %s / %s' "$(cat "$(cat AGENTS.md)")" \
            "$(tail -n 1 .agents/skills/explain/SKILL.md)" "$(cat control.txt)" > "$4"
    "#,
    )?;
    for condition in ["project", "sign-in"] {
        let root = scratch.path().join(format!("repo {condition}"));
        repo(&root, "root-only")?;
        let nested = root.join("front end");
        instructions(&nested, condition)?;
        let workspace = Workspace::open(&nested)?;
        assert_eq!(workspace.directory(), nested.canonicalize()?);
        assert_eq!(workspace.root(), root.canonicalize()?);
        let answer = workspace.turn(
            &fake,
            scratch.path(),
            "$explain why? $(touch injected)",
            ASK_TIMEOUT,
            None,
            None,
        )?;
        assert_eq!(
            answer.text,
            format!("needs {condition} / report {condition} / {condition}")
        );
        assert!(!nested.join("injected").exists());
    }
    Ok(())
}

#[test]
fn rejects_missing_non_repo_and_replaced_worktrees() -> Result<()> {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let scratch = tempdir()?;
    let root = scratch.path().join("repo");
    assert!(Workspace::open(&root).is_err());
    assert!(Workspace::open(scratch.path()).is_err());
    repo(&root, "project")?;
    let workspace = Workspace::open(&root)?;
    fs::rename(&root, scratch.path().join("old"))?;
    repo(&root, "sign-in")?;
    #[cfg(windows)]
    let fake = native_provider(scratch.path(), "touch")?;
    #[cfg(unix)]
    let fake = provider(scratch.path(), "touch invoked")?;
    let err = workspace
        .turn(&fake, scratch.path(), "why?", ASK_TIMEOUT, None, None)
        .unwrap_err();
    assert!(err.to_string().contains("Workspace changed"));
    assert!(!root.join("invoked").exists());
    Ok(())
}

#[test]
fn provider_errors_are_private_and_wait_is_bounded() -> Result<()> {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let scratch = tempdir()?;
    repo(scratch.path(), "project")?;
    let workspace = Workspace::open(scratch.path())?;
    #[cfg(windows)]
    let fake = native_provider(scratch.path(), "error")?;
    #[cfg(unix)]
    let fake = provider(scratch.path(), "echo private >&2; exit 7")?;
    let err = workspace
        .turn(&fake, scratch.path(), "private", ASK_TIMEOUT, None, None)
        .unwrap_err();
    assert!(!format!("{err:#}").contains("private"));
    #[cfg(windows)]
    let fake = native_provider(scratch.path(), "timeout")?;
    #[cfg(unix)]
    let fake = provider(scratch.path(), "sleep 15")?;
    let start = Instant::now();
    let err = workspace
        .turn(
            &fake,
            scratch.path(),
            "why?",
            Duration::from_millis(100),
            None,
            None,
        )
        .unwrap_err();
    assert!(err.to_string().contains("timed out"));
    assert!(start.elapsed() < Duration::from_secs(5));
    Ok(())
}

#[test]
fn codex_idle_timeout_tracks_verified_activity_even_when_the_stage_repeats() -> Result<()> {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let scratch = tempdir()?;
    repo(scratch.path(), "project")?;
    let workspace = Workspace::open(scratch.path())?;
    let ask = |event: &str| {
        #[cfg(windows)]
        let fake = native_provider(scratch.path(), event)?;
        #[cfg(unix)]
        let fake = provider(
            scratch.path(),
            &format!(
                r#"
                while [ "$1" != --output-last-message ]; do shift; done
                for step in 1 2 3 4 5 6; do
                    sleep 0.2
                    echo '{event}'
                done
                printf 'final answer' > "$2"
                "#
            ),
        )?;
        workspace.turn(
            &fake,
            scratch.path(),
            "why?",
            Duration::from_millis(700),
            None,
            None,
        )
    };
    let answer = ask(r#"{"type":"item.completed","item":{"type":"reasoning"}}"#)?;
    assert_eq!(answer.text, "final answer");
    let error = ask(r#"{"event":"progress","stage":"working"}"#).unwrap_err();
    assert!(error.to_string().contains("inactivity"));
    Ok(())
}

#[test]
fn rejects_replaced_subdirectory_even_in_same_worktree() -> Result<()> {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let scratch = tempdir()?;
    repo(scratch.path(), "default")?;
    let nested = scratch.path().join("frontend");
    fs::create_dir(&nested)?;
    let workspace = Workspace::open(&nested)?;
    fs::rename(&nested, scratch.path().join("old"))?;
    fs::create_dir(&nested)?;
    #[cfg(windows)]
    let fake = native_provider(scratch.path(), "touch")?;
    #[cfg(unix)]
    let fake = provider(scratch.path(), "touch invoked")?;
    let err = workspace
        .turn(&fake, scratch.path(), "why?", ASK_TIMEOUT, None, None)
        .unwrap_err();
    assert!(err.to_string().contains("Workspace changed"));
    assert!(!nested.join("invoked").exists());
    Ok(())
}

#[test]
fn named_questions_cannot_be_redirected_to_another_cli() -> Result<()> {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let scratch = tempdir()?;
    repo(scratch.path(), "project")?;
    let workspace = Workspace::open(scratch.path())?;
    let error = workspace
        .ask_for(Cli::Kiro, "why?", Some("review"), ThreadSelection::ByName)
        .unwrap_err();
    assert!(error.to_string().contains("Codex"));
    Ok(())
}
