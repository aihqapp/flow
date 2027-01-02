//! Private desktop protocol. The interrupt socket carries no authority.
use super::{
    session::{Mode, Options, Port, Session},
    *,
};
use crate::{
    computer::{browser, history, native, planner},
    desktop,
};
use anyhow::{Context, bail, ensure};
use serde_json::{Value, json};
use std::{
    io::{BufRead, Read},
    path::PathBuf,
    sync::{
        Mutex,
        atomic::Ordering,
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    Applications {
        protocol: u8,
        review_mode: Mode,
        #[serde(default)]
        conversation: bool,
        text: String,
    },
    Start {
        protocol: u8,
        review_mode: Mode,
        #[serde(default)]
        conversation: bool,
        #[serde(default)]
        local_vision: bool,
        window_id: Option<u64>,
        pid: u32,
        text: String,
        provider: String,
        vision: bool,
        allow_switch: bool,
        controller: PathBuf,
        identity: String,
    },
    Computer {
        protocol: u8,
        review_mode: Mode,
        #[serde(default)]
        conversation: bool,
        window_id: Option<u64>,
        pid: u32,
        text: String,
        controller: PathBuf,
        identity: String,
    },
    Browser {
        protocol: u8,
        review_mode: Mode,
        #[serde(default)]
        conversation: bool,
        #[serde(default)]
        local_vision: bool,
        text: String,
        provider: String,
    },
}
#[derive(Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Command {
    Decide {
        session: String,
        revision: u64,
        prompt: String,
        token: String,
        decision: String,
    },
    Answer {
        session: String,
        revision: u64,
        prompt: String,
        token: String,
        text: String,
    },
    Pause {
        session: String,
        revision: u64,
    },
    Resume {
        review_mode: Option<Mode>,
        session: String,
        revision: u64,
    },
    Replan {
        review_mode: Option<Mode>,
        session: String,
        revision: u64,
        text: String,
    },
    Cancel,
}
struct Desktop {
    rx: Receiver<Command>,
    control: Option<Command>,
    signal: Receiver<bool>,
    revision: u64,
    session: String,
    stop: Arc<AtomicBool>,
    active: Arc<Mutex<Option<Arc<AtomicBool>>>>,
}
impl Desktop {
    fn open(stop: Arc<AtomicBool>) -> Result<Self> {
        let signal = monitor(stop.clone())?;
        let (tx, rx) = mpsc::sync_channel(8);
        let active = Arc::new(Mutex::new(Some(stop.clone())));
        let flag = active.clone();
        thread::Builder::new().spawn(move || {
            let stdin = std::io::stdin();
            let mut input = stdin.lock();
            loop {
                let mut line = vec![];
                if input
                    .by_ref()
                    .take(65537)
                    .read_until(b'\n', &mut line)
                    .is_err()
                    || line.len() > 65536
                    || line.last() != Some(&b'\n')
                {
                    break;
                }
                let Ok(command) = serde_json::from_slice::<Command>(&line) else {
                    break;
                };
                if matches!(
                    command,
                    Command::Pause { .. } | Command::Replan { .. } | Command::Cancel
                ) && let Some(stop) = &*flag.lock().unwrap()
                {
                    stop.store(true, Ordering::Release);
                }
                if tx.try_send(command).is_err() {
                    break;
                }
            }
            if let Some(stop) = flag.lock().unwrap().take() {
                stop.store(true, Ordering::Release);
            }
        })?;
        Ok(Self {
            rx,
            signal,
            control: None,
            revision: 0,
            session: String::new(),
            stop,
            active,
        })
    }
    fn rearm(&mut self) -> Result<()> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| anyhow::anyhow!("Desktop disconnected."))?;
        ensure!(
            active.is_some() && self.stop.load(Ordering::Acquire),
            "No interrupted revision."
        );
        // Never clear a previous revision's flag. Issued permits retain
        // that flag forever, even while a new review is being prepared.
        self.stop = Arc::new(AtomicBool::new(false));
        *active = Some(self.stop.clone());
        self.signal = monitor(self.stop.clone())?;
        Ok(())
    }
    fn receive(&mut self, deadline: Instant) -> Result<Option<Value>> {
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match self
                .rx
                .recv_timeout(remaining.min(Duration::from_millis(25)))
            {
                Ok(cmd @ (Command::Pause { .. } | Command::Replan { .. } | Command::Cancel)) => {
                    self.control = Some(cmd);
                    bail!("Task interrupted.")
                }
                Ok(c @ (Command::Decide { .. } | Command::Answer { .. })) => {
                    let v = serde_json::to_value(c)?;
                    history::input(&v.to_string())?;
                    return Ok(Some(v));
                }
                Ok(_) => bail!("Unexpected task decision."),
                Err(RecvTimeoutError::Disconnected) => bail!("Desktop disconnected."),
                Err(RecvTimeoutError::Timeout) => ensure!(
                    !self.stop.load(Ordering::Acquire) && !crate::interrupted(),
                    "Interrupted."
                ),
            }
        }
        Ok(None)
    }
}
impl Port for Desktop {
    fn event(&mut self, event: Value) -> Result<()> {
        self.session = event["session"]
            .as_str()
            .context("Missing session.")?
            .into();
        self.revision = event["revision"].as_u64().context("Missing revision.")?;
        desktop::send(event)
    }
    fn decision(&mut self, deadline: Instant) -> Result<Value> {
        self.receive(deadline)?.context("Review expired.")
    }
    fn wait(&mut self, d: Duration) -> Result<()> {
        ensure!(
            self.receive(Instant::now() + d)?.is_none(),
            "Unexpected decision."
        );
        Ok(())
    }
    fn planner_label(&mut self, provider: &str, image: bool) -> Result<String> {
        crate::providers::check_planner(provider, image)?;
        Ok(crate::providers::planner_label(provider))
    }
    fn plan(
        &mut self,
        provider: &str,
        goal: &str,
        context: &Value,
        image: Option<&str>,
        interrupt: &Arc<AtomicBool>,
    ) -> Result<String> {
        planner::proposal(
            provider,
            goal,
            context,
            compiler::proposal_format(goal, context),
            image,
            interrupt,
        )
    }
}

