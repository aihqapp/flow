use super::*;
use std::{os::unix::fs::PermissionsExt, time::Instant};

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

pub(super) fn provider(directory: &Path, body: &str) -> Result<PathBuf> {
    let path = directory.join("fake codex");
    fs::write(&path, format!("#!/bin/sh\nset -eu\n{body}\n"))?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
    Ok(path)
}

#[test]
fn same_question_uses_each_worktrees_own_files_and_skills() -> Result<()> {
    let scratch = tempdir()?;
    let fake = provider(
        scratch.path(),
        r#"
        test "$1" = exec
        test "$2" = --ephemeral
        test "$3" = --sandbox
        test "$4" = read-only
        test "$5" = -c
        test "$6" = 'approval_policy="never"'
        while [ "$1" != --cd ]; do shift; done
        test "$2" = "$(pwd -P)"
        test "$3" = --output-last-message
        test "$5" = -
        test "$(tail -n 1)" = '$explain why? $(touch injected)'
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
        let answer = workspace.turn(&fake, "$explain why? $(touch injected)", ASK_TIMEOUT, None)?;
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
    let scratch = tempdir()?;
    let root = scratch.path().join("repo");
    assert!(Workspace::open(&root).is_err());
    assert!(Workspace::open(scratch.path()).is_err());
    repo(&root, "project")?;
    let workspace = Workspace::open(&root)?;
    fs::rename(&root, scratch.path().join("old"))?;
    repo(&root, "sign-in")?;
    let fake = provider(scratch.path(), "touch invoked")?;
    let err = workspace
        .turn(&fake, "why?", ASK_TIMEOUT, None)
        .unwrap_err();
    assert!(err.to_string().contains("Workspace changed"));
    assert!(!root.join("invoked").exists());
    Ok(())
}

#[test]
fn provider_errors_are_private_and_wait_is_bounded() -> Result<()> {
    let scratch = tempdir()?;
    repo(scratch.path(), "project")?;
    let workspace = Workspace::open(scratch.path())?;
    let fake = provider(scratch.path(), "echo private >&2; exit 7")?;
    let err = workspace
        .turn(&fake, "private", ASK_TIMEOUT, None)
        .unwrap_err();
    assert!(!format!("{err:#}").contains("private"));
    let fake = provider(scratch.path(), "sleep 15")?;
    let start = Instant::now();
    let err = workspace
        .turn(&fake, "why?", Duration::from_millis(100), None)
        .unwrap_err();
    assert!(err.to_string().contains("timed out"));
    assert!(start.elapsed() < Duration::from_secs(5));
    Ok(())
}

#[test]
fn rejects_replaced_subdirectory_even_in_same_worktree() -> Result<()> {
    let scratch = tempdir()?;
    repo(scratch.path(), "default")?;
    let nested = scratch.path().join("frontend");
    fs::create_dir(&nested)?;
    let workspace = Workspace::open(&nested)?;
    fs::rename(&nested, scratch.path().join("old"))?;
    fs::create_dir(&nested)?;
    let fake = provider(scratch.path(), "touch invoked")?;
    let err = workspace
        .turn(&fake, "why?", ASK_TIMEOUT, None)
        .unwrap_err();
    assert!(err.to_string().contains("Workspace changed"));
    assert!(!nested.join("invoked").exists());
    Ok(())
}
