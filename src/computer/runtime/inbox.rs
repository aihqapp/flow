//! stdin stays responsive while planning, waiting for a control or verifying an effect.
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{
    io::{self, BufRead, Read},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum Command {
    Approve {
        token: String,
    },
    Deny {
        token: String,
    },
    Answer {
        token: String,
        text: String,
    },
    Pause,
    Resume {
        #[serde(default)]
        text: String,
    },
    Replan {
        text: String,
    },
    Cancel,
}

pub(crate) struct Inbox {
    rx: Receiver<(Command, String)>,
    started: Instant,
    limit: Option<Duration>,
}

impl Inbox {
    pub fn open(limit: Option<Duration>) -> Self {
        let (tx, rx) = mpsc::sync_channel(8);
        thread::spawn(move || {
            let stdin = io::stdin();
            let mut input = stdin.lock();
            loop {
                let mut line = Vec::new();
                if input
                    .by_ref()
                    .take(65537)
                    .read_until(b'\n', &mut line)
                    .is_err()
                    || line.last() != Some(&b'\n')
                {
                    break;
                }
                let Ok(cmd) = serde_json::from_slice::<Command>(&line) else {
                    break;
                };
                // The reader must keep accepting Stop even while the main
                // thread is flushing a prior approval to the journal.
                let stop = matches!(cmd, Command::Cancel);
                let Ok(raw) = String::from_utf8(line) else {
                    break;
                };
                if tx.send((cmd, raw)).is_err() || stop {
                    break;
                }
            }
        });
        Self {
            rx,
            started: Instant::now(),
            limit,
        }
    }

    pub fn poll(&self, duration: Duration) -> Result<Option<Command>> {
        let begin = Instant::now();
        loop {
            if crate::interrupted() {
                return Ok(Some(Command::Cancel));
            }
            ensure!(
                self.limit.is_none_or(|d| self.started.elapsed() < d),
                "Task expired. Review a new task."
            );
            let timeout = duration
                .saturating_sub(begin.elapsed())
                .min(Duration::from_millis(40));
            match self.rx.recv_timeout(timeout) {
                // Cancellation is recorded by the terminal event. Never
                // wait for disk I/O before interrupting a worker.
                Ok((Command::Cancel, _)) => return Ok(Some(Command::Cancel)),
                Ok((cmd, line)) => {
                    crate::computer::history::input(&line)?;
                    return Ok(Some(cmd));
                }
                Err(RecvTimeoutError::Disconnected) => return Ok(Some(Command::Cancel)),
                Err(RecvTimeoutError::Timeout) if begin.elapsed() >= duration => return Ok(None),
                _ => {}
            }
        }
    }

    pub fn decision(&self) -> Result<Command> {
        self.poll(Duration::from_secs(300))?
            .context("Review expired. Start a new task.")
    }

    pub fn during<T: Send>(
        &self,
        work: impl FnOnce(&Arc<AtomicBool>) -> Result<T> + Send,
    ) -> Result<Result<T, Command>> {
        if let Some(cmd) = self.poll(Duration::ZERO)? {
            return Ok(Err(cmd));
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        thread::scope(|scope| {
            let worker = scope.spawn(|| work(&cancelled));
            while !worker.is_finished() {
                let next = self.poll(Duration::from_millis(30));
                if !matches!(next, Ok(None)) {
                    cancelled.store(true, Ordering::Release);
                    if let Some(cmd) = next? {
                        return Ok(Err(cmd));
                    }
                }
            }
            if let Some(cmd) = self.poll(Duration::ZERO)? {
                return Ok(Err(cmd));
            }
            Ok(Ok(worker
                .join()
                .map_err(|_| anyhow::anyhow!("Planner stopped."))??))
        })
    }
}
