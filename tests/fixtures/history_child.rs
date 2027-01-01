//! Native synthetic controller, Codex response and Git probe for history tests.
use std::{
    env, fs,
    io::{self, Write},
    path::PathBuf,
    process::Command,
};

fn main() {
    let root = PathBuf::from(env::var_os("HOME").unwrap());
    match env::current_exe()
        .unwrap()
        .file_stem()
        .unwrap()
        .to_str()
        .unwrap()
    {
        "git" => {
            if root.join("replacement").exists() {
                if root.join("probed").exists() {
                    fs::copy(root.join("replacement"), root.join("links/review.json")).unwrap();
                } else {
                    fs::write(root.join("probed"), "").unwrap();
                }
            } else {
                fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(root.join("probes"))
                    .unwrap()
                    .write_all(b".")
                    .unwrap();
            }
            let status = Command::new(env::var_os("FLOW_TEST_GIT").unwrap())
                .args(env::args_os().skip(1))
                .status()
                .unwrap();
            std::process::exit(status.code().unwrap());
        }
        "codex" => {
            fs::write(root.join("input"), io::read_to_string(io::stdin()).unwrap()).unwrap();
            let mut args = env::args()
                .skip_while(|a| a != "--output-last-message")
                .skip(1);
            fs::write(args.next().unwrap(), "Answer").unwrap();
            let id = "01234567-0123-0123-0123-0123456789ab";
            let mut arg = args.next().unwrap();
            if arg == "resume" {
                assert_eq!(args.next().unwrap(), id);
                arg = args.next().unwrap();
            }
            if arg == "--image" {
                let image = args.next().unwrap();
                assert_eq!(args.next().unwrap(), "-");
                assert!(fs::copy(&image, root.join("image")).unwrap() > 0);
                fs::write(root.join("path"), image).unwrap();
            }
            println!(r#"{{"type":"thread.started","thread_id":"{id}"}}"#);
            println!(r#"{{"type":"turn.completed"}}"#);
        }
        "controller" => {
            let bounds = r#"{"x":0,"y":0,"width":500,"height":500}"#;
            let window = format!(
                r#"{{"app_name":"Demo","title":"Fixture title","pid":42,"window_id":10,"bundle_id":"demo","bounds":{bounds}}}"#
            );
            for (i, line) in io::stdin().lines().enumerate() {
                let req = line.unwrap();
                let data = if req.contains("health") {
                    r#""ax_trusted":true"#.to_owned()
                } else if req.contains("ax_windows") {
                    format!(r#""roots":[{window}]"#)
                } else if req.contains("ax_snapshot") {
                    format!(
                        r#""front_window":{window},"outline":[{{"role":"AXWindow","subrole":"AXStandardWindow","name":"Fixture title","ref":"c1","bounds":{bounds}}},{{"name":"Blue","ref":"c2","role":"AXButton","enabled":true,"bounds":{bounds}}}]"#
                    )
                } else if req.contains("ax_press") || req.contains("act") {
                    r#""dispatched":true"#.to_owned()
                } else {
                    panic!("Unexpected controller request")
                };
                println!(r#"{{"id":{},"ok":true,{data}}}"#, i + 1);
            }
        }
        _ => panic!("Unexpected fixture name"),
    }
}
