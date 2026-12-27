// One explicit request per preview. The helper never receives a repo, target,
// Scratchpad library or any other prompt. Edits invalidate the previous answer.
use super::*;
use controls::{ButtonKind, button, button_enabled, note};
use rune::{TextEdit, col, row};
use rune_kit::TextArea;
use std::{
    collections::BTreeMap,
    io::{self, Write},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

const FILE: &str = "transform-prompts.json";
const JIRA: &str = "Turn the text into a concise Jira issue. Give a summary, description and testable acceptance criteria. Use only facts supplied. Mark unknowns as open questions. Return plain text.";

struct Job {
    cancel: Arc<AtomicBool>,
    result: mpsc::Receiver<Option<String>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

fn request(source: &str, prompt: &str, cancel: &AtomicBool) -> io::Result<Option<String>> {
    let exe = std::env::current_exe()?.with_file_name("flow");
    let mut paths = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .collect::<Vec<_>>();
    for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
        paths.push(dir.into());
    }
    if cancel.load(Ordering::Acquire) {
        return Ok(None);
    }
    let mut child = Command::new(exe)
        .arg("desktop")
        .env(
            "PATH",
            std::env::join_paths(paths).map_err(io::Error::other)?,
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let data = serde_json::json!({"op":"rewrite","text":source,"prompt":prompt});
    let written = writeln!(child.stdin.take().unwrap(), "{data}");
    // Read before wait so large previews cannot fill the pipe. The helper owns
    // the provider process group and supervises cancellation and timeout.
    let stdout = child.stdout.take().unwrap();
    let reader =
        std::thread::spawn(move || serde_json::from_reader::<_, serde_json::Value>(stdout));
    while child.try_wait()?.is_none() {
        if cancel.load(Ordering::Acquire) || written.is_err() {
            // SAFETY: child is owned and unreaped. Its interrupt handler cancels the request.
            unsafe {
                libc::kill(child.id() as i32, libc::SIGTERM);
            }
            child.wait()?;
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let reply = reader.join().map_err(|_| io::Error::other("No reply"))??;
    Ok(reply["text"]
        .as_str()
        .filter(|_| reply["event"] == "preview")
        .map(str::to_owned))
}

unsafe extern "C" {
    fn flow_prompt_revision() -> u64;
}

fn revision() -> u64 {
    // SAFETY: both the editor and the sync file replacement run on the main thread.
    unsafe { flow_prompt_revision() }
}

#[derive(Default)]
pub(super) struct Prompts {
    revision: u64,
    saved: BTreeMap<String, String>,
    loaded: bool,
    blocked: bool,
    name: TextEdit,
    body: TextEdit,
    status: Option<&'static str>,
    deleting: Option<String>,
    submitted: Option<(String, String)>,
    preview: Option<String>,
    job: Option<Job>,
}

impl Prompts {
    pub(super) fn load(&mut self) {
        if self.loaded && self.revision == revision() {
            return;
        }
        self.revision = revision();
        match super::flow_writing::read(FILE) {
            Ok(saved) => {
                if self.loaded && self.saved != saved {
                    self.status =
                        Some("Saved prompts synced. Select a prompt to open its latest version.");
                    self.deleting = None;
                }
                self.saved = saved;
                self.loaded = true;
                self.blocked = false;
            }
            Err(_) => {
                self.blocked = true;
                self.loaded = false;
            }
        }
    }
    fn select(&mut self, name: &str, body: &str) {
        self.reset();
        self.name = TextEdit::new(name.to_string());
        self.body = TextEdit::new(body.to_string());
    }
    pub(super) fn reset(&mut self) {
        self.job = None;
        self.preview = None;
        self.submitted = None;
        self.status = None;
        self.deleting = None;
    }
    pub(super) fn result(&self, source: &str) -> String {
        self.preview
            .as_ref()
            .filter(|_| self.matches(source))
            .cloned()
            .unwrap_or_default()
    }
    fn matches(&self, source: &str) -> bool {
        self.submitted
            .as_ref()
            .is_some_and(|(s, p)| s == source && *p == self.body.text)
    }
    fn store(&mut self, remove: bool) {
        if self.revision != revision() {
            self.load();
            return;
        }
        if !self.loaded {
            return;
        }
        let name = self.name.text.trim().to_owned();
        if remove && self.deleting.as_deref() != Some(&name) {
            self.deleting = Some(name);
            return;
        }
        let mut next = self.saved.clone();
        if remove {
            next.remove(&name);
        } else {
            next.insert(name, self.body.text.clone());
        }
        if super::flow_writing::save(FILE, &next).is_err() {
            self.status = Some("Couldn’t save prompts on this Mac.");
            return;
        }
        self.saved = next;
        self.deleting = None;
        if remove {
            self.select("", "");
        }
        self.status = Some(if remove {
            "Prompt deleted."
        } else {
            "Prompt saved on this Mac."
        });
    }
    fn start(&mut self, source: &str, waker: Option<rune::Waker>) {
        self.reset();
        let source = source.to_owned();
        let prompt = self.body.text.clone();
        self.submitted = Some((source.clone(), prompt.clone()));
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.job = Some(Job {
            result: rx,
            cancel: cancel.clone(),
        });
        std::thread::spawn(move || {
            let _ = tx.send(request(&source, &prompt, &cancel).ok().flatten());
            if let Some(wake) = waker {
                wake();
            }
        });
    }
    pub(super) fn poll(&mut self, source: &str) -> bool {
        if self.revision != revision() {
            self.load();
            return true;
        }
        if self.submitted.is_some() && !self.matches(source) {
            self.reset();
            return true;
        }
        let Some(job) = &self.job else { return false };
        let reply = match job.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Ok(reply) => reply,
            Err(_) => None,
        };
        self.job = None;
        self.preview = reply;
        if self.preview.is_none() {
            self.status = Some(
                "No preview. Check Codex installation and sign-in, then retry. Your source is unchanged.",
            );
        }
        true
    }
}

pub(super) fn controls_view(ui: &Ui, p: Paint) -> El {
    let state = &ui.transform.prompts;
    let source = &ui.transform.source.text;
    let name = state.name.text.trim();
    let valid = !state.body.text.trim().is_empty() && state.body.text.len() <= 8192;
    let exists = state.saved.contains_key(name);
    let can_save = state.loaded
        && valid
        && !name.is_empty()
        && name.chars().count() <= 48
        && !name.contains(char::is_control);
    let presets = row()
        .key("presets")
        .gap(6.0)
        .flex_wrap()
        .child(button(
            p,
            "new-prompt",
            "New prompt",
            ButtonKind::Secondary,
            |ui, _| ui.transform.prompts.select("", ""),
        ))
        .child(button(
            p,
            "jira-template",
            "Jira preset",
            ButtonKind::Secondary,
            |ui, _| ui.transform.prompts.select("Jira", JIRA),
        ))
        .children(state.saved.keys().enumerate().map(|(index, label)| {
            let key = label.clone();
            button(
                p,
                &format!("preset-{index}"),
                label,
                if label == name {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                },
                move |ui, _| {
                    let state = &mut ui.transform.prompts;
                    if let Some(body) = state.saved.get(&key).cloned() {
                        state.select(&key, &body);
                    }
                },
            )
        }));
    let title = TextArea::new(&state.name)
        .placeholder("Prompt name")
        .rows(1)
        .width(None)
        .on_edit(|ui: &mut Ui| &mut ui.transform.prompts.name)
        .build(p.k)
        .key("prompt-name");
    let body = TextArea::new(&state.body)
        .placeholder("Rewrite instructions…")
        .rows(3)
        .width(None)
        .return_inserts_newline(true)
        .on_edit(|ui: &mut Ui| &mut ui.transform.prompts.body)
        .build(p.k)
        .key("prompt-body");
    let actions = row()
        .key("prompt-actions")
        .gap(8.0)
        .flex_wrap()
        .child(button_enabled(
            p,
            "save-prompt",
            if exists {
                "Update prompt"
            } else {
                "Save prompt"
            },
            ButtonKind::Secondary,
            can_save,
            |ui, _| ui.transform.prompts.store(false),
        ))
        .children(exists.then(|| {
            button(
                p,
                "delete-prompt",
                if state.deleting.as_deref() == Some(name) {
                    "Confirm delete"
                } else {
                    "Delete prompt"
                },
                ButtonKind::Danger,
                |ui, _| ui.transform.prompts.store(true),
            )
        }))
        .child(if state.job.is_some() {
            button(
                p,
                "cancel-preview",
                "Cancel preview",
                ButtonKind::Secondary,
                |ui, _| ui.transform.prompts.reset(),
            )
        } else {
            button_enabled(
                p,
                "run-prompt",
                "Preview with Codex",
                ButtonKind::Primary,
                valid && !source.trim().is_empty() && source.len() <= 48 * 1024 && ui.live(),
                |ui, _| {
                    ui.transform
                        .prompts
                        .start(&ui.transform.source.text, ui.modes.waker.clone());
                },
            )
        });
    let hint = if state.blocked {
        "Couldn’t load saved prompts. The file is unchanged."
    } else if state.job.is_some() {
        "Creating a preview…"
    } else if state.body.text.len() > 8192 || source.len() > 48 * 1024 {
        "Use up to 8 KB of instructions and 48 KB of text."
    } else {
        state.status.unwrap_or("Prompts stay on this Mac.")
    };
    col()
        .key("prompts")
        .gap(8.0)
        .child(presets)
        .child(title)
        .child(body)
        .child(note(
            "disclosure",
            "Preview sends your text and instructions to Codex. Nothing is posted to Jira.",
            p.muted(),
        ))
        .child(note("prompt-status", hint, p.muted()))
        .child(actions)
}