pub(crate) fn run(line: &str) -> Result<Value> {
    // Capture before parsing, controller startup, browser launch and any
    // observation. A takeover during setup must invalidate silent decisions.
    let mut origin = InputStamp::now();
    let req: Request = serde_json::from_str(line)
        .ok()
        .context("Invalid v2 task.")?;
    let mut io = Desktop::open(Arc::new(AtomicBool::new(false)))?;
    let (mut opts, target, kind) = match req {
        Request::Applications {
            protocol: 2,
            review_mode,
            conversation,
            text,
        } => (
            Options {
                mode: review_mode,
                conversation,
                image: false,
                allow_switch: false,
                vision: false,
                buttons: false,
                provider: "offline".into(),
                goal: text,
            },
            None,
            "applications",
        ),
        Request::Start {
            protocol: 2,
            review_mode,
            conversation,
            local_vision,
            pid,
            text,
            provider,
            controller,
            identity,
            window_id,
            vision,
            allow_switch,
        } => (
            Options {
                mode: review_mode,
                conversation,
                image: vision,
                allow_switch,
                vision: local_vision,
                buttons: false,
                provider,
                goal: text,
            },
            Some((controller, identity, pid, window_id)),
            "start",
        ),
        Request::Computer {
            protocol: 2,
            review_mode,
            conversation,
            pid,
            text,
            controller,
            identity,
            window_id,
        } => (
            Options {
                mode: review_mode,
                conversation,
                vision: false,
                allow_switch: false,
                image: false,
                buttons: true,
                provider: "offline".into(),
                goal: text,
            },
            Some((controller, identity, pid, window_id)),
            "computer",
        ),
        Request::Browser {
            protocol: 2,
            review_mode,
            conversation,
            local_vision,
            text,
            provider,
        } => (
            Options {
                mode: review_mode,
                conversation,
                vision: local_vision,
                allow_switch: false,
                image: false,
                buttons: false,
                provider,
                goal: text,
            },
            None,
            "browser",
        ),
        _ => bail!("Unsupported task protocol."),
    };
    let applications = kind == "applications";
    history::begin(if applications { "start" } else { kind }, "")?;
    let mut revision = 1;
    let mut saved = session::Continuation::default();
    let id = super::super::runtime::nonce()?;
    let end = Instant::now() + Duration::from_secs(1800);
    let mut tab: Option<browser::Planned> = None;
    loop {
        ensure!(
            !opts.conversation || opts.mode == Mode::Action,
            "Conversation requires effect review."
        );
        let stop = io.stop.clone();
        let mut controller = None;
        let mut launcher;
        let adapter: &mut dyn Adapter = if applications {
            launcher = apps::Applications::new(&opts.goal);
            &mut launcher
        } else if let Some((path, identity, pid, window)) = &target {
            let (path, _) = desktop::controller_identity(path, Some(identity))?;
            let (pid, window) = if let Some((p, w)) = saved.switched_to {
                opts.vision = false;
                opts.image = false;
                (p, Some(w))
            } else {
                (*pid, *window)
            };
            controller.insert(
                native::Planned::open(&path, pid, window, opts.buttons, stop.clone())?
                    .allow_switch(opts.allow_switch),
            )
        } else if let Some(ref mut browser) = tab {
            browser.resume(stop.clone())?;
            browser
        } else {
            tab.insert(browser::Planned::open(stop.clone())?)
        };
        if opts.conversation {
            io.hardware(origin)?;
        }
        let mut session =
            Session::with_origin(&mut io, adapter, opts.clone(), stop.clone(), origin)?;
        session.id = id.clone();
        session.revision = revision;
        session.deadline = end;
        session.saved = saved;
        let result = if applications {
            session.run_applications()
        } else {
            session.run()
        };
        let attempted = session.attempted;
        revision = session.revision;
        saved = std::mem::take(&mut session.saved);
        let total = session.total;
        let mut receipts = saved.receipts.clone();
        if attempted {
            receipts.push(json!({"ordinal":receipts.len()+1,"outcome":"uncertain"}));
        }
        drop(session);
        drop(controller);
        if stop.load(Ordering::Acquire) {
            // A single task owns this connected socket. Reply only after
            // teardown. Never infer a release from termination or elapsed time.
            let byte: u8 = if attempted {
                b'U'
            } else if saved.ledger.is_empty() {
                b'N'
            } else {
                b'R'
            };
            // SAFETY: the same connected endpoint verified by monitor, and
            // one initialized byte valid for the entire synchronous send.
            #[cfg(windows)]
            {
                use std::io::Write;
                crate::local_pipe::Endpoint::stderr()?.write_all(&[byte])?;
            }
            #[cfg(unix)]
            unsafe {
                libc::send(2, (&byte as *const u8).cast(), 1, libc::MSG_DONTWAIT);
            }
        }
        if let Ok(event) = result {
            return Ok(event);
        }
        let error = result.unwrap_err();
        if stop.load(Ordering::Acquire) && !attempted && (receipts.is_empty() || saved.pending()) {
            // A byte revokes immediately. Only a matching, separately framed
            // command may pause. EOF, missing signal or a late token ends work.
            let command = io
                .control
                .take()
                .or_else(|| io.rx.recv_timeout(Duration::from_millis(200)).ok());
            if matches!(
                command,
                Some(Command::Pause { .. } | Command::Replan { .. })
            ) && io.signal.recv_timeout(Duration::from_millis(200)).ok() == Some(true)
            {
                let command = match command {
                    Some(Command::Pause {
                        session,
                        revision: r,
                    }) if session == id && r == revision => {
                        desktop::send(
                            json!({"event":"progress","session":id,"revision":revision,"paused":true,"total":total,"receipts":receipts,"text":"Paused. Review again to resume."}),
                        )?;
                        let pause_end = end.min(Instant::now() + Duration::from_secs(300));
                        io.rx
                            .recv_timeout(pause_end.saturating_duration_since(Instant::now()))
                            .ok()
                    }
                    Some(cmd @ Command::Replan { .. }) => Some(cmd),
                    _ => None,
                };
                match command {
                    Some(Command::Resume {
                        session,
                        revision: r,
                        review_mode,
                    }) if session == id && revision == r => {
                        opts.mode = review_mode.unwrap_or(opts.mode);
                    }
                    Some(Command::Replan {
                        session,
                        revision: r,
                        text,
                        review_mode,
                    }) if session == id && revision == r => {
                        opts.mode = review_mode.unwrap_or(opts.mode);
                        saved.edited();
                        opts.goal = text
                    }
                    _ => {
                        return Ok(
                            json!({"session":id,"revision":revision,"total":total,"event":"cancelled","text":"Task stopped.","outcome":"cancelled","receipts":receipts}),
                        );
                    }
                }
                // Observer continuity ends when the adapter closes. Never carry
                // disclosure authority across that gap, even for the same title.
                origin = InputStamp::now();
                saved.disclosure = None;
                revision += 1;
                io.rearm()?;
                continue;
            }
        }
        let cancelled = stop.load(Ordering::Acquire) && !attempted;
        let mut event = json!({"session":id,"revision":revision,"total":total,"event":if cancelled{"cancelled"}else{"error"},"text":format!("{} steps recorded. {error}",receipts.len()),
            "outcome":if attempted{"uncertain"}else if cancelled{"cancelled"}else{"blocked"},"receipts":receipts});
        if applications
            && !attempted
            && !cancelled
            && receipts.is_empty()
            && let Some(apps::Unresolved(name)) = error.downcast_ref()
        {
            event["unresolved_app"] = json!(name);
        }
        return Ok(event);
    }
}

fn monitor(stop: Arc<AtomicBool>) -> Result<Receiver<bool>> {
    let (tx, rx) = mpsc::sync_channel(1);
    // Swift passes a connected socketpair endpoint, never a pathname or PID.
    // SAFETY: duplicate the descriptor before taking ownership of the duplicate.
    #[cfg(windows)]
    let mut channel = crate::local_pipe::Endpoint::stderr()?;
    #[cfg(unix)]
    let mut channel = {
        use std::os::{fd::FromRawFd, unix::net::UnixStream};
        let fd = unsafe { libc::fcntl(2, libc::F_DUPFD_CLOEXEC, 3) };
        ensure!(fd >= 0, "No interrupt channel.");
        let channel = unsafe { UnixStream::from_raw_fd(fd) };
        channel
            .peer_addr()
            .context("This helper needs a matched desktop.")?;
        channel
    };
    let flag = stop.clone();
    thread::Builder::new().spawn(move || {
        let mut byte = [0u8; 1];
        let signal = channel.read_exact(&mut byte).is_ok() && byte == *b"!";
        flag.store(true, Ordering::Release);
        let _ = tx.send(signal);
    })?;
    Ok(rx)
}
