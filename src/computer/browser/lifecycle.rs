//! Continuously account for changes to the only tab in a planned task. This
//! lock protects counters and metadata only. Never hold it across a CDP call.
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

#[derive(Clone, Default)]
pub(super) struct Monitor(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    lost: bool,
    pin: Option<Pin>,
}

struct Pin {
    target: String,
    session: String,
    frame: String,
    url: String,
    context: Option<u64>,
    generation: u64,
    editor_loader: Option<(String, Editor)>,
    expected: Option<Transition>,
    post: Option<Post>,
    deadline: Option<Instant>,
    interrupt: Arc<AtomicBool>,
}

struct Transition {
    destination: String,
    started: bool,
    committed: bool,
}

// Independent browser evidence. A DOM message or a service worker's synthetic
// JSON must never prove that the reviewed request reached the destination.
struct Post {
    action: String,
    request: Option<String>,
    verified: bool,
}

impl Monitor {
    fn state(&self) -> Result<MutexGuard<'_, State>> {
        let s = self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("Browser observer failed."))?;
        ensure!(
            !s.lost,
            "Browser target changed or observation interrupted."
        );
        Ok(s)
    }

    pub(super) fn pin(
        &self,
        target: &str,
        session: &str,
        frame: &str,
        interrupt: Arc<AtomicBool>,
    ) -> Result<()> {
        let mut s = self.state()?;
        ensure!(
            s.pin.is_none() && !target.is_empty() && !session.is_empty() && !frame.is_empty(),
            "Browser target unavailable."
        );
        s.pin = Some(Pin {
            target: target.into(),
            session: session.into(),
            frame: frame.into(),
            url: "about:blank".into(),
            context: None,
            generation: 1,
            editor_loader: None,
            expected: None,
            post: None,
            deadline: None,
            interrupt,
        });
        Ok(())
    }

    pub(super) fn disconnected(&self) {
        if let Ok(mut s) = self.0.lock() {
            s.lost = true;
        }
    }

    pub(super) fn event(&self, message: &Value) {
        if let Ok(mut s) = self.0.lock()
            && let Some(pin) = s.pin.as_mut()
            && !pin.accepts(message)
        {
            // Sticky. A matching snapshot later never restores authority.
            s.lost = true;
        }
    }

    pub(super) fn check(&self) -> Result<Option<Instant>> {
        let s = self.state()?;
        let Some(pin) = &s.pin else {
            return Ok(None);
        };
        ensure!(
            !pin.interrupt.load(Ordering::Acquire)
                && pin.deadline.is_none_or(|end| Instant::now() < end),
            "Browser task interrupted or expired."
        );
        Ok(pin.deadline)
    }

    fn change<T>(&self, f: impl FnOnce(&mut Pin) -> Result<T>) -> Result<T> {
        let mut s = self.state()?;
        let pin = s.pin.as_mut().context("Missing browser observer.")?;
        f(pin)
    }

    pub(super) fn deadline(&self, end: Instant) -> Result<()> {
        self.change(|pin| {
            pin.deadline = Some(end);
            Ok(())
        })
    }

    /// The reader keeps consuming lifecycle events throughout a pause.
    /// Only replace the cancellation generation, never the document pin.
    pub(super) fn resume(&self, next: Arc<AtomicBool>) -> Result<()> {
        self.change(|pin| {
            ensure!(
                pin.interrupt.load(Ordering::Acquire)
                    && !Arc::ptr_eq(&pin.interrupt, &next)
                    && !next.load(Ordering::Acquire)
                    && pin.expected.is_none()
                    && pin.post.is_none()
                    && pin.context.is_some(),
                "Cannot resume this browser document."
            );
            pin.interrupt = next;
            pin.deadline = None;
            Ok(())
        })
    }

    pub(super) fn expect(&self, generation: u64, destination: &str) -> Result<()> {
        self.change(|pin| {
            ensure!(
                pin.expected.is_none() && pin.post.is_none() && generation == pin.generation,
                "Expired browser target."
            );
            pin.expected = Some(Transition {
                destination: destination.into(),
                started: false,
                committed: false,
            });
            Ok(())
        })
    }

    pub(super) fn expect_post(&self, generation: u64, action: &str) -> Result<()> {
        self.change(|pin| {
            ensure!(
                pin.expected.is_none() && pin.post.is_none() && generation == pin.generation,
                "Expired form binding."
            );
            pin.post = Some(Post {
                action: action.into(),
                request: None,
                verified: false,
            });
            Ok(())
        })
    }

    pub(super) fn post_verified(&self) -> bool {
        self.change(|pin| Ok(pin.post.take().is_some_and(|post| post.verified)))
            .unwrap_or(false)
    }

    /// Acknowledged navigation can still be waiting for its committed frame.
    pub(super) fn ready(&self) -> Result<bool> {
        self.change(|pin| Ok(pin.expected.as_ref().is_none_or(|e| e.committed)))
    }

    /// Only the browser's response for this exact loader can establish that
    /// the only possible script is the independently reviewed editor module.
    /// Never consult an in-page meta tag or a server-provided capability flag.
    pub(super) fn editor_document(&self, loader: &str) -> Result<Option<Editor>> {
        self.change(|pin| {
            Ok(pin
                .editor_loader
                .as_ref()
                .filter(|(id, _)| id == loader)
                .map(|(_, editor)| *editor))
        })
    }

    pub(super) fn bind(&self, frame: &str, url: &str, context: u64) -> Result<u64> {
        self.change(|pin| {
            ensure!(
                pin.frame == frame && pin.url == url,
                "Browser document changed."
            );
            if let Some(expected) = pin.expected.take() {
                ensure!(
                    expected.committed && expected.destination == url,
                    "Unexpected browser destination."
                );
            } else {
                ensure!(
                    pin.context.is_none_or(|v| v == context),
                    "Page world replaced."
                );
            }
            pin.context = Some(context);
            Ok(pin.generation)
        })
    }
}

