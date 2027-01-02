//! Launch the actual helper and controller against one disposable Win32
//! window. No microphone, providers, clipboard, screenshots or global input.
#![cfg(windows)]

use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    ptr::{null, null_mut},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};
use windows_sys::{
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    core::w,
};

static PRESSES: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn handler(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    if msg == WM_APP + 1 {
        // SAFETY: create or destroy only our own disposable child controls.
        return unsafe {
            if w == 0 {
                DestroyWindow(l as HWND) as isize
            } else {
                let (class, style) = if w == 1 {
                    (w!("BUTTON"), 0)
                } else {
                    (w!("EDIT"), ES_PASSWORD as u32)
                };
                CreateWindowExW(
                    0,
                    class,
                    w!("Blue"),
                    WS_CHILD | WS_VISIBLE | style,
                    160,
                    20,
                    110,
                    42,
                    hwnd,
                    102 as HMENU,
                    null_mut(),
                    null(),
                ) as isize
            }
        };
    }
    if msg == WM_COMMAND && w == 101 && l != 0 {
        PRESSES.fetch_add(1, Ordering::SeqCst);
        return 0;
    }
    // SAFETY: running on the owner thread of our own temporary window.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

struct Fixture {
    root: HWND,
    button: HWND,
    worker: Option<thread::JoinHandle<()>>,
}

impl Fixture {
    fn open() -> Self {
        let (send, recv) = std::sync::mpsc::channel();
        let worker = thread::spawn(move || {
            // SAFETY: own all created HWNDs on this thread. All captions are
            // synthetic literals, and the callback lives for the entire test.
            unsafe {
                let root = CreateWindowExW(
                    0,
                    w!("STATIC"),
                    w!("Flow test fixture"),
                    WS_OVERLAPPEDWINDOW,
                    100,
                    100,
                    340,
                    180,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null(),
                );
                assert!(!root.is_null());
                let old = SetWindowLongPtrW(root, GWLP_WNDPROC, handler as *const () as isize);
                assert_ne!(old, 0);
                let button = CreateWindowExW(
                    0,
                    w!("BUTTON"),
                    w!("Blue"),
                    WS_CHILD | WS_VISIBLE,
                    20,
                    20,
                    110,
                    42,
                    root,
                    101 as HMENU,
                    null_mut(),
                    null(),
                );
                assert!(!button.is_null());
                ShowWindow(root, SW_SHOW);
                SetForegroundWindow(root);
                send.send((root as usize, button as usize)).unwrap();
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    if msg.message == WM_APP {
                        break;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                SetWindowLongPtrW(root, GWLP_WNDPROC, old);
                DestroyWindow(root);
            }
        });
        let (root, button) = recv.recv().unwrap();
        let fixture = Self {
            root: root as HWND,
            button: button as HWND,
            worker: Some(worker),
        };
        for _ in 0..1500 {
            if unsafe { GetForegroundWindow() } == fixture.root {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(20));
        }
        // SAFETY: verify only the HWND of this test's own foreground target.
        assert_eq!(
            unsafe { GetForegroundWindow() },
            fixture.root,
            "interactive test desktop required"
        );
        fixture
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // SAFETY: post the shutdown request to our own UI thread.
        unsafe {
            PostMessageW(self.root, WM_APP, 0, 0);
        }
        self.worker.take().unwrap().join().unwrap();
    }
}

struct Client {
    child: Child,
    _home: tempfile::TempDir,
}
impl Client {
    fn start() -> Self {
        let home = tempfile::tempdir().unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_flow"))
            .arg("desktop")
            .env_clear()
            .env("SystemRoot", env!("SystemRoot"))
            .env("HOME", home.path())
            .env("FLOW_DATA_DIR", home.path().join("links"))
            .env("FLOW_ENGINE_DIR", home.path())
            .current_dir(home.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self { child, _home: home }
    }
    fn send(&mut self, message: Value) -> Value {
        writeln!(self.child.stdin.as_mut().unwrap(), "{message}").unwrap();
        let mut line = String::new();
        BufReader::with_capacity(1, self.child.stdout.as_mut().unwrap())
            .read_line(&mut line)
            .unwrap();
        serde_json::from_str(&line).unwrap()
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = self.child.wait();
    }
}

#[test]
fn controller_refuses_unscoped_enumeration_and_unreviewed_presses() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_flow-control"))
        .env_clear()
        .env("SystemRoot", env!("SystemRoot"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let requests = [
        json!({"cmd":"ax_windows"}),
        json!({"cmd":"ax_windows","pid":0}),
        json!({"cmd":"ax_snapshot","max_nodes":150}),
        json!({"cmd":"ax_press","ref":"c2"}),
    ];
    for (i, mut frame) in requests.into_iter().enumerate() {
        frame["id"] = json!(i + 1);
        writeln!(input, "{frame}").unwrap();
    }
    drop(input);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let replies: Vec<_> = serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter::<Value>()
        .map(Result::unwrap)
        .collect();
    assert_eq!(replies.len(), 4);
    for reply in replies {
        assert_eq!(reply["ok"], false);
        assert!(reply.get("roots").is_none() && reply.get("outline").is_none());
    }
}

#[test]
#[ignore = "requires an interactive desktop and foreground focus on Flow test fixture"]
fn reviewed_press_targets_only_the_original_foreground_button() {
    let app = Fixture::open();
    let control = env!("CARGO_BIN_EXE_flow-control");
    let ready = Client::start().send(json!({"op":"controller","controller":control}));
    assert_eq!(ready["event"], "ready", "{ready}");
    let request = json!({"op":"computer","controller":control,"identity":ready["identity"],
        "pid":std::process::id(),"text":"Click Blue."});
    let preview = || {
        let mut client = Client::start();
        let review = client.send(request.clone());
        assert_eq!(review["event"], "preview", "{review}");
        assert!(!review.to_string().contains("Flow test fixture"));
        (client, json!({"op":"approve","token":review["token"]}))
    };
    let (mut client, approval) = preview();
    assert_eq!(client.send(json!({"op":"cancel"}))["event"], "cancelled");
    let (mut client, _) = preview();
    assert_eq!(client.send(approval)["event"], "cancelled");
    let (mut client, approval) = preview();
    // SAFETY: change only a synthetic fixture caption and wait for delivery.
    unsafe {
        SendMessageW(app.button, WM_SETTEXT, 0, w!("Green") as isize);
    }
    assert_eq!(client.send(approval)["event"], "error");
    unsafe {
        SendMessageW(app.button, WM_SETTEXT, 0, w!("Blue") as isize);
        SendMessageW(app.root, WM_SETTEXT, 0, w!("Password") as isize);
    }
    assert_eq!(Client::start().send(request.clone())["event"], "error");
    unsafe {
        SendMessageW(app.root, WM_SETTEXT, 0, w!("Flow test fixture") as isize);
    }
    for kind in [1, 2] {
        // SAFETY: manipulate only controls allocated by this fixture's own handler.
        unsafe {
            let extra = SendMessageW(app.root, WM_APP + 1, kind, 0);
            assert_ne!(extra, 0);
            assert_eq!(Client::start().send(request.clone())["event"], "error");
            assert_ne!(SendMessageW(app.root, WM_APP + 1, 0, extra), 0);
        }
    }
    assert_eq!(PRESSES.load(Ordering::SeqCst), 0);
    let (mut client, approval) = preview();
    let result = client.send(approval);
    assert_eq!(result["event"], "result", "{result}");
    assert_eq!(PRESSES.load(Ordering::SeqCst), 1);
}
