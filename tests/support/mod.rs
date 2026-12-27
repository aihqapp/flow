use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Output, Stdio},
};

pub fn init_repo(root: &Path) {
    assert!(
        Command::new("git")
            .env_clear()
            .env("HOME", root)
            .current_dir(root)
            .args(["init", "--quiet"])
            .status()
            .unwrap()
            .success()
    );
}

pub enum Reply<'a> {
    Pipe(&'a str),
    Confirm(&'a str),
}

impl<'a> From<&'a str> for Reply<'a> {
    fn from(input: &'a str) -> Self {
        Self::Pipe(input)
    }
}

pub fn interact(cmd: &mut Command, reply: Reply<'_>) -> Output {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut preview = String::new();
    match reply {
        Reply::Pipe(input) => stdin.write_all(input.as_bytes()).unwrap(),
        Reply::Confirm(word) => {
            let mut reader = BufReader::new(child.stderr.as_mut().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() != 0 {
                preview.push_str(&line);
                if line.starts_with("Type ") {
                    let code = line
                        .strip_prefix(&format!("Type {word} "))
                        .and_then(|s| s.strip_suffix(" to continue. Anything else cancels.\n"));
                    if let Some(code) =
                        code.filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_digit()))
                    {
                        assert!(preview.lines().any(|s| s.starts_with("Flow heard ")));
                        writeln!(stdin, "{word} {code}").unwrap();
                    }
                    break;
                }
                line.clear();
            }
        }
    }
    drop(stdin);
    let mut output = child.wait_with_output().unwrap();
    let mut stderr = preview.into_bytes();
    stderr.append(&mut output.stderr);
    output.stderr = stderr;
    output
}
