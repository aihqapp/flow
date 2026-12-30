//! Planned browser tasks use the disposable browser, public URL checks and
//! privacy screening of the original runner. No v1 action is a v2 fallback.
use super::{
    lifecycle::Editor,
    page::{self, Browser},
    valid_url,
};
use crate::computer::plan::{Adapter, Canvas, Control, Effect, Frame, Permit, Receipt, Step};
use crate::visual::normalized;
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::{Arc, atomic::AtomicBool},
    thread,
    time::{Duration, Instant},
};

pub(crate) struct Planned {
    browser: Browser,
    frame_id: String,
    world: Option<World>,
    current: Option<Frame>,
    used: HashSet<(String, u64, usize)>,
    forms_active: bool,
    attempted_posts: HashSet<String>,
    vision_time: Option<Instant>,
    recognize: fn(&[u8], Instant) -> Result<Vec<crate::visual::Label>>,
}

struct World {
    loader: String,
    context: u64,
    root: String,
    generation: u64,
}

fn field<'a>(row: &'a Value, key: &str) -> Result<&'a str> {
    row[key]
        .as_str()
        .context("Browser returned incomplete control metadata.")
}

impl Planned {
    pub(crate) fn open(interrupt: Arc<AtomicBool>) -> Result<Self> {
        Self::start(Browser::open()?, interrupt)
    }

    pub(crate) fn resume(&mut self, interrupt: Arc<AtomicBool>) -> Result<()> {
        self.current = None;
        self.vision_time = None;
        self.browser.pipe.resume(interrupt)
    }

    fn start(mut browser: Browser, interrupt: Arc<AtomicBool>) -> Result<Self> {
        let tree = browser.call("Page.getFrameTree", json!({}))?;
        let frame = &tree["frameTree"]["frame"];
        ensure!(
            frame["url"] == "about:blank",
            "Expected a blank initial browser tab."
        );
        let frame_id = field(frame, "id")?.to_owned();
        browser
            .pipe
            .lifecycle
            .pin(&browser.target, &browser.session, &frame_id, interrupt)?;
        browser.pipe.call(
            None,
            "Target.setDiscoverTargets",
            json!({"discover":true, "filter":[{"type":"page"}]}),
        )?;
        browser.call("Page.enable", json!({}))?;
        browser.call("Runtime.enable", json!({}))?;
        browser.call("Network.enable", json!({"maxPostDataSize":0}))?;
        Ok(Self {
            browser,
            frame_id,
            world: None,
            current: None,
            used: HashSet::new(),
            forms_active: false,
            attempted_posts: HashSet::new(),
            vision_time: None,
            recognize: crate::visual::labels,
        })
    }

    fn evaluate(
        &mut self,
        context: u64,
        request: Value,
        permit: Option<&Permit>,
        has_editor: bool,
    ) -> Result<Value> {
        let (dom, guard) = (include_str!("dom.js"), include_str!("guard.js"));
        let visual = request["visual"] == true || request["inspectBitmap"] == "dispatch";
        let clip = request["inspectLinks"].is_string() || request["visual"] == true;
        let forms = if self.forms_active {
            include_str!("forms.js")
        } else {
            "null"
        };
        let expression = if has_editor {
            let clip = if clip {
                include_str!("clip.js")
            } else {
                "null"
            };
            format!(
                "{dom}({request}, {guard}, {forms}, {clip}, {})",
                include_str!("vector.js")
            )
        } else if clip {
            format!(
                "{dom}({request}, {guard}, {forms}, {})",
                include_str!("clip.js")
            )
        } else if self.forms_active {
            format!("{dom}({request}, {guard}, {forms})")
        } else {
            format!("{dom}({request}, {guard})")
        };
        let mut args = json!({"expression":expression,"contextId":context,"returnByValue":true,"timeout":2000});
        if request["op"] == "submission" {
            args["awaitPromise"] = json!(true);
        }
        let mut result = self.browser.pipe.checked_call(
            Some(&self.browser.session),
            "Runtime.evaluate",
            args,
            || {
                if let Some(permit) = permit {
                    permit.check()?;
                    if visual {
                        ensure!(
                            self.vision_time
                                .is_some_and(|t| t.elapsed() <= Duration::from_millis(100)),
                            "Visual evidence expired before browser dispatch."
                        );
                    }
                }
                Ok(())
            },
        )?;
        ensure!(
            result["exceptionDetails"].is_null(),
            "Unable to inspect the selected document."
        );
        Ok(result["result"]["value"].take())
    }

