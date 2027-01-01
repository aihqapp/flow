//! A22 uses the real controller cancellation channel and gesture worker.
//! Neither a Window Server connection nor event injection is involved.
#[path = "../src/computer/native/interrupt.rs"]
mod interrupt;
#[path = "../src/bin/control/revoke.rs"]
mod revoke;

#[cfg(windows)]
#[path = "../src/local_pipe.rs"]
mod local_pipe;
#[cfg(windows)]
use crate::local_pipe::Endpoint as UnixStream;
use interrupt::{Cleanup, Interrupt};
use revoke::{Listener, gesture};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[test]
fn a22_stop_and_speech_onset_bypass_a_blocked_command_and_release() {
    for trigger in ["Stop", "speech onset", "parent EOF"] {
        for segments in [0, 8] {
            let cancel = Arc::new(AtomicBool::new(false));
            let (parent, child) = UnixStream::pair().unwrap();
            let listener = Listener::open(child).unwrap();
            let mut channel = Interrupt::watch(parent, cancel.clone()).unwrap();
            assert!(channel.arm(42));
            let (tx, _rx) = std::sync::mpsc::sync_channel(1);
            tx.send("ordinary decision").unwrap();
            assert!(tx.try_send("queued Stop").is_err());
            let mut events = vec![];
            let mut permit = listener
                .begin(42, Instant::now() + Duration::from_secs(2))
                .unwrap();
            permit.clip(Instant::now() + Duration::from_secs(2));
            let check = permit.revocation();
            let result = gesture(
                &mut permit,
                segments,
                |_| Ok(()),
                |i, release| {
                    events.push((i, release));
                    if !release {
                        if trigger == "parent EOF" {
                            channel.completed(); // closing an idle sender drops the parent socket
                            assert_eq!(channel.close(), Cleanup::NeverStarted);
                        } else {
                            cancel.store(true, Ordering::Release);
                        }
                        let deadline = Instant::now() + Duration::from_secs(1);
                        while !check.load(Ordering::Acquire) {
                            assert!(
                                Instant::now() < deadline,
                                "Interrupt queued behind ordinary work."
                            );
                            std::thread::yield_now();
                        }
                    }
                    Ok(())
                },
            );
            drop(permit);
            assert_eq!(result, Err("revoked"));
            assert_eq!(events, [(0, false), (0, true)]);
            if trigger != "parent EOF" {
                assert_eq!(channel.close(), Cleanup::Released { partial: true });
            }
            assert!(
                listener
                    .begin(43, Instant::now() + Duration::from_secs(1))
                    .is_err()
            );
        }
    }
}

