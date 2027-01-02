//! Native stdout writer for the supervisor timing tests.
use std::{
    env,
    io::{self, Write},
    process::Command,
    thread,
    time::Duration,
};

fn main() {
    let mode = env::args().nth(1).unwrap();
    let (text, interval) = match mode.as_str() {
        "probe" => return,
        "inherit" | "wait" => {
            // Report the leader's progress before the OS starts its child.
            // Only the descendant can keep the pipe active past 200 ms.
            if mode == "inherit" {
                print!(".");
                io::stdout().flush().unwrap();
            }
            // The leader exits immediately. Only its child keeps stdout open.
            let next = if mode == "inherit" { "dots" } else { "sleep" };
            Command::new(env::current_exe().unwrap())
                .arg(next)
                .spawn()
                .unwrap();
            return;
        }
        "sleep" => return thread::sleep(Duration::from_secs(15)),
        "dots" => (".........", 50),
        "letters" => ("abcde", 80),
        _ => panic!("Unknown fixture"),
    };
    // Space the writes, then close stdout immediately. Sleeping after the
    // final byte measures process teardown as a fifth idle interval.
    for (index, letter) in text.chars().enumerate() {
        if index != 0 {
            thread::sleep(Duration::from_millis(interval));
        }
        print!("{letter}");
        io::stdout().flush().unwrap();
    }
}