    fn wait_for_change(&self) -> Result<()> {
        let end = self
            .browser
            .pipe
            .lifecycle
            .check()?
            .context("Missing browser deadline.")?;
        thread::sleep(
            end.saturating_duration_since(Instant::now())
                .min(Duration::from_millis(20)),
        );
        self.browser.pipe.lifecycle.check()?;
        Ok(())
    }

    fn snapshot(&mut self, inspect_links: Option<&str>) -> Result<(Frame, Value)> {
        self.inspect(inspect_links, None)
    }

    fn inspect(
        &mut self,
        inspect_links: Option<&str>,
        bitmap: Option<&str>,
    ) -> Result<(Frame, Value)> {
        let monitor = self.browser.pipe.lifecycle.clone();
        while !monitor.ready()? {
            self.wait_for_change()?;
        }
        let tree = self.browser.call("Page.getFrameTree", json!({}))?;
        let frame = &tree["frameTree"]["frame"];
        ensure!(
            frame["id"] == self.frame_id && frame["unreachableUrl"].is_null(),
            "Unexpected top-level frame."
        );
        let loader = field(frame, "loaderId")?.to_owned();
        let context = if let Some(previous) = &self.world
            && previous.loader == loader
        {
            previous.context
        } else {
            let world = self.browser.call(
                "Page.createIsolatedWorld",
                json!({"frameId":self.frame_id, "worldName":"Flow plan controls"}),
            )?;
            world["executionContextId"]
                .as_u64()
                .context("Missing isolated world.")?
        };
        let editor = monitor.editor_document(&loader)?;
        let mut observation = json!({"op":"observe","inspectLinks":inspect_links});
        if editor == Some(Editor::Raster) {
            observation["raster"] = json!(true);
            observation["inspectBitmap"] = json!(bitmap);
        }
        let mut dom = loop {
            let mut dom = self.evaluate(context, observation.clone(), None, editor.is_some())?;
            if dom["loading"] != true {
                // Keep binary evidence separate from the page's text
                // inventory. It belongs only to this in-memory comparison.
                let mask = dom.as_object_mut().and_then(|obj| obj.remove("bitmapMask"));
                page::screen(&mut dom)?;
                if let Some(mask) = mask {
                    ensure!(
                        editor == Some(Editor::Raster) && bitmap == Some("verify"),
                        "Unrequested bitmap evidence."
                    );
                    dom["bitmapMask"] = mask;
                }
                ensure!(dom["visible"] == true, "The selected tab is hidden.");
                let tabs = self.browser.tabs()?;
                ensure!(
                    tabs.len() == 1 && tabs[0]["id"] == self.browser.target,
                    "Browser tabs changed."
                );
                if dom["url"] == tabs[0]["url"] {
                    break dom;
                }
            }
            self.wait_for_change()?;
        };
        let url = field(&dom, "url")?.to_owned();
        let generation = monitor.bind(&self.frame_id, &url, context)?;
        let root = field(&dom, "root")?.to_owned();
        if let Some(previous) = &self.world
            && previous.generation == generation
        {
            ensure!(
                previous.root == root && previous.loader == loader && previous.context == context,
                "The document was replaced."
            );
        }
        self.world = Some(World {
            loader,
            context,
            root,
            generation,
        });
        let rows = dom["outline"].take();
        let rows = rows.as_array().context("Missing browser controls.")?;
        ensure!(
            rows.len() <= 500 && dom["oversize"] != true,
            "Browser outline exceeds its limit."
        );
        let forms = self.forms_active && dom["truncated"] == false;
        let mut controls = rows
            .iter()
            .map(|row| control(row, &url, forms))
            .collect::<Result<Vec<_>>>()?;
        let mut ids = HashSet::with_capacity(controls.len());
        ensure!(
            controls
                .iter()
                .all(|c| !c.id.is_empty() && c.id != "page" && ids.insert(&c.id)),
            "Missing or repeated browser control identity."
        );
        // A public plain-text page may have a body but no interactive or
        // heading nodes. Give navigation a real document observation. Never
        // treat the URL, title or an empty page as evidence of loaded content.
        if controls.is_empty()
            && url != "about:blank"
            && dom["truncated"] == false
            && !field(&dom, "text")?.trim().is_empty()
        {
            controls.push(self.page_text(&dom)?);
        }
        let mut frame = Frame {
            scope: format!("Temporary browser · {}", self.browser.target),
            generation,
            url,
            scroll: dom["scroll"]
                .as_f64()
                .context("Missing browser scroll position.")?
                .round() as i64,
            controls,
            continuous: true,
            canvas: if dom["drawing"].is_object() {
                Some(Canvas {
                    bounds: serde_json::from_value(dom["drawing"]["bounds"].clone())?,
                    bitmap: false,
                    transform: dom["drawing"]["transform"].to_string(),
                    objects: serde_json::from_value(dom["drawing"]["objects"].clone())?,
                    // Ordinary page graphics provide no editing capability.
                    complete: false,
                    tool: String::new(),
                    pixels: None,
                })
            } else {
                None
            },
            ..Frame::default()
        };
        if let Some(kind) = editor
            && dom["truncated"] == false
            && let Some(id) = dom["drawing"]["ref"].as_str()
        {
            let canvas = frame
                .canvas
                .as_mut()
                .context("Missing drawing inventory.")?;
            let mut surfaces = frame.controls.iter_mut().filter(|c| c.role == "canvas");
            let item = surfaces.next().context("Missing drawing surface.")?;
            ensure!(
                surfaces.next().is_none()
                    && item.id == id
                    && !item.parent.is_empty()
                    && item.enabled
                    && !item.name.is_empty()
                    && item.bounds == Some(canvas.bounds)
                    && dom["drawing"]["transform"].is_array()
                    && dom["drawing"]["tool"] == "rectangle"
                    && (dom["drawing"]["bitmap"] == true) == (kind == Editor::Raster),
                "Unbound drawing operation."
            );
            item.effect = Effect::Draw;
            canvas.complete = kind == Editor::Vector;
            canvas.bitmap = kind == Editor::Raster;
            canvas.tool = "rectangle".into();
        }
        Ok((frame, dom))
    }

