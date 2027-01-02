//! Real private desktop protocol, visible isolated browser and ephemeral HTTP site.
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::{Child, ChildStdout, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

struct Site {
    url: String,
    paths: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Drop for Site {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.worker.take().unwrap().join().unwrap();
    }
}

impl Site {
    fn open() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let paths = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (requests, done) = (Arc::clone(&paths), Arc::clone(&stop));
        let worker = thread::spawn(move || {
            while !done.load(Ordering::Acquire) {
                let Ok((mut stream, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                let requests = Arc::clone(&requests);
                thread::spawn(move || {
                    stream
                        .set_read_timeout(Some(Duration::from_secs(3)))
                        .unwrap();
                    let mut line = String::new();
                    if BufReader::new(&stream).read_line(&mut line).is_err() {
                        return;
                    }
                    let Some(path) = line.split_whitespace().nth(1) else {
                        return;
                    };
                    requests.lock().unwrap().push(path.to_owned());
                    let html = match path {
                        "/" => {
                            r#"<!doctype html><title>Fixture</title>
                        <form action="/submit">
                        <label>City<input name="city" value="Lima" oninput="document.querySelector('output').textContent=this.value"></label>
                        <label>Color<select name="color" onchange="document.querySelector('output').textContent=this.value"><option>Red</option><option>Blue</option></select></label>
                        <output>Ready</output></form>
                        <a href="/next">Next</a>
                        <table><tr><td>Orchid</td><td>Seven</td></tr></table>
                        <div role="button">Label <span contenteditable="true" role="textbox">DraftMarker</span></div>
                        <textarea>TextareaMarker</textarea>
                        <div style="height:2500px">Scroll area</div>
                        <script>let r=document.createRange();r.selectNodeContents(document.querySelector('[contenteditable]'));getSelection().addRange(r)</script>"#
                        }
                        "/submitter" => {
                            r#"<title>Form</title><form action="/never">
                            <button name="route" value="button" formaction="/reviewed">Send</button></form>"#
                        }
                        "/boundary" => {
                            r#"<title>Boundary</title><p></p><script>
                            document.querySelector("p").textContent="x".repeat(39990)+" sk-"+"Z".repeat(30);
                        </script>"#
                        }
                        "/secret" => {
                            r#"<title>Fixture</title><input type="password" value="private-fixture">"#
                        }
                        "/stale" => {
                            r#"<title>Fixture</title><a href="/never">First</a>
                          <script>setTimeout(()=>document.querySelector('a').replaceWith(document.querySelector('a').cloneNode(true)),1200)</script>"#
                        }
                        "/next" => "<title>Next</title><p>Second page</p>",
                        _ => "<title>Result</title><p>Form received</p>",
                    };
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
                        html.len()
                    );
                });
            }
        });
        Self {
            url,
            paths,
            stop,
            worker: Some(worker),
        }
    }
}

struct Run {
    process: Child,
    events: BufReader<ChildStdout>,
    approved: Option<Value>,
    dir: tempfile::TempDir,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.process.stdin.take();
        let _ = self.process.wait();
    }
}