#[test]
fn a22_cleanup_timeout_and_forced_exit_are_uncertain() {
    for exit in [false, true] {
        let (local, remote) = UnixStream::pair().unwrap();
        let mut channel = Interrupt::watch(local, Arc::new(AtomicBool::new(false))).unwrap();
        assert!(channel.arm(1));
        if exit {
            drop(remote);
        }
        let start = Instant::now();
        assert_eq!(channel.close(), Cleanup::Unconfirmed);
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}

#[test]
fn a22_blocked_command_in_another_process() {
    use std::{
        io::{Read, Write},
        process::{Command, Stdio},
    };
    if let Ok(_fd) = std::env::var("INTERRUPT_FIXTURE_FD") {
        #[cfg(windows)]
        let listener = Listener::open(UnixStream::stderr().unwrap()).unwrap();
        #[cfg(unix)]
        let listener = Listener::inherited(_fd.parse().unwrap()).unwrap();
        let mut worker = listener
            .begin(17, Instant::now() + Duration::from_secs(3))
            .unwrap();
        let stopped = worker.revocation();
        let result = gesture(
            &mut worker,
            8,
            |_| Ok(()),
            |point, release| {
                assert_eq!(point, 0);
                #[cfg(windows)]
                let mut sink = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&_fd)
                    .unwrap();
                #[cfg(unix)]
                let mut sink = std::io::stderr();
                sink.write_all(if release { b"up" } else { b"down" })
                    .unwrap();
                if !release {
                    let deadline = Instant::now() + Duration::from_secs(2);
                    while !stopped.load(Ordering::Acquire) {
                        assert!(Instant::now() < deadline, "No independent revocation");
                        std::thread::yield_now();
                    }
                }
                Ok(())
            },
        );
        assert_eq!(result, Err("revoked"));
        drop(worker);
        // The listener can acknowledge cleanup while the ordinary command
        // pipe is blocked. The parent closes this pipe after the receipt.
        std::io::stdin().read_to_end(&mut Vec::new()).unwrap();
        return;
    }

    // A shell shim translates the extra descriptor argument for libtest.
    // The child executes the same production listener against a fake sink.
    #[cfg(unix)]
    let (mut events, mut command) = {
        use std::os::fd::OwnedFd;
        let (mut events, peer) = UnixStream::pair().unwrap();
        events
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg(r#"INTERRUPT_FIXTURE_FD="$2" exec "$0" --exact a22_blocked_command_in_another_process --nocapture"#)
        .arg(std::env::current_exe().unwrap())
        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(OwnedFd::from(peer));
        (events, command)
    };
    #[cfg(windows)]
    let dir = tempfile::tempdir().unwrap();
    #[cfg(windows)]
    let events = dir.path().join("events");
    #[cfg(windows)]
    let mut command = {
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.args([
            "--exact",
            "a22_blocked_command_in_another_process",
            "--nocapture",
        ])
        .env("INTERRUPT_FIXTURE_FD", &events)
        .stdin(Stdio::piped())
        .stdout(Stdio::null());
        c
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let (mut child, mut channel) =
        Interrupt::spawn(&mut command, cancel.clone(), Command::spawn).unwrap();
    drop(command);
    assert!(channel.arm(17));
    let mut down = [0; 4];
    #[cfg(windows)]
    {
        let deadline = Instant::now() + Duration::from_secs(4);
        while std::fs::read(&events).unwrap_or_default().len() < 4 {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        down.copy_from_slice(&std::fs::read(&events).unwrap());
    }
    #[cfg(unix)]
    events.read_exact(&mut down).unwrap();
    assert_eq!(&down, b"down");
    cancel.store(true, Ordering::Release);
    let cleanup = channel.close();
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    let mut rest = Vec::new();
    #[cfg(windows)]
    rest.extend_from_slice(&std::fs::read(events).unwrap()[4..]);
    #[cfg(unix)]
    events.read_to_end(&mut rest).unwrap();
    assert_eq!(rest, b"up");
    assert_eq!(cleanup, Cleanup::Released { partial: true });
}

#[test]
fn a10_a22_interruption_releases_last_visited_point_once_and_rejects_replay() {
    let (parent, peer) = UnixStream::pair().unwrap();
    let listener = Listener::open(peer).unwrap();
    let mut channel = Interrupt::watch(parent, Arc::new(AtomicBool::new(false))).unwrap();
    assert!(channel.arm(7));
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut permit = listener.begin(7, deadline).unwrap();
    let mut events = vec![];
    let result = gesture(
        &mut permit,
        8,
        |index| {
            if index == 3 {
                Err("manual_takeover")
            } else {
                Ok(())
            }
        },
        |point, release| {
            events.push((point, release));
            Ok(())
        },
    );
    assert_eq!(result, Err("manual_takeover"));
    assert_eq!(events, [(0, false), (1, false), (2, false), (2, true)]);
    drop(permit);
    assert!(listener.begin(7, deadline).is_err());
    assert_eq!(channel.close(), Cleanup::Released { partial: true });
}

#[test]
fn a22_lost_release_or_mismatched_ack_never_claims_cleanup() {
    use std::io::{Read, Write};
    let (parent, peer) = UnixStream::pair().unwrap();
    let listener = Listener::open(peer).unwrap();
    let mut channel = Interrupt::watch(parent, Arc::new(AtomicBool::new(false))).unwrap();
    assert!(channel.arm(88));
    let mut permit = listener
        .begin(88, Instant::now() + Duration::from_secs(2))
        .unwrap();
    assert_eq!(
        gesture(
            &mut permit,
            0,
            |_| Ok(()),
            |_, release| if release { Err("lost") } else { Ok(()) }
        ),
        Err("lost")
    );
    drop(permit);
    assert_eq!(channel.close(), Cleanup::Unconfirmed);

    let (parent, mut peer) = UnixStream::pair().unwrap();
    let mut channel = Interrupt::watch(parent, Arc::new(AtomicBool::new(false))).unwrap();
    assert!(channel.arm(88));
    let responder = std::thread::spawn(move || {
        let mut id = [0u8; 8];
        peer.read_exact(&mut id).unwrap();
        assert_eq!(id, 88_u64.to_be_bytes());
        peer.write_all(&[0; 9]).unwrap();
    });
    assert_eq!(channel.close(), Cleanup::Unconfirmed);
    responder.join().unwrap();
}