    fn page_text(&self, dom: &Value) -> Result<Control> {
        ensure!(
            dom["truncated"] == false,
            "Page too long to verify completely."
        );
        let text = field(dom, "text")?
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        ensure!(!text.is_empty(), "No readable page text.");
        Ok(Control {
            id: "page".into(),
            parent: self.frame_id.clone(),
            role: "text".into(),
            name: "page".into(),
            value: text,
            enabled: true,
            effect: Effect::Read,
            ..Default::default()
        })
    }

    // Restrict OCR to a single independently navigable link with a unique
    // physical boundary in an inspected parent. No guessing among unlabeled
    // objects and no direct input into canvas pixels.
    fn label_link(
        &mut self,
        frame: &mut Frame,
        dom: &Value,
        step: &Step,
        deadline: Instant,
    ) -> Result<()> {
        let mut unlabelled = frame
            .controls
            .iter()
            .enumerate()
            .filter(|(_, c)| c.name.is_empty() && c.role == "link");
        let Some((index, item)) = unlabelled.next() else {
            return Ok(());
        };
        let wanted = normalized(&step.target.name);
        if frame.controls.iter().any(|c| normalized(&c.name) == wanted) {
            return Ok(());
        }
        ensure!(
            unlabelled.next().is_none()
                && item.enabled
                && item.effect == Effect::Navigate
                && !item.parent.is_empty()
                && !item.within.is_empty()
                && step
                    .target
                    .within
                    .as_ref()
                    .is_none_or(|group| normalized(group) == normalized(&item.within))
                && dom["truncated"] == false
                && dom["projection"][5] == 1,
            "Cannot safely inspect this browser target."
        );
        let lookup_end = deadline.min(Instant::now() + Duration::from_millis(150));
        self.browser.pipe.lifecycle.deadline(lookup_end)?;
        let [x, y, w, h] = item.bounds.context("No visible browser region.")?;
        ensure!(
            x >= 0
                && y >= 0
                && (4..=1024).contains(&w)
                && (4..=512).contains(&h)
                && dom["projection"][2]
                    .as_i64()
                    .is_some_and(|n| i64::from(x) + i64::from(w) <= n)
                && dom["projection"][3]
                    .as_i64()
                    .is_some_and(|n| i64::from(y) + i64::from(h) <= n),
            "Unusable browser region."
        );
        let left = dom["projection"][0]
            .as_f64()
            .context("Unknown horizontal offset.")?
            + f64::from(x);
        let top = dom["projection"][1]
            .as_f64()
            .context("Unknown vertical offset.")?
            + f64::from(y);
        // Only sparse candidates load the full-region guard. Start a clock
        // in the pinned world before asking CDP for pixels. Verification
        // must never refresh it, even if the renderer later stops responding.
        let (before, inspection) = self.snapshot(Some("capture"))?;
        ensure!(
            before == *frame
                && inspection["projection"] == dom["projection"]
                && inspection["clipSafe"] == true
                && inspection["truncated"] == false,
            "Covered or changed visual link."
        );
        let image_time = Instant::now();
        let capture = self.browser.call(
            "Page.captureScreenshot",
            json!({
                "format":"png", "fromSurface":true, "captureBeyondViewport":false,
                "clip":{"x":left, "y":top, "width":w, "height":h, "scale":1}
            }),
        )?;
        let image = STANDARD.decode(field(&capture, "data")?)?;
        validate_crop(&image, w, h)?;
        let labels = (self.recognize)(&image, lookup_end)?;
        let [label] = labels.as_slice() else {
            bail!("Ambiguous visual link.");
        };
        let [left, top, width, height] = label.bounds;
        ensure!(
            !label.icon
                && left > 0.0
                && top > 0.0
                && width > 0.0
                && height > 0.0
                && left + width < 1.0
                && top + height < 1.0
                && normalized(&label.text) == wanted,
            "Unconfirmed visual link."
        );
        let (check, after) = self.snapshot(Some("verify"))?;
        ensure!(
            *frame == check && inspection == after && Instant::now() <= lookup_end,
            "Visual link changed."
        );
        self.browser.pipe.lifecycle.deadline(deadline)?;
        frame.controls[index].name.clone_from(&label.text);
        frame.controls[index].visual = true;
        self.vision_time = Some(image_time);
        Ok(())
    }