impl Pin {
    fn accepts(&mut self, event: &Value) -> bool {
        let p = &event["params"];
        let method = event["method"].as_str().unwrap_or("");
        // Target discovery events are sent on the root session.
        match method {
            "Target.targetCreated" | "Target.targetInfoChanged" => {
                let item = &p["targetInfo"];
                if item["type"] != "page" {
                    return true;
                }
                if item["targetId"] != self.target {
                    return false;
                }
                return item["url"] == self.url
                    || self
                        .expected
                        .as_ref()
                        .is_some_and(|e| item["url"] == e.destination);
            }
            "Target.detachedFromTarget" | "Target.targetDestroyed" | "Target.targetCrashed" => {
                return p["sessionId"] != self.session && p["targetId"] != self.target;
            }
            _ => (),
        }
        if event["sessionId"] != self.session {
            return !event["sessionId"].is_null();
        }
        if let Some(post) = &mut self.post {
            let id = p["requestId"].as_str();
            if method == "Network.requestWillBeSent" && p["request"]["url"] == post.action {
                if post.request.is_some()
                    || id.is_none_or(str::is_empty)
                    || p["frameId"] != self.frame
                    || p["type"] != "Fetch"
                    || p["request"]["method"] != "POST"
                    || p["request"]["hasPostData"] != true
                    || !p["redirectResponse"].is_null()
                {
                    return false;
                }
                post.request = id.map(str::to_owned);
            } else if id.is_some() && id == post.request.as_deref() {
                match method {
                    "Network.requestWillBeSent"
                    | "Network.loadingFailed"
                    | "Network.requestServedFromCache" => return false,
                    "Network.responseReceived" => {
                        let r = &p["response"];
                        if post.verified
                            || p["frameId"] != self.frame
                            || p["type"] != "Fetch"
                            || r["url"] != post.action
                            || !(r["status"] == 200 || r["status"] == 201)
                            || r["securityState"] != "secure"
                            || r["fromServiceWorker"] != false
                            || r["fromDiskCache"] != false
                            || r["mimeType"] != "application/json"
                        {
                            return false;
                        }
                        post.verified = true;
                    }
                    _ => (),
                }
            }
        }
        match method {
            "Inspector.detached"
            | "Inspector.targetCrashed"
            | "Page.windowOpen"
            | "Page.javascriptDialogOpening"
            | "Page.documentOpened" => false,
            "Page.frameDetached" => p["frameId"] != self.frame,
            "Runtime.executionContextsCleared" => self.expected.is_some(),
            "Runtime.executionContextDestroyed" => {
                self.context
                    .is_none_or(|ctx| p["executionContextId"] != ctx)
                    || self.expected.is_some()
            }
            "Network.requestWillBeSent"
                if p["type"] == "Document" && p["frameId"] == self.frame =>
            {
                self.editor_loader = None;
                self.expected.as_ref().is_some_and(|e| {
                    !e.committed
                        && p["redirectResponse"].is_null()
                        && p["request"]["url"] == e.destination.split('#').next().unwrap_or("")
                })
            }
            "Network.responseReceived" if p["type"] == "Document" && p["frameId"] == self.frame => {
                let response = &p["response"];
                self.editor_loader = p["loaderId"]
                    .as_str()
                    .filter(|id| {
                        !id.is_empty()
                            && self
                                .expected
                                .as_ref()
                                .is_some_and(|e| !e.committed && response["url"] == e.destination)
                    })
                    .and_then(|id| editor_html(response).map(|kind| (id.to_owned(), kind)));
                true
            }
            "Page.frameStartedNavigating" | "Page.frameRequestedNavigation"
                if p["frameId"] == self.frame =>
            {
                let Some(e) = self.expected.as_mut() else {
                    return false;
                };
                if e.committed || p["url"] != e.destination {
                    return false;
                }
                if method == "Page.frameStartedNavigating" {
                    if e.started {
                        return false;
                    }
                    e.started = true;
                }
                true
            }
            "Page.frameNavigated" if p["frame"]["parentId"].is_null() => self.commit(&p["frame"]),
            "Page.navigatedWithinDocument" if p["frameId"] == self.frame => self.commit(p),
            _ => true,
        }
    }

