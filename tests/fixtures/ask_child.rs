//! Windows counterpart to the shell-only Ask unit test providers.
use std::{env, fs, io, path::Path, process, thread, time::Duration};

fn main() {
    let exe = env::current_exe().unwrap();
    let mode = fs::read_to_string(exe.with_extension("mode")).unwrap();
    let args: Vec<_> = env::args().skip(1).collect();
    let input = io::read_to_string(io::stdin()).unwrap();
    let index = args
        .iter()
        .position(|a| a == "--output-last-message")
        .unwrap();
    let answer = &args[index + 1];
    match mode.as_str() {
        "workspace" => {
            assert_eq!(args[..4], ["exec", "--ephemeral", "--json", "--cd"]);
            assert_eq!(
                Path::new(&args[4]),
                env::current_dir().unwrap().canonicalize().unwrap()
            );
            assert_eq!(&args[index + 2..], ["-"]);
            assert_eq!(input, "$explain why? $(touch injected)");
            assert!(env::var_os("GIT_DIR").is_none() && env::var_os("GIT_WORK_TREE").is_none());
            println!("private trace");
            let team = fs::read_to_string(fs::read_to_string("AGENTS.md").unwrap()).unwrap();
            let skill = fs::read_to_string(".agents/skills/explain/SKILL.md").unwrap();
            let condition = fs::read_to_string("control.txt").unwrap();
            fs::write(
                answer,
                format!("{team} / {} / {condition}", skill.lines().last().unwrap()),
            )
            .unwrap();
        }
        "error" => {
            eprintln!("private");
            process::exit(7);
        }
        "timeout" => thread::sleep(Duration::from_secs(15)),
        "touch" => fs::write("invoked", "").unwrap(),
        "conversation" => {
            assert_eq!(args[..3], ["exec", "--json", "--cd"]);
            assert_eq!(
                Path::new(&args[3]),
                env::current_dir().unwrap().canonicalize().unwrap()
            );
            let question = input.lines().last().unwrap();
            let mut id = "01930000-1111-7222-aaaa-deadbeef0000";
            match question {
                "failed" | "truncated" => {}
                "first-secret" => assert_eq!(args[index + 2..], ["-"]),
                "again" => assert_eq!(args[index + 2..], ["resume", id, "-"]),
                "missing" => {
                    eprintln!("private");
                    process::exit(1);
                }
                "mismatch" => id = "01930000-1111-7222-aaaa-deadbeef0001",
                "invalid" => {
                    println!("private");
                    fs::write(answer, "x").unwrap();
                    return;
                }
                "empty" => return,
                "timeout" => thread::sleep(Duration::from_secs(20)),
                "replace" => {
                    fs::rename(".git", ".git-old").unwrap();
                    assert!(
                        process::Command::new("git")
                            .args(["init", "--quiet"])
                            .status()
                            .unwrap()
                            .success()
                    );
                }
                _ => panic!("Unexpected question"),
            }
            println!(r#"{{"type":"thread.started","thread_id":"{id}"}}"#);
            println!(r#"{{"type":"item.completed","text":"private trace"}}"#);
            fs::write(answer, "private-answer").unwrap();
            match question {
                "failed" => println!(r#"{{"type":"turn.failed"}}"#),
                "truncated" => {}
                _ => println!(r#"{{"type":"turn.completed"}}"#),
            }
        }
        event => {
            for _ in 0..6 {
                thread::sleep(Duration::from_millis(200));
                println!("{event}");
            }
            fs::write(answer, "final answer").unwrap();
        }
    }
}