    fn request(&self, permit: &Permit, frame: &Frame) -> Result<Value> {
        ensure!(
            permit.scope == frame.scope && permit.generation == frame.generation,
            "Stale browser authority."
        );
        let step = &permit.step;
        match (step.op.as_str(), &permit.control) {
            ("navigate", None) => {
                let destination = step
                    .value
                    .as_deref()
                    .context("Missing browser destination.")?;
                ensure!(
                    valid_url(destination)
                        && destination == step.target.name
                        && step.target.role == "page"
                        && step.expect.kind == "destination",
                    "Unreviewed browser destination."
                );
                Ok(json!({"op":"navigate","url":frame.url,"destination":destination}))
            }
            ("activate", Some(c)) => {
                ensure!(
                    frame.controls.contains(c)
                        && c.enabled
                        && c.role == "link"
                        && matches!(step.target.role.as_str(), "any" | "link" | "picked")
                        && c.effect == Effect::Navigate
                        && valid_url(&c.destination),
                    "This page cannot establish the control's effect."
                );
                if c.visual {
                    ensure!(
                        self.vision_time
                            .is_some_and(|t| t.elapsed() <= Duration::from_millis(100)),
                        "Visual evidence expired."
                    );
                }
                Ok(
                    json!({"op":"navigate","url":frame.url,"destination":c.destination,"ref":c.id,"parent":c.parent,"visual":c.visual}),
                )
            }
            ("scroll", None) => {
                let distance = step
                    .value
                    .as_deref()
                    .context("Missing scroll amount.")?
                    .parse::<i64>()?;
                ensure!(
                    (1..=10000).contains(&distance.unsigned_abs()),
                    "Invalid scroll distance."
                );
                let y = frame
                    .scroll
                    .checked_add(distance)
                    .context("Invalid scroll position.")?;
                ensure!(y >= 0, "Cannot scroll beyond the start.");
                Ok(json!({"op":"scroll","url":frame.url,"y":y}))
            }
            ("draw_rectangle", Some(c)) => {
                let canvas = frame.canvas.as_ref().context("Missing drawing evidence.")?;
                let [x, y, w, h] = canvas.bounds;
                ensure!(
                    self.supports(step)
                        && frame.controls.contains(c)
                        && c.enabled
                        && c.visual == canvas.bitmap
                        && c.visual == canvas.pixels.is_some()
                        && canvas
                            .pixels
                            .as_ref()
                            .is_none_or(|p| i32::try_from(p.len()).ok() == w.checked_mul(h)
                                && p.iter().all(|v| *v == 255)
                                && self
                                    .vision_time
                                    .is_some_and(|at| at.elapsed() <= Duration::from_millis(100)))
                        && c.role == "canvas"
                        && c.effect == Effect::Draw
                        && normalized(&c.name) == normalized(&step.target.name)
                        && step
                            .target
                            .within
                            .as_ref()
                            .is_none_or(|v| normalized(v) == normalized(&c.within))
                        && canvas.complete
                        && canvas.tool == "rectangle"
                        && canvas.objects.is_empty()
                        && c.bounds == Some(canvas.bounds)
                        && (82..=4096).contains(&w)
                        && (82..=4096).contains(&h)
                        && x >= 0
                        && y >= 0
                        && x.checked_add(w).is_some()
                        && y.checked_add(h).is_some()
                        && step.rect == Some([x + (w - 80) / 2, y + (h - 80) / 2, 80, 80]),
                    "Missing or changed drawing geometry."
                );
                Ok(
                    json!({"op":"draw_rectangle","url":frame.url,"ref":c.id,"parent":c.parent,"rect":step.rect}),
                )
            }
            ("set_text", Some(c)) => {
                ensure!(
                    self.forms_active
                        && self.supports(step)
                        && frame.controls.contains(c)
                        && c.enabled
                        && !c.visual
                        && c.role == step.target.role
                        && normalized(&c.name) == normalized(&step.target.name)
                        && match (c.role.as_str(), c.effect) {
                            ("draft", Effect::Draft) => c.destination.is_empty(),
                            ("submission", Effect::Submit) =>
                                post_url(&frame.url, &c.destination).is_some(),
                            _ => false,
                        },
                    "Missing or changed reviewed browser field."
                );
                Ok(
                    json!({"op":c.role,"url":frame.url,"ref":c.id,"parent":c.parent,
                    "destination":c.destination,"value":step.value}),
                )
            }
            _ => bail!("No guarded operation for this browser target."),
        }
    }
}