    fn commit(&mut self, frame: &Value) -> bool {
        let Some(expected) = &mut self.expected else {
            return false;
        };
        let id = frame["id"].as_str().or_else(|| frame["frameId"].as_str());
        let Some(url) = frame["url"].as_str() else {
            return false;
        };
        let url = format!("{url}{}", frame["urlFragment"].as_str().unwrap_or(""));
        if id != Some(&self.frame) || expected.committed || url != expected.destination {
            return false;
        }
        expected.committed = true;
        self.generation += 1;
        self.url = url;
        self.context = None;
        true
    }
}

// Pin the page-loaded components in editor/. The browser enforces
// this exact source hash. Flow never injects the component into a website.
pub(super) const EDITOR_HASH: &str = "'sha256-dJDY5iQ7mgoWoIIApCKwDR3z0KEB8zoBD0avZQim4kU='";

pub(super) const RASTER_HASH: &str = "'sha256-6c6WMrTyBcDqFgs5kHFsVWK7R8JxWSkFfYMEKueG7X8='";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Editor {
    Vector,
    Raster,
}

fn editor_html(response: &Value) -> Option<Editor> {
    if response["status"] != 200
        || response["mimeType"] != "text/html"
        || response["fromServiceWorker"] != false
        || response["fromDiskCache"] != false
    {
        return None;
    }
    let headers = response["headers"].as_object()?;
    let mut policies = headers
        .iter()
        .filter(|(key, _)| key.eq_ignore_ascii_case("content-security-policy"));
    let policy = policies.next()?.1.as_str()?;
    if policies.next().is_some() || !policy.is_ascii() || policy.contains(['\r', '\n', ',']) {
        return None;
    }
    // A conservative subset of CSP. No external content, extra scripts, page
    // stylesheets, violation reporting, or overrides of default-src.
    let (mut deny, mut editor) = (false, None);
    for directive in policy.split(';') {
        let mut tokens = directive.split_ascii_whitespace();
        let Some(name) = tokens.next() else { continue };
        match (name, tokens.next(), tokens.next()) {
            ("default-src", Some("'none'"), None) if !deny => deny = true,
            ("script-src", Some(EDITOR_HASH), None) if editor.is_none() => {
                editor = Some(Editor::Vector)
            }
            ("script-src", Some(RASTER_HASH), None) if editor.is_none() => {
                editor = Some(Editor::Raster)
            }
            ("style-src-attr", Some("'unsafe-inline'"), None)
            | (
                "base-uri" | "form-action" | "frame-ancestors" | "object-src",
                Some("'none'"),
                None,
            ) => (),
            _ => return None,
        }
    }
    editor.filter(|_| deny)
}