impl Run {
    fn start(goal: &str, provider: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut process = Command::new(env!("CARGO_BIN_EXE_flow"))
            .arg("desktop")
            .env("HOME", dir.path())
            .env("TMPDIR", dir.path())
            .env("TMP", dir.path())
            .env("TEMP", dir.path())
            .env("FLOW_DATA_DIR", dir.path().join("data"))
            .env("FLOW_ENGINE_DIR", dir.path().join("engine"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let events = BufReader::new(process.stdout.take().unwrap());
        let mut run = Self {
            process,
            events,
            approved: None,
            dir,
        };
        run.send(json!({"op":"browser","provider":provider,"text":goal}));
        run
    }

    fn send(&mut self, cmd: Value) {
        writeln!(self.process.stdin.as_mut().unwrap(), "{cmd}").unwrap()
    }

    fn expect(&mut self, kind: &str) -> Value {
        loop {
            let mut line = String::new();
            assert!(
                self.events.read_line(&mut line).unwrap() > 0,
                "desktop exited"
            );
            let event: Value = serde_json::from_str(&line).unwrap();
            if event["event"] == "progress" && event["paused"] != true {
                continue;
            }
            // A live desktop can receive input during the few milliseconds
            // between approval and dispatch. The disposable fixture can resume
            // only if it is asked to review the identical action and target.
            if kind != "progress" && event["event"] == "progress" && event["paused"] == true {
                let previous = self.approved.take().expect("unexpected pause");
                self.send(json!({"op":"resume"}));
                let fresh = self.expect("approval");
                assert_eq!(previous["text"], fresh["text"]);
                assert_eq!(previous["actions"], fresh["actions"]);
                assert_ne!(previous["token"], fresh["token"]);
                self.send(json!({"op":"approve","token":fresh["token"]}));
                self.approved = Some(fresh);
                continue;
            }
            assert_eq!(event["event"], kind, "{event}");
            if matches!(kind, "result" | "error" | "cancelled") {
                assert!(
                    !self
                        .dir
                        .path()
                        .read_dir()
                        .unwrap()
                        .flatten()
                        .any(|e| e.file_name().to_string_lossy().starts_with("flow-browser-"))
                );
            }
            return event;
        }
    }

    fn approve(&mut self, details: &str) {
        let event = self.expect("approval");
        assert!(
            event["actions"][0]["details"]
                .as_str()
                .unwrap()
                .contains(details),
            "{event}"
        );
        self.send(json!({"op":"approve","token":event["token"]}));
        self.approved = Some(event);
    }

    fn answer(&mut self, expect: &str, text: &str) {
        let event = self.expect("question");
        assert!(event["text"].as_str().unwrap().contains(expect), "{event}");
        self.send(json!({"op":"answer","token":event["token"],"text":text}));
    }
}

#[test]
#[ignore = "launches an isolated Chromium window against a disposable loopback site"]
fn live_browser_session() {
    let site = Site::open();
    let mut run = Run::start(
        &format!(
            "Open {}/, then read page then read selection then extract links then extract tables then show controls then find Orchid",
            site.url
        ),
        "offline",
    );
    run.approve("Open");
    let read = run.expect("question");
    for term in ["/next", "Orchid", "Seven", "City", "Color"] {
        assert!(read["text"].as_str().unwrap().contains(term), "{read}")
    }
    run.send(
        json!({"op":"answer","text":"Fill City with Rome then read page","token":read["token"]}),
    );
    run.approve("Rome");
    run.answer("Rome", "Undo last then read page");
    run.approve("Lima");
    run.answer("Lima", "Redo then read page");
    run.approve("Rome");
    run.answer("Rome","Select Color with Blue then scroll down then scroll up then press enter in City then wait for Form received then read page");
    for detail in ["Blue", "600", "0", "Submit"] {
        run.approve(detail)
    }
    run.answer("Form received", "back then click Next then read page");
    assert!(
        site.paths
            .lock()
            .unwrap()
            .iter()
            .any(|p| p == "/submit?city=Rome&color=Blue")
    );
    run.approve("Return");
    run.approve("/next");
    run.answer(
        "Second page",
        &format!(
            "back then forward then reload then new tab {}/ then list tabs",
            site.url
        ),
    );
    for detail in ["Return", "/next", "Reload", "new tab"] {
        run.approve(detail)
    }
    run.answer("2 (selected)", "switch tab 1 then close tab then read page");
    run.approve("Switch");
    run.approve("Close");
    run.answer("Orchid", "Finish");
    run.expect("result");
}

#[test]
#[ignore = "launches isolated Chromium windows against a disposable loopback site"]
fn live_browser_guards() {
    let site = Site::open();
    let mut run = Run::start(
        &format!("open {}/never then read page", site.url),
        "offline",
    );
    let first = run.expect("approval");
    run.send(json!({"op":"pause"}));
    run.expect("progress");
    run.send(json!({"op":"resume","text":format!("Open {}/never",site.url)}));
    let next = run.expect("approval");
    assert_ne!(first["token"], next["token"]);
    run.send(json!({"op":"deny","token":next["token"]}));
    run.answer(
        "Browser session",
        &format!("Open {}/stale then click First", site.url),
    );
    run.approve("/stale");
    let target = run.expect("approval");
    thread::sleep(Duration::from_secs(2));
    run.send(json!({"op":"approve","token":target["token"]}));
    let error = run.expect("error");
    assert!(
        error["text"].as_str().unwrap().contains("changed"),
        "{error}"
    );
    let mut run = Run::start(
        &format!("open {}/secret then show controls", site.url),
        "offline",
    );
    run.approve("/secret");
    assert!(!run.expect("error").to_string().contains("private-fixture"));
    let mut run = Run::start("Click Missing then new tab", "offline");
    run.answer("No enabled control matches", "wait for Missing");
    run.send(json!({"op":"replan","text":format!("open {}/never", site.url)}));
    run.expect("approval");
    run.send(json!({"op":"cancel"}));
    run.expect("cancelled");
    assert!(!site.paths.lock().unwrap().iter().any(|p| p == "/never"));
}

#[test]
#[ignore = "uses a temporary Chrome window, loopback planner and synthetic page"]
fn live_browser_planning() {
    use std::io::Read;
    let site = Site::open();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let provider = format!("local:{}/fixture", listener.local_addr().unwrap().port());
    let url = site.url.clone();
    let worker = thread::spawn(move || {
        let steps = [
            json!({"kind":"browser","text":format!("Open {url}/")}),
            json!({"kind":"question","text":"Which city?"}),
            json!({"kind":"set_value","ref":"#1","text":"Rome"}),
            json!({"kind":"press","ref":"#3"}),
            json!({"kind":"done","text":"Second page visible."}),
        ];
        for (i, step) in steps.into_iter().enumerate() {
            let mut request = BufReader::new(listener.accept().unwrap().0);
            let mut len = 0;
            for line in request.by_ref().lines() {
                let line = line.unwrap();
                if line.is_empty() {
                    break;
                }
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    len = n.trim().parse().unwrap();
                }
            }
            let mut buf = vec![0; len];
            request.read_exact(&mut buf).unwrap();
            let req: Value = serde_json::from_slice(&buf).unwrap();
            let content = req["messages"][1]["content"].as_str().unwrap();
            let payload: Value = serde_json::from_str(content).unwrap();
            assert_eq!(payload["observation"]["browser"], true);
            assert!(payload["observation"]["apps"].is_null());
            assert!(
                !content.contains("Lima")
                    && !content.contains("DraftMarker")
                    && !content.contains("TextareaMarker"),
                "Private field value sent to planner"
            );
            if i == 2 {
                assert!(content.contains("Rome"))
            }
            if i == 3 {
                assert!(
                    payload["observation"]["text"]
                        .as_str()
                        .unwrap()
                        .contains("Rome")
                )
            }
            if i == 4 {
                assert!(content.contains("Second page"))
            }
            let response =
                json!({"choices":[{"message":{"content":step.to_string()}}]}).to_string();
            write!(request.get_mut(),"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",response.len()).unwrap();
        }
    });
    let mut run = Run::start("Fill the city and follow Next", &provider);
    run.approve("Open");
    run.answer("Which city?", "Rome");
    run.approve("Rome");
    run.approve("Next");
    run.answer("Second page visible.", "Finish");
    run.expect("result");
    worker.join().unwrap();
}

#[test]
#[ignore = "checks reversible state in a temporary Chrome window"]
fn live_browser_undo() {
    let site = Site::open();
    let mut run = Run::start(
        &format!(
            "Open {}/ then select Color with Blue then undo then redo then scroll down then undo then redo then open {}/next then undo then redo then new tab {}/ then switch tab 1 then undo then redo then list tabs",
            site.url, site.url, site.url
        ),
        "offline",
    );
    for text in [
        "Open", "Blue", "Red", "Blue", "600", "0", "600", "Open", "Return", "/next", "new tab",
        "tab 1", "tab 2", "tab 1",
    ] {
        run.approve(text)
    }
    run.answer("1 (selected)", "finish");
    run.expect("result");
}

#[test]
#[ignore = "uses a disposable browser and synthetic form submissions"]
fn live_browser_submitter_and_privacy_boundary() {
    let site = Site::open();
    let mut run = Run::start(
        &format!(
            "Open {}/submitter then submit Send then read page",
            site.url
        ),
        "offline",
    );
    run.approve("/submitter");
    run.approve("/reviewed");
    run.answer("Form received", "Finish");
    run.expect("result");
    {
        let paths = site.paths.lock().unwrap();
        assert!(paths.iter().any(|p| p == "/reviewed?route=button"));
        assert!(!paths.iter().any(|p| p.starts_with("/never")));
    }
    let mut run = Run::start(
        &format!("Open {}/boundary then read page", site.url),
        "offline",
    );
    run.approve("/boundary");
    let error = run.expect("error");
    assert!(!error.to_string().contains("sk-"));
}