fn validate_crop(image: &[u8], width: i32, height: i32) -> Result<()> {
    ensure!(
        image.len() >= 24 && image.starts_with(b"\x89PNG\r\n\x1a\n") && &image[12..16] == b"IHDR",
        "Invalid browser image."
    );
    let w = i32::from_be_bytes(image[16..20].try_into()?);
    let h = i32::from_be_bytes(image[20..24].try_into()?);
    ensure!(
        (1..=4096).contains(&w)
            && (1..=2048).contains(&h)
            && (w * height - h * width).abs() <= width.max(height),
        "Invalid browser image scale."
    );
    Ok(())
}

fn post_url<'a>(page: &str, destination: &'a str) -> Option<&'a str> {
    let (url, param) = destination.strip_prefix("POST ")?.split_once(" · ")?;
    let page = page.parse::<ureq::http::Uri>().ok()?;
    let action = url.parse::<ureq::http::Uri>().ok()?;
    (valid_url(url)
        && url.starts_with("https://")
        && page.scheme_str() == Some("https")
        && action.authority() == page.authority()
        && !url.contains(['?', '#', '%'])
        && action
            .path()
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.~/-".contains(&b))
        && param.len() <= 64
        && param
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphabetic)
        && param
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        && !crate::privacy::blocked("Browser", "", param))
    .then_some(url)
}

