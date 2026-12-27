//! Opt-in host checks. No physical microphone or desktop control.
#![cfg(target_os = "macos")]

mod support;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use support::{Reply, init_repo, interact};

fn fixture(dir: &Path, phrase: &str) -> PathBuf {
    let file = dir.join("speech.aiff");
    assert!(
        Command::new("/usr/bin/say")
            .args(["-v", "Samantha", "-o"])
            .arg(&file)
            .arg(phrase)
            .status()
            .unwrap()
            .success()
    );
    file
}

fn run<'a>(args: &[&str], reply: impl Into<Reply<'a>>) -> String {
    let output = interact(
        Command::new(env!("CARGO_BIN_EXE_flow")).args(args),
        reply.into(),
    );
    assert!(
        output.status.success(),
        "Flow exited with {}",
        output.status
    );
    let answer = String::from_utf8(output.stdout).unwrap();
    println!("{answer}");
    answer
}

#[test]
#[ignore = "requires a running stock Hex desktop with an installed English model"]
fn stock_hex_to_computer_simulation() {
    run(&["doctor", "--json"], "");
    let dir = tempfile::tempdir().unwrap();
    let file = fixture(dir.path(), "Click the blue button.");
    let args = ["computer", "--audio", file.to_str().unwrap()];
    assert!(run(&args, "deny\n").trim().is_empty());
    let approved = run(&args, Reply::Confirm("approve"));
    assert!(approved.contains("click count in window 1 is 1"));
}

#[test]
#[ignore = "uses stock Hex and sends synthetic questions and two fixtures to a signed-in Codex CLI"]
fn stock_hex_to_two_codex_workspaces() {
    run(&["doctor", "--json"], "");
    let dir = tempfile::tempdir().unwrap();
    let audio = fixture(
        dir.path(),
        "Use the button review skill. Why is the save button disabled?",
    );
    for (rule, other, marker, skill, local) in [
        (
            "workspace.is_none()",
            "!login.is_valid()",
            "FERN-28",
            "COBALT-72",
            "OAK-93",
        ),
        (
            "!login.is_valid()",
            "workspace.is_none()",
            "MAPLE-62",
            "LIME-56",
            "BIRCH-19",
        ),
    ] {
        let repo = tempfile::tempdir().unwrap();
        let root = repo.path();
        init_repo(root);
        fs::create_dir_all(root.join(".agents/skills/button-review")).unwrap();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("AGENTS.md"), "Follow the repository root team.md for every answer. Apply the button-review skill for button questions.\n").unwrap();
        fs::write(
            root.join("team.md"),
            format!("Include the project reference {marker} in your answer.\n"),
        )
        .unwrap();
        fs::write(root.join(".agents/skills/button-review/SKILL.md"), format!("---\nname: button-review\ndescription: Explain the save button in this project.\n---\nRead src/button.rs relative to the repository root. Cite the file. Quote its exact condition and include the review reference {skill} in your answer.\n")).unwrap();
        fs::write(
            root.join("src/AGENTS.md"),
            format!("Include the local reference {local} in your answer.\n"),
        )
        .unwrap();
        fs::write(
            root.join("src/button.rs"),
            format!("let save_disabled = {rule};\n"),
        )
        .unwrap();
        let answer = run(
            &[
                "ask",
                "--repo",
                root.join("src").to_str().unwrap(),
                "--trust-repo",
                "--audio",
                audio.to_str().unwrap(),
            ],
            Reply::Confirm("send"),
        );
        let compact: String = answer.split_whitespace().collect();
        for expected in [rule, marker, skill, local, "button.rs"] {
            assert!(
                compact.contains(expected),
                "Missing fixture evidence: {expected}"
            );
        }
        assert!(!compact.contains(other));
    }
}
