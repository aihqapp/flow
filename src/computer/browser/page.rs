use super::{pipe::Pipe, valid_url};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    thread,
    time::{Duration, Instant},
};

pub(super) struct Browser {
    pub(super) pipe: Pipe,
    pub(super) target: String,
    pub(super) session: String,
    order: Vec<String>,
}

#[derive(Clone, PartialEq)]
pub(super) struct Page {
    pub tabs: Vec<Value>,
    pub current: usize,
    pub loader: String,
    pub context: u64,
    pub dom: Value,
    pub back: Value,
    pub forward: Value,
}

impl Page {
    pub fn controls(&self) -> &[Value] {
        self.dom["outline"].as_array().unwrap()
    }
    pub fn url(&self) -> &str {
        self.dom["url"].as_str().unwrap()
    }
    pub fn caption(&self) -> String {
        format!(
            "Tab {} · {}\n{}",
            self.current + 1,
            self.dom["title"],
            self.url()
        )
    }
    pub fn tab_list(&self) -> String {
        self.tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                format!(
                    "{}{} · {} · {}",
                    i + 1,
                    if i == self.current { " (selected)" } else { "" },
                    t["title"],
                    t["url"]
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn resolve(&self, name: &str) -> Result<&Value> {
        ensure!(!name.trim().is_empty(), "Choose a control name or number.");
        let mut matches = self.controls().iter().filter(|c| {
            c["enabled"] == true
                && (if name.starts_with('#') {
                    c["ref"] == name
                } else {
                    c["name"]
                        .as_str()
                        .is_some_and(|n| n.eq_ignore_ascii_case(name))
                })
        });
        let node = matches
            .next()
            .context("No enabled control matches. Try Show controls.")?;
        ensure!(
            matches.next().is_none(),
            "Several controls match. Use the number from Show controls."
        );
        Ok(node)
    }
}

fn allowed(tab: &Value) -> Result<()> {
    let url = tab["url"].as_str().context("Missing browser address")?;
    let title = tab["title"].as_str().context("Missing browser title")?;
    ensure!(
        url == "about:blank" || valid_url(url),
        "Unsupported or protected browser address."
    );
    ensure!(
        title.len() <= 2048 && !crate::privacy::blocked("Browser", "", title),
        "Privacy Shield blocked a browser tab."
    );
    Ok(())
}

pub(super) fn screen(dom: &mut Value) -> Result<()> {
    let fields = ["text", "selection", "tables"];
    let serialized = dom.to_string();
    ensure!(
        dom["blocked"] != true
            && !crate::privacy::sensitive(&serialized)
            && !fields
                .iter()
                .any(|key| dom[key].as_str().is_some_and(crate::privacy::sensitive)),
        "Privacy Shield blocked protected browser content."
    );
    ensure!(
        dom["outline"].is_array() && serialized.len() < 300_000,
        "Page exceeds browser limits."
    );
    allowed(dom)?;
    // Truncate only after checking each complete field. A credential
    // crossing a display boundary must never reach a readout or model.
    dom["truncated"] = json!(
        dom.get("truncated").is_some_and(|flag| flag != false)
            || dom["text"]
                .as_str()
                .is_some_and(|s| s.chars().count() > 40_000)
    );
    for (field, limit) in fields.into_iter().zip([40_000, 8192, 16_000]) {
        let value = dom[field].as_str().context("Missing browser text")?;
        dom[field] = Value::String(value.chars().take(limit).collect());
    }
    Ok(())
}

impl Browser {
    pub fn open() -> Result<Self> {
        let browser = Self::connect(Pipe::open()?)?;
        #[cfg(windows)]
        let browser = {
            // Chromium can expose its provisional blank tab before startup
            // navigation commits. Pin only a settled document for first review.
            // No action is sent or replayed while waiting.
            let mut browser = browser;
            let deadline = Instant::now() + Duration::from_secs(4);
            let mut previous = None;
            loop {
                let page = browser.observe()?;
                ensure!(
                    page.tabs.len() == 1 && page.url() == "about:blank",
                    "Temporary browser changed during startup."
                );
                if page.dom["visible"] == true && previous.as_ref() == Some(&page) {
                    break browser;
                }
                if Instant::now() >= deadline {
                    ensure!(
                        page.dom["visible"] == true,
                        "Temporary browser is hidden. Retry with an active desktop."
                    );
                    anyhow::bail!("Temporary browser did not settle.");
                }
                previous = Some(page);
                thread::sleep(Duration::from_millis(150));
            }
        };
        Ok(browser)
    }

    pub(super) fn connect(pipe: Pipe) -> Result<Self> {
        let mut browser = Self {
            pipe,
            target: String::new(),
            session: String::new(),
            order: vec![],
        };
        let start = Instant::now();
        loop {
            let tabs = browser.tabs()?;
            if let [tab] = &tabs[..] {
                ensure!(
                    tab["url"] == "about:blank",
                    "The temporary browser did not start blank."
                );
                browser.attach(tab["id"].as_str().unwrap())?;
                return Ok(browser);
            }
            ensure!(
                start.elapsed() < Duration::from_secs(5),
                "Expected one temporary tab."
            );
            thread::sleep(Duration::from_millis(80));
        }
    }

    pub(super) fn tabs(&mut self) -> Result<Vec<Value>> {
        let list = self.pipe.call(None, "Target.getTargets", json!({}))?;
        let mut tabs = vec![];
        for t in list["targetInfos"]
            .as_array()
            .context("Missing tab list")?
            .iter()
            .filter(|t| t["type"] == "page" && t["subtype"].is_null())
        {
            allowed(t)?;
            let id = t["targetId"].as_str().context("Missing tab ID")?;
            if !self.order.iter().any(|s| s == id) {
                self.order.push(id.into())
            }
            tabs.push(json!({"id":id,"title":t["title"],"url":t["url"]}));
        }
        ensure!(tabs.len() <= 32, "Too many browser tabs.");
        tabs.sort_by_key(|t| self.order.iter().position(|id| *id == t["id"]));
        Ok(tabs)
    }

    fn attach(&mut self, id: &str) -> Result<()> {
        if !self.session.is_empty() {
            self.pipe.call(
                None,
                "Target.detachFromTarget",
                json!({"sessionId":self.session}),
            )?;
        }
        let result = self.pipe.call(
            None,
            "Target.attachToTarget",
            json!({"targetId":id,"flatten":true}),
        )?;
        self.session = result["sessionId"]
            .as_str()
            .context("Missing tab session")?
            .to_owned();
        self.target = id.to_owned();
        Ok(())
    }

    pub(super) fn call(&mut self, method: &str, args: Value) -> Result<Value> {
        self.pipe.call(Some(&self.session), method, args)
    }

    fn evaluate(&mut self, context: u64, request: Value) -> Result<Value> {
        let expression = format!("{}({request})", include_str!("dom.js"));
        let args = json!({"expression":expression, "contextId":context, "returnByValue":true, "timeout":2000});
        let mut result = self.call("Runtime.evaluate", args)?;
        ensure!(
            result["exceptionDetails"].is_null(),
            "Could not verify browser content."
        );
        Ok(result["result"]["value"].take())
    }

    pub fn observe(&mut self) -> Result<Page> {
        let start = Instant::now();
        loop {
            let tabs = self.tabs()?;
            let current = tabs
                .iter()
                .position(|tab| tab["id"] == self.target)
                .context("Selected tab disappeared.")?;
            let tree = self.call("Page.getFrameTree", json!({}))?;
            let frame = &tree["frameTree"]["frame"];
            ensure!(
                frame["unreachableUrl"].is_null(),
                "Browser could not load the requested page."
            );
            let loader = frame["loaderId"]
                .as_str()
                .context("Missing document identity")?
                .to_owned();
            let world = self.call(
                "Page.createIsolatedWorld",
                json!({"frameId":frame["id"],"worldName":"Flow browser controls"}),
            )?;
            let context = world["executionContextId"]
                .as_u64()
                .context("Missing page context")?;
            let mut dom = self.evaluate(context, Value::Null)?;
            if dom["loading"] == true
                || (dom["url"].is_string() && dom["url"] != tabs[current]["url"])
            {
                ensure!(
                    start.elapsed() < Duration::from_secs(4),
                    "Page did not finish loading."
                );
                thread::sleep(Duration::from_millis(80));
                continue;
            }
            screen(&mut dom)?;
            let history = self.call("Page.getNavigationHistory", json!({}))?;
            let index = history["currentIndex"]
                .as_u64()
                .context("No browser history")? as usize;
            let entry = |i: usize| {
                let e = &history["entries"][i];
                json!({"url":e["url"],"id":e["id"]})
            };
            let back = if index > 0 {
                entry(index - 1)
            } else {
                Value::Null
            };
            return Ok(Page {
                tabs,
                current,
                loader,
                context,
                dom,
                back,
                forward: entry(index + 1),
            });
        }
    }

    pub fn perform(&mut self, page: &Page, op: &Value) -> Result<()> {
        match op["op"].as_str().unwrap() {
            "open" => {
                let result = self.call("Page.navigate", json!({"url":op["url"]}))?;
                ensure!(
                    result["errorText"].is_null() && result["isDownload"] != true,
                    "Navigation failed or download blocked."
                );
            }
            "reload" => {
                self.call("Page.reload", json!({}))?;
            }
            "history" => {
                self.call("Page.navigateToHistoryEntry", json!({"entryId":op["id"]}))?;
            }
            "new" => {
                let created =
                    self.pipe
                        .call(None, "Target.createTarget", json!({"url":op["url"]}))?;
                self.attach(created["targetId"].as_str().context("Missing new tab")?)?;
            }
            "switch" => {
                self.pipe
                    .call(None, "Target.activateTarget", json!({"targetId":op["id"]}))?;
                self.attach(op["id"].as_str().unwrap())?;
            }
            "close" => {
                let id = self.target.clone();
                let next = page.tabs[if page.current > 0 {
                    page.current - 1
                } else {
                    1
                }]["id"]
                    .as_str()
                    .unwrap();
                self.attach(next)?;
                self.pipe
                    .call(None, "Target.closeTarget", json!({"targetId":id}))?;
                self.pipe
                    .call(None, "Target.activateTarget", json!({"targetId":next}))?;
            }
            _ => ensure!(
                self.evaluate(page.context, op.clone())? == true,
                "The page changed before dispatch."
            ),
        }
        Ok(())
    }
}

#[test]
fn rejects_credentials_crossing_each_readout_limit() {
    for (field, limit) in [("text", 40000), ("selection", 8192), ("tables", 16000)] {
        let mut dom = json!({"text":"","selection":"","tables":"","outline":[],"title":"Example","url":"about:blank"});
        let prefix = "x".repeat(limit - 8);
        dom[field] = json!(format!("{prefix} sk-{}", "Z".repeat(30)));
        assert!(screen(&mut dom).is_err(), "{field}");
        dom[field] = json!("x".repeat(limit + 1));
        screen(&mut dom).unwrap();
        assert_eq!(dom[field].as_str().unwrap().len(), limit);
    }
}