fn control(row: &Value, url: &str, forms: bool) -> Result<Control> {
    let role = field(row, "role")?;
    let mut destination = row["destination"]
        .as_str()
        .filter(|v| {
            role == "link"
                && row["submitter"] != true
                && row["form"].as_str().is_none_or(str::is_empty)
                && valid_url(v)
        })
        .unwrap_or_default();
    let effect = match role {
        "draft" | "submission" | "confirmation" => {
            ensure!(
                forms
                    && !field(row, "parent")?.is_empty()
                    && field(row, "ref")?
                        .strip_prefix(role)
                        .and_then(|id| id.strip_prefix(':'))
                        .is_some_and(|id| id.parse::<u64>().is_ok()),
                "Missing isolated form identity."
            );
            destination = field(row, "destination")?;
            if role == "draft" {
                ensure!(destination.is_empty(), "Unexpected external draft.");
                Effect::Draft
            } else {
                ensure!(
                    post_url(url, destination).is_some(),
                    "Invalid form destination."
                );
                if role == "submission" {
                    Effect::Submit
                } else {
                    Effect::Unknown
                }
            }
        }
        "link" if !destination.is_empty() => Effect::Navigate,
        "heading" | "text" | "group" | "switch" | "tab" | "canvas" => Effect::Read,
        _ => Effect::Unknown,
    };
    let enabled = row["enabled"] == true && (effect == Effect::Read || row["hit"] == true);
    Ok(Control {
        id: field(row, "ref")?.into(),
        parent: field(row, "parent")?.into(),
        role: role.into(),
        within: field(row, "within")?.into(),
        name: field(row, "name")?.into(),
        enabled,
        destination: destination.into(),
        effect,
        selected: row["selected"].as_bool(),
        value: row["value"].as_str().unwrap_or_default().into(),
        bounds: serde_json::from_value(row["bounds"].clone()).ok(),
        ..Default::default()
    })
}

impl Adapter for Planned {
    fn prepare_lookup(&mut self, step: &Step, deadline: Instant) -> Result<()> {
        if matches!(step.op.as_str(), "activate" | "read")
            && matches!(step.target.role.as_str(), "link" | "any")
            && let Some(frame) = &self.current
            && frame.controls.iter().any(|c| {
                c.name.is_empty() && c.role == "link" && c.enabled && c.effect == Effect::Navigate
            })
        {
            let wanted = normalized(&step.target.name);
            if !frame.controls.iter().any(|c| normalized(&c.name) == wanted) {
                let monitor = &self.browser.pipe.lifecycle;
                monitor.deadline(deadline)?;
                crate::visual::prepare(deadline, || monitor.check().map(|_| ()))?;
            }
        }
        Ok(())
    }

    fn supports(&self, step: &Step) -> bool {
        match step.op.as_str() {
            "read" | "wait_for" | "navigate" | "scroll" => true,
            "draw_rectangle" => {
                step.target.role == "canvas"
                    && step.expect.kind == "rectangle_at"
                    && step.value.is_none()
                    && step.expect.target.is_none()
            }
            "set_text" => {
                matches!(
                    (step.target.role.as_str(), step.expect.kind.as_str()),
                    ("draft", "value_equals") | ("submission", "confirmation")
                ) && step.value.as_deref().is_some_and(|v| {
                    !v.trim().is_empty()
                        && v.len() <= 4096
                        && !v.chars().any(char::is_control)
                        && !crate::privacy::blocked("Browser", "", v)
                })
            }
            "activate" => {
                matches!(step.target.role.as_str(), "link" | "any" | "picked")
                    && matches!(
                        step.expect.kind.as_str(),
                        "effect" | "appeared" | "destination"
                    )
            }
            _ => false,
        }
    }
    fn observe(
        &mut self,
        step: Option<&Step>,
        local_vision: bool,
        deadline: Instant,
    ) -> Result<Frame> {
        self.current = None;
        self.vision_time = None;
        self.browser.pipe.lifecycle.deadline(deadline)?;
        if step.is_some_and(|s| s.op == "set_text" && self.supports(s)) {
            // Preserve isolated draft and receipt readback for verification.
            self.forms_active = true;
        }
        // Named destinations, scrolling and typed reads use the identical
        // observation and command stream with either vision preference.
        let inspect_links = step.is_some_and(|s| {
            matches!(s.op.as_str(), "activate" | "read")
                && matches!(s.target.role.as_str(), "link" | "any")
        }) && local_vision;
        let previous = self.world.as_ref().map(|world| world.generation);
        let start = Instant::now();
        let (mut frame, dom) = self.snapshot(None)?;
        if let Some(step) = step {
            if step.op == "draw_rectangle" && frame.canvas.as_ref().is_some_and(|c| c.bitmap) {
                ensure!(
                    local_vision,
                    "Local vision is required to inspect the complete bitmap."
                );
                self.read_bitmap(
                    &mut frame,
                    &dom,
                    deadline.min(start + Duration::from_millis(150)),
                )?;
            } else if step.op == "read"
                && step.target.name.eq_ignore_ascii_case("page")
                && step.target.role == "text"
            {
                if !frame.controls.iter().any(|c| c.id == "page") {
                    frame.controls.push(self.page_text(&dom)?);
                }
            } else if inspect_links && previous.is_none_or(|old| old == frame.generation) {
                // Verification on the destination needs fresh page evidence,
                // not a search for the previous document's unlabeled link.
                self.label_link(&mut frame, &dom, step, deadline)?;
            }
        }
        self.browser.pipe.lifecycle.check()?;
        self.current = Some(frame.clone());
        Ok(frame)
    }

