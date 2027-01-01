//! Run the same POSIX fixture under Git for Windows, inside the tested job.
use std::{env, path::Path, process::Command};
fn main() {
    let exe = env::current_exe().unwrap();
    let script = exe.with_extension("sh");
    let home = env::var("HOME").unwrap().replace('\\', "/");
    let mut bash = Command::new(Path::new(env!("ProgramFiles")).join("Git/usr/bin/bash.exe"));
    // Git Bash parses a Win32 command line differently from native Rust when
    // an argument contains nested quotes. Keep each argument as opaque data.
    let mut source = String::from(r#"source "$0""#);
    for (index, value) in env::args_os().skip(1).enumerate() {
        let key = format!("FLOW_FIXTURE_ARG_{index}");
        bash.env(&key, value);
        source.push_str(&format!(r#" "${key}""#));
    }
    let status = bash
        .env("SystemRoot", env!("SystemRoot"))
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .arg("-c")
        .arg(source)
        .arg(script.to_str().unwrap().replace('\\', "/"))
        .status()
        .unwrap();
    std::process::exit(status.code().unwrap_or(1));
}