    fn dispatch(&mut self, permit: Permit) -> Result<Receipt> {
        permit.check()?;
        let frame = self
            .current
            .take()
            .context("No current browser observation.")?;
        let mut request = self.request(&permit, &frame)?;
        ensure!(
            self.used
                .insert((permit.session.clone(), permit.revision, permit.ordinal)),
            "Repeated browser input."
        );
        let world = self.world.as_ref().context("Browser document expired.")?;
        let context = world.context;
        let monitor = self.browser.pipe.lifecycle.clone();
        let editor = monitor.editor_document(&world.loader)?;
        let has_editor = editor.is_some();
        if editor == Some(Editor::Raster) {
            request["raster"] = json!(true);
        }
        ensure!(
            request["op"] != "draw_rectangle"
                || (has_editor
                    && (editor == Some(Editor::Raster))
                        == permit.control.as_ref().is_some_and(|v| v.visual)),
            "Drawing protection lost."
        );
        monitor.deadline(permit.deadline)?;
        monitor.check()?;
        if request["op"] == "navigate" {
            monitor.expect(frame.generation, field(&request, "destination")?)?;
        }
        let submission = request["op"] == "submission";
        if submission {
            let action = post_url(&frame.url, field(&request, "destination")?)
                .context("Invalid form destination.")?;
            ensure!(
                self.attempted_posts.insert(action.into()),
                "This form was already attempted."
            );
            monitor.expect_post(frame.generation, action)?;
        }
        if request["op"] == "draw_rectangle" {
            // Each segment crosses the normal permit, interruption, hardware
            // and browser lifecycle checks. After down, never claim zero input.
            let mut drag = request;
            if editor == Some(Editor::Raster) {
                drag["inspectBitmap"] = json!("dispatch");
            }
            for phase in ["pointerdown", "pointermove", "pointerup"] {
                drag["phase"] = json!(phase);
                let receipt = self.evaluate(context, drag.clone(), Some(&permit), has_editor);
                if !matches!(receipt, Ok(Value::Bool(true))) {
                    monitor.disconnected();
                    return Ok(
                        if phase == "pointerdown" && matches!(receipt, Ok(Value::Bool(false))) {
                            Receipt::Rejected
                        } else {
                            Receipt::PossiblySent
                        },
                    );
                }
            }
            return Ok(Receipt::Acknowledged);
        }
        match self.evaluate(context, request, Some(&permit), has_editor) {
            Ok(Value::Bool(true)) if !submission || monitor.post_verified() => {
                Ok(Receipt::Acknowledged)
            }
            Ok(Value::Bool(false)) => {
                monitor.disconnected();
                Ok(Receipt::Rejected)
            }
            _ => {
                monitor.disconnected();
                Ok(Receipt::PossiblySent)
            }
        }
    }
}

mod raster;
#[cfg(test)]
mod tests;
