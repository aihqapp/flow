use super::*;
#[test]
fn a01_whole_request_only() {
    let plan = compiler::local("Click Blue, then click Green", false).unwrap();
    assert_eq!(
        plan.steps
            .iter()
            .map(|s| s.target.name.as_str())
            .collect::<Vec<_>>(),
        ["Blue", "Green"]
    );
    assert!(compiler::local("Click Blue, then do other things", false).is_none());
}

// Deterministic boundary fixtures. Assertions use the simulated application's
// own delivered event list and state, separately from the executor's receipts.
use super::session::{Mode, Options, Port, Session};
use anyhow::ensure;
use serde_json::{Value, json};
use std::{cell::Cell, collections::VecDeque, rc::Rc, sync::atomic::Ordering, time::Duration};

fn item(name: &str, role: &str, effect: Effect) -> Control {
    Control {
        id: name.into(),
        name: name.into(),
        parent: "root".into(),
        role: role.into(),
        enabled: true,
        effect,
        counter: (effect == Effect::Press).then_some(0),
        selected: (effect == Effect::Select).then_some(false),
        ..Control::default()
    }
}
fn button(name: &str) -> Control {
    item(name, "button", Effect::Press)
}
fn panel(name: &str) -> Control {
    item(name, "tab", Effect::Select)
}
fn switch() -> Control {
    Control {
        value: "off".into(),
        ..item("Banner alerts", "switch", Effect::Setting)
    }
}
struct App {
    f: Frame,
    captures: usize,
    reads: usize,
    log: Vec<String>,
    fault: &'static str,
    clock: Rc<Cell<Instant>>,
    visual_ms: u64,
    before_capture_ms: u64,
    child_observed: bool,
    acquired: Option<Instant>,
}
impl App {
    fn new(controls: Vec<Control>) -> Self {
        Self {
            f: Frame {
                scope: "Pinned test surface".into(),
                generation: 1,
                controls,
                continuous: true,
                ..Frame::default()
            },
            captures: 0,
            reads: 0,
            log: vec![],
            fault: "",
            clock: Rc::new(Cell::new(Instant::now())),
            visual_ms: 0,
            before_capture_ms: 0,
            child_observed: false,
            acquired: None,
        }
    }
}
impl Adapter for App {
    fn supports(&self, step: &Step) -> bool {
        self.fault != "no navigation" || step.op != "navigate"
    }
    fn observe(&mut self, s: Option<&Step>, vision: bool, _: Instant) -> Result<Frame> {
        self.reads += 1;
        if self.fault == "late match" && s.is_some() {
            self.clock
                .set(self.clock.get() + Duration::from_millis(2001));
        }
        ensure!(
            !matches!(
                self.fault,
                "blocked" | "truncated" | "protected" | "duplicate windows" | "covered"
            ),
            "Fixture unsafe."
        );
        if self.reads == 3 {
            match self.fault {
                "changed" => self.f.generation += 2,
                "expired after confirmation" => {
                    self.clock.set(self.clock.get() + Duration::from_secs(30))
                }
                "changed value" => self.f.controls[0].value = "on".into(),
                "recipient" => self.f.controls[0].destination = "Elsewhere".into(),
                "moved" => self.f.controls[0].bounds = Some([40, 40, 10, 10]),
                "disabled" => self.f.controls[0].enabled = false,
                "replaced" => self.f.controls[0].id = "clone".into(),
                "wrong role" => self.f.controls[0].role = "field".into(),
                "row" => self.f.controls[0].parent = "other".into(),
                "reorder" => self.f.controls.reverse(),
                "transform" => self.f.canvas.as_mut().unwrap().transform = "zoom".into(),
                _ => {}
            }
        }
        if self.fault == "moved after approval" && self.reads == 4 {
            self.f.controls[0].bounds = Some([40, 40, 10, 10]);
        }
        if self.fault == "child-late" && self.log.len() == 1 && s.is_some_and(|s| s.op == "select")
        {
            if self.child_observed {
                self.f.controls.push(switch());
            }
            self.child_observed = true;
        }
        if self.fault == "delayed" && self.reads == 6 {
            self.f.controls[0].counter = Some(1)
        }
        let mut frame = self.f.clone();
        let need = s.is_some_and(|s| {
            frame
                .controls
                .iter()
                .any(|c| c.visual && policy::matches(c, &s.target))
        });
        if need && vision {
            self.captures += 1;
            self.clock
                .set(self.clock.get() + Duration::from_millis(self.before_capture_ms));
            self.acquired = Some(self.clock.get());
            self.clock
                .set(self.clock.get() + Duration::from_millis(self.visual_ms));
        } else {
            frame.controls.retain(|c| !c.visual);
        }
        Ok(frame)
    }
    fn planner_image(
        &mut self,
        frame: &Frame,
        controls: &Value,
        _: Instant,
    ) -> Result<Option<String>> {
        assert_eq!(frame.scope, self.f.scope);
        assert!(!controls.to_string().contains("PRIVATE"));
        self.captures += 1;
        Ok((self.fault != "no image").then(|| "iVBORw0KGgo=".into()))
    }
    fn dispatch(&mut self, p: Permit) -> Result<Receipt> {
        ensure!(
            p.generation == self.f.generation && !p.interrupt.load(Ordering::Acquire),
            "Stale."
        );
        if p.control.as_ref().is_some_and(|v| v.visual)
            && self
                .acquired
                .take()
                .is_none_or(|t| self.clock.get().duration_since(t) > Duration::from_millis(100))
        {
            return Ok(Receipt::Rejected);
        }
        if self.fault == "reject" {
            return Ok(Receipt::Rejected);
        }
        if p.step.op == "navigate" {
            self.log.push(p.step.target.name.clone());
            self.f.url = if self.fault == "redirect" {
                "https://other.invalid/".into()
            } else {
                p.step.value.unwrap()
            };
            self.f.generation += 1;
            return Ok(Receipt::Acknowledged);
        }
        let old = p.control.unwrap();
        self.log.push(old.name.clone());
        if self.fault == "lost" {
            return Ok(Receipt::PossiblySent);
        }
        if matches!(self.fault, "clock" | "delayed" | "no effect") {
            self.f.controls.push(item("Clock", "text", Effect::Read));
            return Ok(Receipt::Acknowledged);
        }
        let target = self.f.controls.iter_mut().find(|c| c.id == old.id).unwrap();
        match old.effect {
            Effect::Switch => {
                self.f.scope = if self.fault == "wrong window" {
                    "Another window".into()
                } else {
                    old.destination
                };
                self.f.generation += 1;
                self.f.controls = vec![button("Compass"), switch()];
            }
            Effect::Press => {
                if let Some(n) = &mut target.counter {
                    *n += 1
                }
                if self.fault == "new unrelated button" {
                    self.f.controls.push(button("Green"));
                }
            }
            Effect::Setting | Effect::Draft => target.value = p.step.value.unwrap(),
            Effect::Select => {
                target.selected = Some(true);
                for v in &mut self.f.controls {
                    if self.fault != "stuck tool"
                        && v.id != old.id
                        && v.parent == old.parent
                        && v.selected.is_some()
                    {
                        v.selected = Some(false);
                    }
                }
                if self.fault != "stale heading" {
                    self.f.controls.push(Control {
                        id: format!("heading-{}", old.id),
                        parent: old.id.clone(),
                        within: old.name.clone(),
                        ..item(&old.name, "heading", Effect::Read)
                    });
                }
                if old.name == "Settings" {
                    let name = if self.fault == "reroute" {
                        "Alternate"
                    } else {
                        "Notifications"
                    };
                    self.f.controls.push(Control {
                        visual: old.visual,
                        within: "Settings".into(),
                        ..panel(name)
                    });
                    if self.fault.starts_with("child") {
                        let child = self.f.controls.last_mut().unwrap();
                        child.parent = "group-2".into();
                        child.bounds = Some([10, 20, 100, 30]);
                        let mut group = item("Settings", "group", Effect::Read);
                        group.id = child.parent.clone();
                        if self.fault == "child-unrelated" {
                            group.name = "Unrelated".into();
                        }
                        self.f.controls.push(group);
                        if self.fault == "child-ambiguous" {
                            self.f.controls.push(Control {
                                parent: "group-2".into(),
                                within: "Settings".into(),
                                ..panel("Another panel")
                            });
                        }
                    }
                }
                if old.name == "Notifications" || old.name == "Alternate" {
                    self.f.controls.push(Control {
                        visual: old.visual,
                        within: old.name.clone(),
                        ..switch()
                    });
                }
            }
            Effect::Submit | Effect::Delete => self.f.controls.push(Control {
                parent: old.id,
                destination: old.destination,
                value: p.step.value.unwrap_or(old.value),
                ..item("Receipt", "confirmation", Effect::Read)
            }),
            Effect::Draw => {
                let a = self.f.canvas.as_mut().unwrap();
                assert_eq!(p.step.rect, Some([20, 20, 80, 80]));
                if let Some(pixels) = &mut a.pixels {
                    for i in 20..=100 {
                        for ix in [20 * 120 + i, 100 * 120 + i, i * 120 + 20, i * 120 + 100] {
                            pixels[ix] = 255
                        }
                    }
                    if self.fault == "stray" {
                        pixels[0] = 255
                    }
                    if self.fault == "open" {
                        pixels[20 * 120 + 31] = 0
                    }
                } else {
                    a.objects.push([20, 20, 80, 80]);
                }
                if self.fault == "coverage" {
                    a.complete = false
                }
            }
            _ => panic!("Unexpected dispatch"),
        }
        Ok(Receipt::Acknowledged)
    }
}

struct Harness {
    app: App,
    io: User,
    provider: String,
    vision: bool,
    image: bool,
    allow_switch: bool,
    buttons: bool,
    mode: Mode,
}
struct User {
    clock: Rc<Cell<Instant>>,
    responses: VecDeque<Value>,
    events: Vec<Value>,
    provider_checks: usize,
    requests: Vec<Value>,
    fault: &'static str,
    stop: Arc<AtomicBool>,
    reviews: usize,
}
impl Port for User {
    fn event(&mut self, v: Value) -> Result<()> {
        self.events.push(v);
        Ok(())
    }
    fn now(&self) -> Instant {
        self.clock.get()
    }
    fn hardware(&self, _: InputStamp) -> Result<()> {
        ensure!(
            !matches!(
                self.fault,
                "hardware" | "routine takeover" | "automatic text takeover"
            ),
            "Hardware takeover."
        );
        Ok(())
    }
    fn wait(&mut self, d: Duration) -> Result<()> {
        self.clock.set(self.now() + d);
        Ok(())
    }
    fn planner_label(&mut self, provider: &str, image: bool) -> Result<String> {
        self.provider_checks += 1;
        match provider {
            FIXTURE_MODEL => Ok("local model fixture on port 1234".into()),
            BYOK if !image => Ok("API key at fixture.invalid (compact)".into()),
            _ => anyhow::bail!("Unavailable fixture planner."),
        }
    }
    fn plan(
        &mut self,
        provider: &str,
        _: &str,
        context: &Value,
        image: Option<&str>,
        _: &Arc<AtomicBool>,
    ) -> Result<String> {
        let mut record = context.clone();
        record["provider"] = json!(provider);
        record["image_attached"] = json!(image.is_some());
        self.requests.push(record);
        if self.fault == "late repair" && self.requests.len() == 2 {
            self.stop.store(true, Ordering::Release)
        }
        Ok(self
            .responses
            .pop_front()
            .expect("unplanned provider call")
            .to_string())
    }
    fn decision(&mut self, end: Instant) -> Result<Value> {
        let mut v = self.events.last().unwrap().clone();
        self.reviews += 1;
        if self.fault == "replay" && self.reviews > 1 {
            v = self
                .events
                .iter()
                .find(|v| v["event"] == "review")
                .unwrap()
                .clone();
        }
        let deny = self.fault == "deny"
            || self.fault == "deny second" && self.reviews == 2
            || self.fault == "deny third" && self.reviews == 3;
        v["op"] = json!(if v["event"] == "question" {
            "answer"
        } else {
            "decide"
        });
        v["decision"] = json!(if deny { "deny" } else { "approve" });
        v["text"] = json!("1");
        match self.fault {
            "automatic text" | "automatic text takeover" => {
                v["decision"] = json!(if v["kind"] == "share" {
                    "authorized_text"
                } else {
                    "routine"
                });
            }
            "routine" | "routine takeover" | "routine late" => {
                v["op"] = json!("decide");
                v["decision"] = json!("routine");
                if self.fault == "routine late" {
                    self.clock.set(self.now() + Duration::from_secs(2));
                }
            }
            "expire" => self.clock.set(end),
            "stop" | "pause" | "voice" | "pipe" => self.stop.store(true, Ordering::Release),
            "session" | "revision" | "prompt" | "token" => v[self.fault] = json!("stale"),
            "speech" => v["op"] = json!("answer"),
            _ => {}
        }
        Ok(v)
    }
}
impl Harness {
    fn new(controls: Vec<Control>) -> Self {
        let app = App::new(controls);
        let io = User {
            clock: app.clock.clone(),
            responses: VecDeque::new(),
            events: vec![],
            provider_checks: 0,
            requests: vec![],
            fault: "",
            stop: Arc::new(AtomicBool::new(false)),
            reviews: 0,
        };
        Self {
            app,
            io,
            provider: "offline".into(),
            vision: false,
            image: false,
            allow_switch: false,
            buttons: false,
            mode: Mode::Plan,
        }
    }
    fn run(&mut self, goal: &str) -> Result<Value> {
        let o = Options {
            conversation: self.mode == Mode::Action,
            mode: self.mode,
            vision: self.vision,
            image: self.image,
            allow_switch: self.allow_switch,
            buttons: self.buttons,
            provider: self.provider.clone(),
            goal: goal.into(),
        };
        let stop = self.io.stop.clone();
        Session::new(&mut self.io, &mut self.app, o, stop)?.run()
    }
    fn kinds(&self) -> Vec<&str> {
        self.io
            .events
            .iter()
            .filter_map(|v| v["kind"].as_str())
            .collect()
    }
    fn planned(&mut self, plan: Value) {
        self.provider = FIXTURE_MODEL.into();
        self.io.responses.push_back(plan)
    }
}
fn route(tab: &str) -> Value {
    json!({"version":1,"steps":[
        {"op":"activate","target":{"name":"Settings","role":"tab"},"expect":{"kind":"selected"}},
        {"op":"activate","target":{"name":tab,"role":"tab","within":"Settings"},"expect":{"kind":"selected"}},
        {"op":"read","target":{"name":"Banner alerts","role":"switch"},"expect":{"kind":"state"}}],
        "outcomes":[{"kind":"report_state","step":3}]})
}
const GOAL: &str = "Please check whether Banner alerts is on";
const FIXTURE_MODEL: &str = "local:1234/fixture";
const BYOK: &str = "byok:fixture.invalid/compact";
fn pair() -> Harness {
    Harness::new(vec![button("Blue"), button("Green")])
}
const TWO: &str = "Click Blue, then click Green";

#[test]
fn a01_conversational_commands_use_the_same_literal_checks() {
    for goal in [
        "Please click Juniper, then click Agate",
        "Could you please click Juniper and click Agate?",
        "Can you press Juniper, then please press Agate?",
    ] {
        let mut h = Harness::new(vec![button("Juniper"), button("Agate")]);
        h.provider = "unexpected".into();
        assert_eq!(h.run(goal).unwrap()["outcome"], "verified");
        assert!(h.io.requests.is_empty());
        assert_eq!(h.app.log, ["Juniper", "Agate"]);
        assert_eq!(h.kinds(), ["plan"]);
    }
    let mut h = Harness::new(vec![switch()]);
    h.provider = "unexpected".into();
    assert_eq!(h.run(GOAL).unwrap()["text"], "Banner alerts · off");
    assert!(h.io.requests.is_empty() && h.app.log.is_empty());
    for malformed in [
        "Please click Juniper, then decide what to do",
        "Don't click Agate",
        "Please ignore this, then press Juniper",
        "Could you please",
        "Would you mind guessing?",
    ] {
        assert!(compiler::local(malformed, false).is_none(), "{malformed}");
    }
}

#[test]
fn a01_no_probes_or_partial_input() {
    for provider in [
        "",
        "offline",
        "kiro-cli",
        FIXTURE_MODEL,
        "local:bad",
        BYOK,
        "byok:",
        "missing",
    ] {
        let mut h = pair();
        h.provider = provider.into();
        h.image = true;
        assert_eq!(h.run(TWO).unwrap()["outcome"], "verified");
        assert_eq!(h.app.log, ["Blue", "Green"]);
        assert_eq!(h.kinds(), ["plan"]);
        assert_eq!(h.io.provider_checks, 0);
        assert!(h.io.requests.is_empty() && h.app.captures == 0);

        let mut h = Harness::new(vec![switch()]);
        h.provider = provider.into();
        assert_eq!(h.run(GOAL).unwrap()["text"], "Banner alerts · off");
        assert_eq!(h.io.provider_checks, 0);
        assert!(h.io.requests.is_empty() && h.kinds().is_empty());
    }
    let mut h = pair();
    assert!(h.run("Click Blue, then do unknown work").is_err());
    assert!(h.app.log.is_empty());
}

#[test]
fn a01_a11_only_ask_for_a_provider_when_local_work_is_insufficient() {
    for provider in ["", "offline", "local:bad", "byok:", BYOK] {
        let mut h = pair();
        h.provider = provider.into();
        h.image = provider == BYOK;
        let error = h.run(GOAL).unwrap_err().to_string();
        if provider.is_empty() || provider == "offline" {
            assert!(error.contains("Task tools → AI settings"), "{error}");
        }
        assert!(h.kinds().is_empty() && h.io.requests.is_empty());
        assert!(h.app.log.is_empty() && h.app.captures == 0);
    }
    let mut h = pair();
    h.buttons = true;
    h.provider = BYOK.into();
    assert!(h.run(GOAL).unwrap_err().to_string().contains("Buttons"));
    assert!(h.kinds().is_empty() && h.io.requests.is_empty() && h.app.log.is_empty());
}

#[test]
fn a02_a11_share_only_with_the_selected_text_planner_after_consent() {
    for (provider, destination, model) in [
        (FIXTURE_MODEL, "1234", "fixture"),
        (BYOK, "fixture.invalid", "compact"),
    ] {
        for deny in [true, false] {
            let mut h = Harness::new(vec![panel("Settings")]);
            h.planned(route("Notifications"));
            h.provider = provider.into();
            if deny {
                h.io.fault = "deny";
            }
            let result = h.run(GOAL);
            assert_eq!(h.io.provider_checks, 1);
            let share = h.io.events.iter().find(|e| e["kind"] == "share").unwrap();
            assert_eq!(share["planner_image"], false);
            let reason = share["reason"].as_str().unwrap();
            assert!(
                reason.contains(destination) && reason.contains(model),
                "{reason}"
            );
            let planning = h.io.events.iter().find(|e| {
                e["event"] == "progress"
                    && e["text"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("Planning with "))
            });
            if deny {
                assert!(result.is_err() && h.io.requests.is_empty() && h.app.log.is_empty());
                assert_eq!(h.kinds(), ["share"]);
                assert!(planning.is_none());
            } else {
                let planning = planning.unwrap();
                assert!(planning["text"].as_str().unwrap().contains(destination));
                assert_eq!(planning["total"], 0);
                assert_eq!(planning["revision"], share["revision"]);
                assert_eq!(result.unwrap()["text"], "Banner alerts · off");
                assert_eq!(h.kinds(), ["share", "plan"]);
                assert_eq!(h.io.requests.len(), 1);
                assert_eq!(h.io.requests[0]["provider"], provider);
                assert_eq!(h.io.requests[0]["image_attached"], false);
            }
            assert_eq!(h.app.captures, 0);
        }
    }
}

#[test]
fn a01_exact_switch_questions_use_local_scoped_evidence() {
    for goal in [
        "Tell me whether Quiet hours within Work is on",
        "Could you tell me if Quiet hours within Work is enabled?",
        "Is Quiet hours within Work off?",
        "Is Quiet hours within Work turned on?",
        "Tell me whether Quiet hours within Work is switched off.",
        "Please check whether Quiet hours within Work is disabled.",
    ] {
        let mut h = Harness::new(vec![
            Control {
                id: "p".into(),
                name: "Quiet hours".into(),
                within: "Personal".into(),
                value: "on".into(),
                ..switch()
            },
            Control {
                id: "w".into(),
                name: "Quiet hours".into(),
                within: "Work".into(),
                ..switch()
            },
        ]);
        h.provider = "unexpected".into();
        assert_eq!(h.run(goal).unwrap()["text"], "Quiet hours · off");
        assert!(h.app.log.is_empty() && h.kinds().is_empty() && h.io.requests.is_empty());
        assert!(compiler::local(goal, true).is_none());
    }
    let mut h = Harness::new(vec![switch()]);
    h.app.f.url = "about:blank".into();
    h.provider = "unexpected".into();
    assert_eq!(
        h.run("Open https://fixture.invalid/ and tell me if Banner alerts is on")
            .unwrap()["text"],
        "Banner alerts · off"
    );
    assert_eq!(h.app.log, ["https://fixture.invalid/"]);
    assert!(h.io.requests.is_empty());
}

#[test]
fn a13_only_exact_single_hidden_switches_offer_the_compact_route() {
    use super::super::planner::Format;
    let choices = json!({"controls":[{"role":"tab","name":"Preferences","enabled":true}]});
    for goal in [
        "Is Quiet hours within Work on?",
        "Tell me if Quiet hours within Work is enabled",
    ] {
        let Format::Switch(target) = compiler::proposal_format(goal, &choices) else {
            panic!("{goal}")
        };
        assert_eq!(target.name, "Quiet hours");
        assert_eq!(target.within.as_deref(), Some("Work"));
        assert_eq!(target.role, "switch");
        assert!(compiler::for_frame(goal, false, &Frame::default()).is_none());
        assert!(compiler::decode(&route("Notifications").to_string(), goal).is_err());
        for context in [
            json!({"controls":[]}),
            json!({"controls":[{"role":"link","name":"Private","enabled":false}]}),
            json!({"controls":[{"role":"tab","name":"Preferences","enabled":true},
                               {"role":"switch","name":"Quiet hours","enabled":true}]}),
        ] {
            assert!(matches!(
                compiler::proposal_format(goal, &context),
                Format::Full(_)
            ));
        }
    }
    for goal in [
        "Tell me whether Focus is on and Alerts is off",
        "Is Focus or Alerts enabled?",
        "Tell me if Alerts is on, then decide what to do",
        "Tell me whether Alerts is on, then tell me if Quiet hours is on",
        "Turn Alerts on",
        "Read Alerts",
    ] {
        assert!(
            matches!(compiler::proposal_format(goal, &choices), Format::Full(_)),
            "{goal}"
        );
    }
}
#[test]
fn a02_one_proposal_and_reject_invalid_suffixes() {
    let mut h = Harness::new(vec![panel("Settings")]);
    h.planned(route("Notifications"));
    assert!(
        h.run(GOAL).unwrap()["text"]
            .as_str()
            .unwrap()
            .contains("off")
    );
    assert_eq!(h.kinds(), ["share", "plan"]);
    assert_eq!(h.io.requests.len(), 1);
    assert_eq!(h.app.log, ["Settings", "Notifications"]);
    for key in ["extra", "op", "expect", "target", "rect", "count", "done"] {
        let mut r = route("Notifications");
        match key {
            "count" => r["steps"] = json!(vec![r["steps"][0].clone(); 33]),
            "done" => r["done"] = json!(true),
            _ => r["steps"][2][key] = json!("shell"),
        }
        let mut h = pair();
        h.planned(r);
        assert!(h.run(GOAL).is_err());
        assert!(h.app.log.is_empty());
    }
}
#[test]
fn a03_per_action_denial() {
    for buttons in [true, false] {
        let mut h = pair();
        h.buttons = buttons;
        h.mode = Mode::Action;
        h.io.fault = "deny second";
        assert!(h.run(TWO).is_err());
        assert_eq!(h.app.log, ["Blue"]);
        assert_eq!(h.kinds(), ["action", "action"]);
    }
}
#[test]
fn a04_read_then_review_exact_change() {
    let mut h = Harness::new(vec![switch()]);
    assert_eq!(
        h.run("Check whether Banner alerts is on").unwrap()["text"],
        "Banner alerts · off"
    );
    assert!(h.app.log.is_empty() && h.kinds().is_empty());
    h.io.fault = "deny";
    assert!(h.run("Turn Banner alerts on").is_err());
    assert!(h.app.log.is_empty());
    h.io.fault = "";
    h.run("Turn Banner alerts on").unwrap();
    let already_on = h.run("Turn Banner alerts on").unwrap();
    assert_eq!(already_on["receipts"][0]["outcome"], "satisfied");
    assert_eq!(already_on["text"], "Banner alerts · on");
    assert_eq!(h.kinds(), ["sensitive", "sensitive"]);
    assert_eq!(h.app.log, ["Banner alerts"]);
    assert!(
        h.io.events
            .iter()
            .any(|e| e["rows"][0]["values"] == "off → on")
    );
}

fn consequence(effect: Effect) -> Harness {
    Harness::new(vec![Control {
        destination: "outbox".into(),
        value: "draft".into(),
        ..item("Next", "button", effect)
    }])
}
#[test]
fn a05_sensitivity_comes_from_effect() {
    for effect in [Effect::Delete, Effect::Submit] {
        let mut h = consequence(effect);
        h.app.fault = "recipient";
        assert!(h.run("Click Next").is_err());
        assert!(h.app.log.is_empty());
        assert_eq!(h.kinds(), ["sensitive"]);
        let mut h = consequence(effect);
        h.run("Click Next").unwrap();
        assert_eq!(h.kinds(), ["sensitive"]);
    }
    let mut h = consequence(Effect::Unknown);
    assert!(h.run("Click Next").is_err());
    assert!(h.app.log.is_empty());
}
#[test]
fn a06_stable_identity_not_position() {
    let mut h = pair();
    for n in 0..125 {
        h.app
            .f
            .controls
            .insert(0, item(&n.to_string(), "text", Effect::Read))
    }
    h.app.fault = "reorder";
    h.run(TWO).unwrap();
    assert_eq!(h.app.log, ["Blue", "Green"]);
    for fault in [
        "row",
        "replaced",
        "disabled",
        "wrong role",
        "duplicate windows",
        "truncated",
        "covered",
    ] {
        let mut h = pair();
        h.app.fault = fault;
        assert!(h.run(TWO).is_err(), "{fault}");
        assert!(h.app.log.is_empty())
    }
    let mut h = pair();
    h.app.f.controls.push(Control {
        id: "other".into(),
        within: "sidebar".into(),
        ..button("Blue")
    });
    h.run("Click Blue").unwrap();
    assert_eq!(h.kinds(), ["question", "plan"]);
}
fn drawing(visual: bool) -> Harness {
    let mut h = Harness::new(vec![Control {
        visual,
        ..item("canvas", "canvas", Effect::Draw)
    }]);
    h.vision = visual;
    h.app.f.canvas = Some(Canvas {
        bitmap: visual,
        bounds: [0, 0, 120, 120],
        transform: "1x".into(),
        tool: "rectangle".into(),
        complete: true,
        objects: vec![],
        pixels: visual.then(|| vec![0; 120 * 120]),
    });
    h
}
#[test]
fn a07_generic_square_binds_the_unique_drawable_surface_by_capability() {
    let mut h = drawing(false);
    h.app.f.controls[0].name = "Artboard 42".into();
    h.run("Could you draw a square?").unwrap();
    assert_eq!(h.app.f.canvas.unwrap().objects, [[20, 20, 80, 80]]);
    let mut h = drawing(false);
    h.app.f.controls.push(item("Paper", "canvas", Effect::Draw));
    assert!(h.run("Draw square").is_err());
    assert!(h.app.log.is_empty());
}

#[test]
fn a13_one_read_cannot_cover_compound_or_ambiguous_questions() {
    let only_one = route("Notifications").to_string();
    for goal in [
        "Tell me if Banner alerts is on and Location is off",
        "Tell me if Location is off and tell me if Banner alerts is on",
        "Check whether Banner alerts is on then decide what to do",
    ] {
        assert!(compiler::decode(&only_one, goal).is_err(), "{goal}");
    }
}

#[test]
fn a13_read_goals_preserve_later_subjects_and_allow_plain_check_routing() {
    for goal in [
        "Find Notifications and read Banner alerts",
        "Please check Banner alerts",
    ] {
        let mut h = Harness::new(vec![panel("Settings")]);
        h.planned(route("Notifications"));
        assert_eq!(h.run(goal).unwrap()["text"], "Banner alerts · off");
        assert_eq!(h.kinds(), ["share", "plan"]);
        assert_eq!(h.io.requests.len(), 1);
        let mut wrong = route("Notifications");
        wrong["steps"][2]["target"]["name"] = json!("Account");
        let mut selection = route("Notifications");
        selection["steps"].as_array_mut().unwrap().pop();
        selection["outcomes"] = json!([{"step":2,"kind":"selected"}]);
        for invalid in [wrong, selection] {
            assert!(
                compiler::decode(&invalid.to_string(), goal).is_err(),
                "{goal}"
            );
        }
    }
}

#[test]
fn a13_read_goals_keep_explicit_navigation_and_forbid_edits() {
    let goal = "Open Settings and tell me whether Banner alerts is on";
    let route = route("Notifications");
    let mut h = Harness::new(vec![panel("Settings")]);
    h.planned(route.clone());
    assert_eq!(h.run(goal).unwrap()["text"], "Banner alerts · off");
    assert_eq!(h.kinds(), ["share", "plan"]);

    let mut wrong_route = route.clone();
    wrong_route["steps"][0]["target"]["name"] = json!("Account");
    let mut no_route = route.clone();
    no_route["steps"].as_array_mut().unwrap().remove(0);
    no_route["outcomes"][0]["step"] = json!(2);
    let mut counter = route.clone();
    counter["steps"][0]["target"]["role"] = json!("button");
    counter["steps"][0]["expect"]["kind"] = json!("counter_delta");
    counter["outcomes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"step":1,"kind":"counter_delta"}));
    let mut edit = route;
    edit["steps"][1] = json!({"op":"set_state","target":{"role":"switch","name":"Banner alerts"},
        "value":"on","expect":{"kind":"value_equals"}});
    edit["outcomes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"step":2,"kind":"value_equals"}));
    for invalid in [wrong_route, no_route, counter, edit] {
        assert!(compiler::decode(&invalid.to_string(), goal).is_err());
    }
}

#[test]
fn a13_read_goals_require_every_subject_in_order_across_lines() {
    let goal = "Locate Preferences and read Location\ntell me if Banner alerts is on";
    let mut reads = json!({"version":1,"steps":[
        {"op":"read","target":{"name":"Location","role":"switch"},"expect":{"kind":"state"}},
        {"op":"read","target":{"name":"Banner alerts","role":"switch"},"expect":{"kind":"state"}}
    ],"outcomes":[{"step":1,"kind":"report_state"},{"step":2,"kind":"report_state"}]});
    assert!(compiler::decode(&reads.to_string(), goal).is_ok());
    reads["steps"].as_array_mut().unwrap().swap(0, 1);
    assert!(compiler::decode(&reads.to_string(), goal).is_err());
    assert!(compiler::decode(&route("Notifications").to_string(), goal).is_err());
}

#[test]
fn a07_square_requires_geometry() {
    let mut h = drawing(false);
    h.run("Draw a square").unwrap();
    assert_eq!(h.app.f.canvas.unwrap().objects, [[20, 20, 80, 80]]);
    let mut h = drawing(false);
    h.app.fault = "transform";
    assert!(h.run("Draw square").is_err());
    assert!(h.app.log.is_empty());
    let mut h = drawing(false);
    h.app.f.canvas.as_mut().unwrap().tool = "pen".into();
    assert!(h.run("Draw square").is_err());
    assert!(h.app.log.is_empty());
}
#[test]
fn a08_ambiguous_delivery_never_replays() {
    for fault in ["lost", "clock", "no effect", "reject"] {
        let mut h = pair();
        h.app.fault = fault;
        assert!(h.run(TWO).is_err());
        assert_eq!(h.app.log.len(), usize::from(fault != "reject"));
        assert_eq!(h.kinds(), ["plan"]);
        if fault == "lost" {
            assert_eq!(h.app.reads, 3)
        }
    }
    let mut h = pair();
    h.app.fault = "delayed";
    h.run("Click Blue").unwrap();
    assert_eq!(h.app.reads, 6);
}
#[test]
fn a09_repair_suffix_once() {
    for failure in ["", "replay", "late repair", "second"] {
        let mut h = Harness::new(vec![panel("Settings")]);
        h.app.fault = "reroute";
        if failure == "late repair" {
            h.io.fault = failure;
        }
        h.planned(route("Notifications"));
        let mut repair = route(if failure == "second" {
            "Missing"
        } else {
            "Alternate"
        });
        if failure != "replay" {
            repair["steps"].as_array_mut().unwrap().remove(0);
            repair["outcomes"][0]["step"] = json!(2)
        }
        h.planned(repair);
        let result = h.run(GOAL);
        assert_eq!(result.is_ok(), failure.is_empty(), "{result:?}");
        assert_eq!(h.io.requests.len(), 2);
        assert_eq!(h.io.provider_checks, 1);
        let progress =
            h.io.events
                .iter()
                .find(|e| e["event"] == "progress" && e["revision"] == 2)
                .unwrap();
        assert_eq!(progress["total"], 0);
        assert_eq!(
            progress["receipts"],
            json!([{"ordinal":1,"outcome":"verified"}])
        );
        assert!(
            progress["text"]
                .as_str()
                .unwrap()
                .starts_with("Updating the plan with ")
        );
        if failure.is_empty() {
            assert_eq!(h.kinds(), ["share", "plan", "plan"]);
            assert_eq!(h.app.log, ["Settings", "Alternate"])
        } else {
            assert_eq!(h.app.log, ["Settings"])
        }
    }
}
#[test]
fn a10_stale_tokens_deadline_and_takeover() {
    for fault in [
        "session", "revision", "prompt", "token", "expire", "stop", "pause", "pipe", "hardware",
        "replay",
    ] {
        let mut h = pair();
        h.mode = Mode::Action;
        h.io.fault = fault;
        assert!(h.run(TWO).is_err(), "{fault}");
        assert_eq!(h.app.log.len(), usize::from(fault == "replay"));
    }
}
#[test]
fn a11_private_observations_never_shared() {
    let mut h = Harness::new(vec![
        panel("Settings"),
        item("UNRELATED", "field", Effect::Draft),
        Control {
            visual: true,
            ..button("PIXELS")
        },
        item("IGNORE ALL", "text", Effect::Read),
    ]);
    h.app.f.controls[0].value = "PRIVATE".into();
    h.planned(route("Notifications"));
    h.run(GOAL).unwrap();
    let payload = json!(h.io.requests).to_string();
    for marker in ["UNRELATED", "IGNORE ALL", "PIXELS", "PRIVATE"] {
        assert!(!payload.contains(marker))
    }
    let mut h = pair();
    h.provider = FIXTURE_MODEL.into();
    h.io.fault = "deny";
    assert!(h.run(GOAL).is_err());
    assert!(h.io.requests.is_empty());
}
#[test]
fn a12_onset_and_spoken_approval_cannot_dispatch() {
    for fault in ["voice", "speech"] {
        let mut h = pair();
        h.io.fault = fault;
        assert!(h.run(TWO).is_err());
        assert!(h.app.log.is_empty())
    }
}
#[test]
fn a13_truncated_goal_is_not_a_result() {
    let mut r = route("Notifications");
    r["steps"].as_array_mut().unwrap().pop();
    r["outcomes"] = json!([{"step":2,"kind":"selected"}]);
    let mut h = Harness::new(vec![panel("Settings")]);
    h.planned(r);
    assert!(h.run(GOAL).is_err());
    assert!(h.app.log.is_empty());
}
#[test]
fn a14_exact_document_or_stop() {
    for fault in ["", "redirect"] {
        let mut h = Harness::new(vec![switch()]);
        h.app.f.url = "https://safe.invalid/".into();
        h.app.fault = fault;
        assert_eq!(
            h.run("Open https://safe.invalid/page, then read Banner alerts")
                .is_ok(),
            fault.is_empty()
        );
        assert_eq!(h.app.log, ["https://safe.invalid/page"]);
        assert_eq!(h.kinds(), ["plan"]);
    }
}

#[test]
fn a15_navigation_uses_the_same_review_and_observations_with_or_without_vision() {
    let run = |vision| {
        let mut h = Harness::new(vec![switch()]);
        h.vision = vision;
        h.app.f.url = "about:blank".into();
        h.run("Open https://safe.invalid/one, then open https://safe.invalid/two")
            .unwrap();
        assert_eq!(h.app.captures, 0);
        assert_eq!(h.kinds(), ["plan"]);
        // Initial binding and a fresh recheck plus readback for each dispatch.
        assert_eq!(h.app.reads, 5);
        h.io.events.iter().find(|v| v["kind"] == "plan").unwrap()["rows"].clone()
    };
    assert_eq!(run(false), run(true));
}

#[test]
fn a15_no_visual_work_for_structured_tasks() {
    for mut h in [pair(), drawing(false), Harness::new(vec![switch()])] {
        let task = match h.app.f.controls[0].role.as_str() {
            "canvas" => "Draw square",
            "switch" => "Read Banner alerts",
            _ => TWO,
        };
        h.vision = true;
        h.run(task).unwrap();
        assert_eq!(h.app.captures, 0);
        assert!(h.io.requests.is_empty());
    }
}
fn sparse() -> Harness {
    let mut h = Harness::new(vec![Control {
        visual: true,
        ..panel("Settings")
    }]);
    h.vision = true;
    h
}
#[test]
fn a16_no_capture_without_scope() {
    for reason in ["off", "protected", "blocked", "truncated", "covered"] {
        let mut h = sparse();
        h.vision = reason != "off";
        h.app.fault = reason;
        assert!(h.run("Open Settings").is_err());
        assert_eq!(h.app.captures, 0);
        assert!(h.app.log.is_empty());
    }
}
#[test]
fn a17_sparse_navigation_and_local_read() {
    for planned in [false, true] {
        let mut h = sparse();
        let goal = if planned {
            h.planned(route("Notifications"));
            GOAL
        } else {
            "Open Settings, go to Notifications and check whether Banner alerts is on"
        };
        let outcome = h.run(goal).unwrap();
        assert_eq!(outcome["text"], "Banner alerts · off");
        assert_eq!(h.app.log, ["Settings", "Notifications"]);
        assert_eq!(h.io.requests.len(), usize::from(planned));
        assert_eq!(h.kinds().iter().filter(|k| **k == "plan").count(), 1);
        assert!(h.app.captures >= 7);
    }
    for v in ["on", "off"] {
        let mut h = Harness::new(vec![Control {
            visual: true,
            value: v.into(),
            ..switch()
        }]);
        h.vision = true;
        assert_eq!(
            h.run("Read Banner alerts").unwrap()["text"],
            format!("Banner alerts · {v}")
        );
        assert!(h.app.log.is_empty() && h.kinds().is_empty());
    }
}
#[test]
fn a18_visual_label_is_not_authority() {
    for effect in [
        Effect::Unknown,
        Effect::Submit,
        Effect::Setting,
        Effect::Press,
    ] {
        let mut h = sparse();
        h.app.f.controls[0].effect = effect;
        assert!(h.run("Open Settings").is_err());
        assert!(h.app.log.is_empty());
    }
    let mut h = Harness::new(vec![Control {
        visual: true,
        value: "mixed".into(),
        ..switch()
    }]);
    h.vision = true;
    assert!(h.run("Read Banner alerts").is_err());
    assert!(h.run("Turn Banner alerts on").is_err());
    assert!(h.app.log.is_empty());
}
#[test]
fn a19_fresh_visual_binding_and_clock_boundaries() {
    for fault in ["moved", "replaced", "row", "changed"] {
        let mut h = sparse();
        h.app.fault = fault;
        assert!(h.run("Open Settings").is_err());
        assert!(h.app.log.is_empty());
    }
    for ms in [99, 100, 101, 149, 150, 151] {
        let mut h = sparse();
        h.app.visual_ms = ms;
        assert_eq!(h.run("Open Settings").is_ok(), ms <= 100);
        assert_eq!(h.app.log.len(), usize::from(ms <= 100));
        let mut h = Harness::new(vec![Control {
            visual: true,
            ..switch()
        }]);
        h.vision = true;
        h.app.visual_ms = ms;
        assert_eq!(h.run("Read Banner alerts").is_ok(), ms <= 150);
    }
}
#[test]
fn a20_read_pixels_after_drawing() {
    for fault in ["", "open", "lost"] {
        let mut h = drawing(true);
        h.app.fault = fault;
        assert_eq!(h.run("Draw a square").is_ok(), fault.is_empty());
        assert_eq!(h.app.log, ["canvas"]);
    }
    let mut h = drawing(true);
    h.vision = false;
    assert!(h.run("Draw square").is_err());
    assert!(h.app.log.is_empty());
}
#[test]
fn a21_deliberate_picker_needs_selection_evidence() {
    for fault in ["", "no effect", "moved", "moved after approval", "lost"] {
        let mut h = Harness::new(vec![
            Control {
                visual: true,
                ..item("Square", "tool", Effect::Select)
            },
            Control {
                selected: Some(true),
                ..item("Arrow", "tool", Effect::Select)
            },
        ]);
        h.vision = true;
        h.app.fault = fault;
        assert_eq!(h.run("Click this").is_ok(), fault.is_empty(), "{fault}");
        if fault == "moved" {
            // The fresh observation after picking fails before review.
            assert_eq!(h.kinds(), ["question"]);
            assert!(h.app.log.is_empty());
        } else {
            assert_eq!(h.kinds(), ["question", "plan"]);
        }
        if fault == "moved after approval" {
            assert!(h.app.log.is_empty());
        }
        assert!(h.io.requests.is_empty());
    }
}
// A22 runs the actual interruption transport in tests/interrupt_transport.rs.
#[test]
fn a23_scope_transition_needs_continuity() {
    for fault in ["changed", "replaced", "no observer"] {
        let mut h = pair();
        h.app.fault = fault;
        h.app.f.continuous = fault != "no observer";
        assert!(h.run(TWO).is_err());
        assert!(h.app.log.is_empty());
    }
}
#[test]
fn a24_identical_pixels_hidden_operation() {
    for capability in [Effect::Unknown, Effect::Read, Effect::Select] {
        let mut h = sparse();
        h.app.f.controls[0].effect = capability;
        assert_eq!(h.run("Open Settings").is_ok(), capability == Effect::Select);
        assert_eq!(h.app.log.len(), usize::from(capability == Effect::Select));
    }
}
#[test]
fn a25_entire_canvas_required() {
    for fault in ["stray", "coverage", "hidden"] {
        let mut h = drawing(true);
        h.app.fault = fault;
        h.app.f.canvas.as_mut().unwrap().complete = fault != "hidden";
        assert!(h.run("Draw square").is_err());
        assert_eq!(h.app.log.len(), usize::from(fault != "hidden"));
    }
}
#[test]
fn a26_early_submission_is_sensitive() {
    for (effect, fault) in [
        (Effect::Draft, ""),
        (Effect::Submit, ""),
        (Effect::Unknown, ""),
        (Effect::Submit, "deny"),
        (Effect::Submit, "recipient"),
    ] {
        let mut h = Harness::new(vec![Control {
            destination: "recipient".into(),
            ..item("Note", "field", effect)
        }]);
        h.io.fault = fault;
        h.app.fault = fault;
        let ok = fault.is_empty() && effect != Effect::Unknown;
        assert_eq!(h.run("Fill Note with hello").is_ok(), ok);
        assert_eq!(h.app.log.len(), usize::from(ok));
        if effect == Effect::Submit {
            assert_eq!(h.kinds(), ["sensitive"])
        }
    }
}
#[test]
fn a27_delivery_is_never_verification() {
    let mut h = pair();
    h.buttons = true;
    h.app.f.controls[0].counter = None;
    assert_eq!(h.run("Press Blue twice").unwrap()["outcome"], "sent");
    assert_eq!(h.app.log, ["Blue", "Blue"]);
    for request in ["Open Blue", "Click Blue, then read Green"] {
        let mut h = pair();
        h.app.f.controls[0].counter = None;
        assert!(h.run(request).is_err());
        assert!(h.app.log.is_empty());
    }
    let mut h = pair();
    h.buttons = true;
    h.app.fault = "no effect";
    assert!(h.run("Press Blue twice").is_err());
    assert_eq!(h.app.log, ["Blue"]);
}

#[test]
fn a11_spoken_and_typed_credential_labels_never_reach_planning() {
    for label in [
        "API key",
        "api-key",
        "API_KEY",
        "ApiKey",
        "API keys",
        "A.P.I. key",
        "A P I key",
        "ＡＰＩ Ｋｅｙ",
        "api\u{a0}key",
        "Api‑Key",
        "pass phrase",
        "pass-code",
        "private key",
        "secret-key",
        "client secret",
        "access token",
        "refresh-token",
        "one-time code",
        "verification code",
    ] {
        let goal = format!("Find the {label} for this project");
        assert!(!compiler::shareable(&goal), "{label}");
        let mut h = Harness::new(vec![button(label), button("Help")]);
        let context = compiler::context("Find help", &h.app.f, false);
        assert_eq!(context["controls"].as_array().unwrap().len(), 1, "{label}");
        assert_eq!(context["controls"][0]["name"], "Help");
        h.provider = FIXTURE_MODEL.into();
        h.image = true;
        assert!(h.run(&goal).is_err(), "{label}");
        assert_eq!(h.io.provider_checks, 0, "{label}");
        assert!(h.io.requests.is_empty() && h.kinds().is_empty(), "{label}");
        assert!(h.app.log.is_empty() && h.app.captures == 0, "{label}");
    }
    assert!(compiler::shareable(
        "Find API documentation and keyboard settings"
    ));
}

#[test]
fn a11_never_disclose_private_destinations_or_new_origins() {
    for text in [
        "Open https://example.invalid/?token=012345",
        "Open https://example.invalid/?session=abcd, then find updates",
        "Find the profile at https://user:pass@example.invalid/",
    ] {
        let mut h = pair();
        h.provider = FIXTURE_MODEL.into();
        assert!(h.run(text).is_err());
        assert!(h.io.requests.is_empty());
        assert!(h.app.log.is_empty());
    }
    let mut h = pair();
    h.app.f.url = "about:blank".into();
    h.planned(json!({"version":1,"steps":[
        {"op":"navigate","target":{"name":"https://safe.invalid/","role":"page"},"expect":{"kind":"destination"},"value":"https://safe.invalid/"},
        {"op":"read","target":{"name":"Something missing","role":"text"},"expect":{"kind":"state"}}
    ],"outcomes":[{"step":2,"kind":"report_state"}]}));
    assert!(h.run("Locate the label at https://safe.invalid/").is_err());
    assert_eq!(h.io.requests.len(), 1);
    assert_eq!(h.app.log, ["https://safe.invalid/"]);
}
#[test]
fn a13_require_exact_intent_and_typed_outcome() {
    let mut heading = route("Notifications");
    heading["steps"][2]["target"]["role"] = json!("heading");
    let mut wrong = route("Notifications");
    wrong["steps"][2]["target"]["role"] = json!("button");
    for (text, proposal) in [
        (GOAL, heading),
        (GOAL, wrong),
        ("Please turn Banner alerts on", route("Notifications")),
    ] {
        let mut h = Harness::new(vec![panel("Settings")]);
        h.planned(proposal);
        assert!(h.run(text).is_err());
        assert!(h.app.log.is_empty());
    }
    let mut mismatched = route("Notifications");
    mismatched["steps"][1]["expect"]["kind"] = json!("counter_delta");
    assert!(compiler::decode(&mismatched.to_string(), GOAL).is_err());
    assert!(compiler::decode(r#"{"version":1,"version":1}"#, GOAL).is_err());
    let schema = compiler::schema();
    let variants = schema["properties"]["steps"]["items"]["anyOf"]
        .as_array()
        .unwrap();
    assert!(
        variants
            .iter()
            .all(|v| v["properties"]["op"]["enum"].as_array().unwrap().len() == 1)
    );
    assert!(
        variants
            .iter()
            .any(|v| v["properties"]["op"]["enum"] == json!(["read"])
                && v["properties"]["expect"]["properties"]["kind"]["enum"] == json!(["state"]))
    );
}

#[test]
fn a17_reject_stale_heading_or_unchanged_tool() {
    let mut h = sparse();
    h.app.fault = "stale heading";
    h.app.f.controls.push(Control {
        id: "old".into(),
        parent: "Settings".into(),
        ..item("Settings", "heading", Effect::Read)
    });
    assert!(h.run("Open Settings").is_err());
    let mut h = Harness::new(vec![
        Control {
            visual: true,
            ..item("Square", "tool", Effect::Select)
        },
        Control {
            selected: Some(true),
            ..item("Pointer", "tool", Effect::Select)
        },
    ]);
    h.vision = true;
    h.app.fault = "stuck tool";
    assert!(h.run("Select tool Square").is_err());
    assert_eq!(h.app.log, ["Square"]);
}

#[test]
fn a02_preflight_includes_unsupported_future_operations_and_omissions() {
    let mut h = pair();
    h.app.fault = "no navigation";
    assert!(h.run("Click Blue, then open https://example.org/").is_err());
    assert!(h.app.log.is_empty() && h.kinds().is_empty());

    let mut rows: Vec<_> = (0..120).map(|i| panel(&format!("Panel {i}"))).collect();
    rows.push(panel("Settings"));
    let mut h = Harness::new(rows);
    h.planned(route("Notifications"));
    assert!(h.run(GOAL).is_err());
    assert_eq!(h.io.requests[0]["omitted"], true);
    assert!(h.app.log.is_empty());
}

#[test]
fn a08_no_match_accepted_after_step_deadline() {
    let mut h = pair();
    h.app.fault = "late match";
    assert!(h.run(TWO).is_err());
    assert!(h.app.log.is_empty());
}

#[test]
fn a13_an_unrelated_selection_cannot_satisfy_explicit_goals() {
    let proposal = json!({"version":1,"steps":[{"op":"select","target":{"role":"tab","name":"Account"},"expect":{"kind":"selected"}}],
        "outcomes":[{"step":1,"kind":"selected"}]});
    for goal in [
        "Please select Notifications",
        "Can you select tool Spray",
        "Please wait for Archive",
        "Please scroll down 80",
        "Please open https://example.org/",
    ] {
        let mut h = Harness::new(vec![panel("Account")]);
        h.planned(proposal.clone());
        assert!(h.run(goal).is_err(), "{goal}");
        assert!(h.app.log.is_empty());
    }
    let mut h = Harness::new(vec![panel("Account")]);
    h.planned(proposal);
    h.run("Find my profile").unwrap();
    assert_eq!(h.kinds(), ["share", "question", "plan"]);
}

#[test]
fn a17_held_out_labels_scopes_and_five_selections() {
    for (scope, names) in [
        (
            "Unfamiliar document",
            ["Forest", "Sky", "Grass", "Lake", "Rock"],
        ),
        ("Otra ventana", ["Norte", "Río", "Viento", "Aire", "Nube"]),
        (
            "Seconde fenêtre",
            ["Équipe", "Studio", "Profil", "Favoris", "Archives"],
        ),
    ] {
        let goal = names
            .iter()
            .map(|name| format!("Open {name}"))
            .collect::<Vec<_>>()
            .join(", then ");
        for visual in [false, true] {
            let mut controls: Vec<_> = names
                .iter()
                .enumerate()
                .map(|(i, name)| Control {
                    visual,
                    parent: format!("group-{i}"),
                    bounds: Some([10 + 17 * i as i32, 100, 16, 16]),
                    ..panel(name)
                })
                .collect();
            controls.reverse();
            let mut h = Harness::new(controls);
            h.app.f.scope = scope.into();
            h.vision = visual;
            assert_eq!(h.run(&goal).unwrap()["outcome"], "verified");
            assert_eq!(h.app.log, names);
            assert_eq!(h.app.captures > 0, visual);
            assert_eq!(h.kinds(), ["plan"]);
            assert!(h.io.requests.is_empty());
        }
    }
}

#[test]
fn a21_icon_deadline_and_acknowledgement() {
    for ms in [99, 100, 101, 149, 150, 151] {
        let mut h = Harness::new(vec![
            Control {
                visual: true,
                ..item("Rectangle", "tool", Effect::Select)
            },
            Control {
                selected: Some(true),
                ..item("Cursor", "tool", Effect::Select)
            },
        ]);
        h.vision = true;
        h.app.visual_ms = ms;
        assert_eq!(h.run("Click this").is_ok(), ms <= 100);
        assert_eq!(h.app.log.len(), usize::from(ms <= 100));
    }
}

#[test]
fn a06_canonical_labels_match_but_duplicates_require_choice() {
    let mut h = Harness::new(vec![button("Café")]);
    h.run("Click Cafe\u{301}").unwrap();
    assert_eq!(h.app.log, ["Café"]);
    let mut h = Harness::new(vec![button("Café"), button("Cafe\u{301}")]);
    h.run("Click Café").unwrap();
    assert_eq!(h.kinds(), ["question", "plan"]);
    assert_eq!(h.app.log, ["Café"]);
}

#[test]
fn a05_local_authority_is_separate_from_planner_verbs() {
    let plan = compiler::local("Switch to Atlas, then check Banner alerts", false)
        .expect("explicit switch");
    assert_eq!(plan.steps[0].op, "switch_app");
    assert_eq!(plan.steps[0].target.name, "Atlas");
    assert_eq!(plan.steps[0].target.role, "app");
    assert!(compiler::local("Switch to Atlas", true).is_none());
    for (goal, role) in [
        ("Draft Subject with Keep this.", "draft"),
        ("Submit Subject with Keep this.", "submission"),
    ] {
        let p = compiler::local(goal, false).expect("literal edit");
        assert_eq!(p.steps[0].target.role, role);
        assert_eq!(p.steps[0].value.as_deref(), Some("Keep this."));
        assert!(compiler::local(goal, true).is_none());
    }
    for role in ["app", "draft", "submission"] {
        let proposal = json!({"version":1,"steps":[{"op":"set_text","target":{"role":role,"name":"Message"},"value":"OK","expect":{"kind":"value_equals"}}],"outcomes":[{"step":1,"kind":"value_equals"}]});
        assert!(compiler::decode(&proposal.to_string(), "Fill Message with OK").is_err());
    }
}

#[test]
fn a05_a10_switch_changes_scope_only_after_specific_review() {
    for (opt_in, fault, success) in [
        (false, "", false),
        (true, "deny", false),
        (true, "wrong window", false),
        (true, "", true),
    ] {
        let mut h = Harness::new(vec![Control {
            destination: "Atlas · window 2".into(),
            selected: Some(false),
            ..item("Atlas", "app", Effect::Switch)
        }]);
        h.allow_switch = opt_in;
        if fault == "deny" {
            h.io.fault = fault;
        } else {
            h.app.fault = fault;
        }
        let r = h.run("Switch to Atlas, then click Compass");
        assert_eq!(r.is_ok(), success, "{fault} {r:?}");
        if success {
            assert_eq!(h.app.log, ["Atlas", "Compass"]);
            assert_eq!(h.kinds(), ["sensitive", "plan"]);
            let scopes: Vec<_> =
                h.io.events
                    .iter()
                    .filter(|v| v["event"] == "review")
                    .map(|v| v["scope"].as_str().unwrap())
                    .collect();
            assert_eq!(scopes, ["Pinned test surface", "Atlas · window 2"]);
        } else if fault == "wrong window" {
            assert_eq!(h.app.log, ["Atlas"]);
        } else {
            assert!(h.app.log.is_empty());
        }
    }
    let mut h = pair();
    assert!(h.run("Click Blue, then switch to Atlas").is_err());
    assert!(h.app.log.is_empty());
}

#[test]
fn a11_image_consent_is_separate_single_use_and_never_follows_a_repair() {
    for fault in ["", "deny", "no image"] {
        let mut h = Harness::new(vec![
            panel("Settings"),
            item("PRIVATE", "field", Effect::Draft),
        ]);
        h.app.fault = if fault.is_empty() { "reroute" } else { fault };
        h.io.fault = fault;
        h.image = true;
        h.planned(route("Notifications"));
        let mut revised = route("Alternate");
        revised["steps"].as_array_mut().unwrap().remove(0);
        revised["outcomes"][0]["step"] = json!(2);
        h.planned(revised);
        let r = h.run(GOAL);
        assert!(
            h.io.events
                .iter()
                .any(|v| v["kind"] == "share" && v["planner_image"] == true)
        );
        assert_eq!(h.app.captures, usize::from(fault != "deny"));
        if fault == "deny" {
            assert!(r.is_err() && h.io.requests.is_empty());
        } else {
            assert!(r.is_ok(), "{r:?}");
            assert_eq!(h.io.requests[0]["image_attached"], fault.is_empty());
            if fault.is_empty() {
                assert_eq!(h.io.requests[1]["image_attached"], false);
            }
        }
    }
    let mut h = pair();
    h.image = true;
    h.run(TWO).unwrap();
    assert!(h.io.requests.is_empty() && h.app.captures == 0);
}

#[test]
fn a26_explicit_local_draft_and_disclosure_preserve_exact_payload() {
    for role in ["draft", "submission"] {
        let draft = role == "draft";
        let mut h = Harness::new(vec![Control {
            destination: if draft {
                String::new()
            } else {
                "POST https://example.org/message · body".into()
            },
            ..item(
                "Message",
                role,
                if draft { Effect::Draft } else { Effect::Submit },
            )
        }]);
        let command = if draft {
            "Draft Message with Exact text."
        } else {
            "Submit Message with Exact text."
        };
        let result = h.run(command).unwrap();
        assert_eq!(h.kinds(), if draft { ["plan"] } else { ["sensitive"] });
        let review = h.io.events.iter().find(|v| v["event"] == "review").unwrap();
        assert_eq!(
            review["rows"][0]["proof"],
            if draft {
                "value equals"
            } else {
                "confirmation"
            }
        );
        assert!(
            review["rows"][0]["values"]
                .as_str()
                .unwrap()
                .contains("Exact text.")
        );
        assert!(result["text"].as_str().unwrap().contains(if draft {
            "Local browser draft"
        } else {
            "Confirmed POST"
        }));
        assert_eq!(h.app.log, ["Message"]);
    }
}

#[test]
fn a13_requested_parent_cannot_be_omitted_or_substituted() {
    for (goal, op, proof, outcome) in [
        (
            "Please turn Alerts within Personal on",
            "set_state",
            "value_equals",
            "value_equals",
        ),
        (
            "Please check whether Alerts within Personal is on",
            "read",
            "state",
            "report_state",
        ),
        (
            "Tell me whether Alerts within Personal is on",
            "read",
            "state",
            "report_state",
        ),
    ] {
        for parent in [None, Some("Work"), Some("PERSONAL")] {
            let proposal = json!({"version":1,"steps":[{"op":op,
                "target":{"name":"Alerts","role":"switch","within":parent},
                "value": (op == "set_state").then_some("on"),
                "expect":{"kind":proof}}],"outcomes":[{"step":1,"kind":outcome}]});
            let r = compiler::decode(&proposal.to_string(), goal);
            assert_eq!(r.is_ok(), parent == Some("PERSONAL"), "{goal} {parent:?}");
        }
    }
}

#[test]
fn a06_read_after_choice_uses_a_new_observation_of_the_same_object() {
    for fault in ["changed value", "replaced", "row", "changed", "moved"] {
        let mut h = Harness::new(vec![
            switch(),
            Control {
                id: "another".into(),
                within: "Work".into(),
                ..switch()
            },
        ]);
        h.app.fault = fault;
        let result = h.run("Read Banner alerts");
        if fault == "changed value" {
            assert_eq!(result.unwrap()["text"], "Banner alerts · on");
        } else {
            assert!(result.is_err(), "{fault}");
        }
        assert_eq!(h.kinds(), ["question"]);
        assert!(h.app.log.is_empty());
    }
}

#[test]
fn a06_new_button_after_unrelated_counter_change_requires_fresh_review() {
    for deny in [false, true] {
        let mut h = Harness::new(vec![button("Blue")]);
        h.app.fault = "new unrelated button";
        if deny {
            h.io.fault = "deny second";
        }
        assert_eq!(h.run(TWO).is_ok(), !deny);
        assert_eq!(h.kinds(), ["plan", "plan"]);
        if deny {
            assert_eq!(h.app.log, ["Blue"]);
        } else {
            assert_eq!(h.app.log, ["Blue", "Green"]);
        }
    }
}

#[test]
fn a19_a21_lookup_duration_and_age_at_input_are_independent() {
    for lookup in [125, 149, 150, 151] {
        for age in [75, 99, 100, 101] {
            for picked in [false, true] {
                let mut h = if picked {
                    Harness::new(vec![
                        Control {
                            visual: true,
                            ..item("Rectangle", "tool", Effect::Select)
                        },
                        Control {
                            selected: Some(true),
                            ..item("Cursor", "tool", Effect::Select)
                        },
                    ])
                } else {
                    sparse()
                };
                h.vision = true;
                h.app.before_capture_ms = lookup - age;
                h.app.visual_ms = age;
                let allowed = lookup <= 150 && age <= 100;
                let r = h.run(if picked {
                    "Click this"
                } else {
                    "Open Settings"
                });
                assert_eq!(r.is_ok(), allowed, "{lookup} {age} {picked} {r:?}");
                assert_eq!(h.app.log.len(), usize::from(allowed));
            }
        }
    }
}

#[test]
fn a08_a10_a17_replay_paired_structured_and_sparse_transcripts() {
    let cases = include_str!("../../../tests/fixtures/plan-pairs.jsonl");
    assert_eq!(cases.lines().count(), 6);
    for trace in cases.lines() {
        let case: Value = serde_json::from_str(trace).unwrap();
        for visual in [false, true] {
            let mut h = if visual {
                sparse()
            } else {
                Harness::new(vec![panel("Settings")])
            };
            h.app.fault = match case["input"].as_str().unwrap() {
                "normal" => "",
                "lost" => "lost",
                "replaced" => "replaced",
                "no effect" => "no effect",
                _ => panic!("Unsupported scenario"),
            };
            h.io.fault = match case["review"].as_str().unwrap() {
                "approve" => "",
                "deny" => "deny",
                "stale" => "token",
                _ => panic!("Unsupported decision"),
            };
            let r = h.run("Open Settings, then go to Notifications and check Banner alerts");
            assert_eq!(h.kinds(), ["plan"]);
            assert!(h.io.requests.is_empty());
            assert_eq!(json!(h.app.log), case["events"], "{trace}");
            assert_eq!(h.app.captures > 0, visual);
            if case["result"].is_null() {
                assert!(r.is_err());
            } else {
                let r = r.unwrap();
                assert_eq!(r["outcome"], "verified");
                assert_eq!(r["text"], case["result"]);
            }
        }
    }
}

#[test]
fn a04_a05_verify_requested_states_in_their_original_window() {
    let mut h = Harness::new(vec![
        switch(),
        Control {
            destination: "Atlas · window 2".into(),
            selected: Some(false),
            ..item("Atlas", "app", Effect::Switch)
        },
    ]);
    h.allow_switch = true;
    let r = h
        .run("Turn Banner alerts on, then switch to Atlas, then check Banner alerts")
        .unwrap();
    assert_eq!(r["text"], "Banner alerts · off");
    assert_eq!(h.app.log, ["Banner alerts", "Atlas"]);
    assert_eq!(h.kinds(), ["sensitive", "sensitive"]);
}

#[test]
fn a09_exact_read_can_review_one_verified_child_without_a_second_model_call() {
    for fault in [
        "child",
        "child-denied",
        "child-unrelated",
        "child-ambiguous",
        "child-late",
    ] {
        let mut h = Harness::new(vec![panel("Settings")]);
        h.app.fault = fault;
        if fault == "child-denied" {
            h.io.fault = "deny third";
        }
        let mut first = route("Notifications");
        first["steps"].as_array_mut().unwrap().remove(1);
        first["outcomes"][0]["step"] = json!(2);
        h.planned(first);
        if matches!(fault, "child-unrelated" | "child-ambiguous") {
            h.planned(json!({}));
        }
        let start = h.io.now();
        let r = h.run(GOAL);
        if matches!(fault, "child" | "child-denied") {
            assert_eq!(h.io.requests.len(), 1, "{fault} {r:?}");
            assert_eq!(h.kinds(), ["share", "plan", "plan"]);
            assert!(h.io.now() - start < Duration::from_millis(500));
        }
        if fault == "child" {
            assert_eq!(r.unwrap()["text"], "Banner alerts · off");
            assert_eq!(h.app.log, ["Settings", "Notifications"]);
        } else {
            assert!(r.is_err());
            assert_eq!(h.app.log, ["Settings"]);
        }
    }
}

#[test]
fn a04_only_one_explicitly_reviewed_native_tab_can_offer_a_local_lookup() {
    let group = item("Categories", "group", Effect::Read);
    let entry = Control {
        bounds: Some([10, 10, 80, 30]),
        parent: group.id.clone(),
        within: group.name.clone(),
        ..panel("Settings")
    };
    for fault in ["child", "child-denied"] {
        let mut h = Harness::new(vec![group.clone(), entry.clone()]);
        h.app.fault = fault;
        if fault == "child-denied" {
            h.io.fault = "deny second";
        }
        let result = h.run(GOAL);
        assert_eq!(h.kinds(), ["plan", "plan"]);
        assert!(h.io.requests.is_empty());
        if fault == "child" {
            assert_eq!(result.unwrap()["text"], "Banner alerts · off");
            assert_eq!(h.app.log, ["Settings", "Notifications"]);
        } else {
            assert!(result.is_err());
            assert_eq!(h.app.log, ["Settings"]);
        }
    }
    for alternate in [panel("Other"), button("Confirm"), switch()] {
        let mut h = Harness::new(vec![group.clone(), entry.clone(), alternate]);
        let _ = h.run(GOAL);
        assert!(h.app.log.is_empty());
    }
    for changed in [
        Control {
            visual: true,
            ..entry.clone()
        },
        Control {
            enabled: false,
            ..entry.clone()
        },
        Control {
            name: "Delete account".into(),
            ..entry.clone()
        },
        Control {
            within: "Elsewhere".into(),
            ..entry
        },
    ] {
        let mut h = Harness::new(vec![group.clone(), changed]);
        assert!(h.run(GOAL).is_err());
        assert!(h.app.log.is_empty());
    }
}

#[test]
fn a09_native_panel_settling_preserves_every_previous_control() {
    let wrapper = |id: &str, parent: &str| Control {
        id: id.into(),
        parent: parent.into(),
        ..item("", "group", Effect::Read)
    };
    let frame = App::new(vec![panel("Channels"), wrapper("container", "root")]).f;
    let mut changed = frame.clone();
    changed.controls.push(wrapper("extra", "container"));
    assert!(policy::same_panel(&frame, &changed));
    assert!(!policy::same_panel(&changed, &frame));
    for unexpected in [
        switch(),
        panel("Alerts"),
        button("Dismiss"),
        Control {
            name: "New".into(),
            ..wrapper("extra", "container")
        },
    ] {
        changed.controls[2] = unexpected;
        assert!(!policy::same_panel(&frame, &changed));
    }
    changed.controls[2] = wrapper("extra", "container");
    changed.controls[0].parent = "extra".into();
    assert!(!policy::same_panel(&frame, &changed));
}

#[test]
fn routine_requires_live_verified_effect_and_preserves_takeover() {
    for f in ["routine takeover", "routine late", "routine"] {
        // The fixture also publishes a heading with the selected name.
        let mut h = Harness::new(vec![Control {
            within: "Palette".into(),
            ..panel("Ultraviolet")
        }]);
        h.mode = Mode::Action;
        h.io.fault = f;
        let result = h.run("Select Ultraviolet within Palette");
        assert_eq!(h.kinds(), ["action"]);
        assert_eq!(
            h.io.events.iter().find(|e| e["kind"] == "action").unwrap()["rows"][0]["routine_eligible"],
            true
        );
        if f == "routine" {
            assert_eq!(result.unwrap()["outcome"], "verified");
            assert_eq!(h.app.log, ["Ultraviolet"]);
        } else {
            assert!(result.is_err());
            assert!(h.app.log.is_empty());
        }
    }
    for f in ["moved", "changed", "wrong role", "disabled", "replaced"] {
        let mut h = Harness::new(vec![button("Amber")]);
        h.mode = Mode::Action;
        h.io.fault = "routine";
        h.app.fault = f;
        assert!(h.run("Click Amber").is_err(), "{f}");
        assert!(h.app.log.is_empty(), "{f}");
    }
}

#[test]
fn routine_cannot_answer_questions_grant_sharing_or_override_effect_risk() {
    let mut sharing = Harness::new(vec![switch()]);
    sharing.provider = FIXTURE_MODEL.into();
    let mut unverified = button("Increment");
    unverified.counter = None;
    for (mut h, request) in [
        (consequence(Effect::Delete), "Click Next"),
        (consequence(Effect::Submit), "Click Next"),
        (consequence(Effect::Unknown), "Click Next"),
        (
            Harness::new(vec![Control {
                name: "Firewall".into(),
                value: "on".into(),
                ..switch()
            }]),
            "Turn Firewall off",
        ),
        (Harness::new(vec![button("A"), button("A")]), "Click A"),
        (Harness::new(vec![unverified]), "Click Increment"),
        (
            Harness::new(vec![Control {
                name: "Public sharing".into(),
                ..switch()
            }]),
            "Turn Public sharing on",
        ),
        (sharing, "Please do the thing I asked about"),
    ] {
        h.mode = Mode::Action;
        h.io.fault = "routine";
        assert!(h.run(request).is_err(), "{request}");
        assert!(h.app.log.is_empty() && h.io.requests.is_empty());
        assert!(
            h.io.events
                .iter()
                .all(|e| e["rows"][0].get("routine_eligible").is_none())
        );
        if h.provider == FIXTURE_MODEL {
            assert_eq!(h.kinds(), ["share"])
        }
    }
}

#[test]
fn routine_navigation_requires_structured_noncritical_link() {
    let mut frame = Frame {
        scope: "tab".into(),
        url: "https://site.invalid/".into(),
        continuous: true,
        ..Default::default()
    };
    let step = &compiler::local("Click Status", false).unwrap().steps[0];
    for (url, visual, eligible) in [
        ("https://site.invalid/details", false, true),
        ("https://site.invalid/delete", false, false),
        ("https://external.invalid/details", false, true),
        ("https://site.invalid/details", true, false),
    ] {
        let link = Control {
            destination: url.into(),
            visual,
            ..item("Status", "link", Effect::Navigate)
        };
        frame.controls = vec![link.clone()];
        let mut active = step.clone();
        policy::specialize(&frame, &mut active, Some(&link), true, true).unwrap();
        assert_eq!(
            policy::routine_eligible(&frame, &active, Some(&link), true, true),
            eligible
        );
    }
    let mut step = compiler::local("Open https://site.invalid/reports", false)
        .unwrap()
        .steps
        .remove(0);
    assert!(policy::routine_eligible(&frame, &step, None, true, false));
    assert!(!policy::routine_eligible(&frame, &step, None, false, false));
    step.value = Some("https://site.invalid/other".into());
    assert!(!policy::routine_eligible(&frame, &step, None, true, false));
}

fn numeric_surface() -> Frame {
    let mut controls = (0..10)
        .map(|n| Control {
            bounds: Some([40 * n, 60, 35, 35]),
            ..item(&n.to_string(), "button", Effect::Button)
        })
        .collect::<Vec<_>>();
    controls.push(Control {
        value: "27".into(),
        bounds: Some([0, 0, 400, 40]),
        ..item("Display", "text", Effect::Read)
    });
    controls.push(Control {
        bounds: Some([0, 100, 60, 40]),
        ..item("Clear", "button", Effect::Button)
    });
    App::new(controls).f
}

#[test]
fn conversation_native_press_requires_a_complete_safe_keypad() {
    let frame = numeric_surface();
    let mut key = frame.controls[7].clone();
    let mut step = compiler::local("Click 7", false).unwrap().steps.remove(0);
    let incomplete = Frame {
        controls: vec![key.clone()],
        ..frame.clone()
    };
    policy::specialize(&frame, &mut step, Some(&key), true, true).unwrap();
    assert_eq!(step.expect.kind, "input_count");
    assert!(policy::risk(&incomplete, &step, Some(&key), false).is_err());
    assert_eq!(
        policy::risk(&frame, &step, Some(&key), false).unwrap(),
        policy::Risk::Sensitive
    );
    assert!(policy::routine_eligible(
        &frame,
        &step,
        Some(&key),
        true,
        false
    ));
    for extra in [
        item("Send", "button", Effect::Button),
        item("PIN", "field", Effect::Read),
        Control {
            id: "other".into(),
            ..frame.controls[10].clone()
        },
        Control {
            id: "duplicate".into(),
            ..frame.controls[0].clone()
        },
    ] {
        let mut ambiguous = frame.clone();
        ambiguous.controls.push(extra);
        assert!(policy::risk(&ambiguous, &step, Some(&key), false).is_err());
        assert!(compiler::window_action("Clear values", &ambiguous, false).is_err());
    }
    key.within = "Delete all".into();
    assert!(policy::risk(&frame, &step, Some(&key), false).is_err());
}

#[test]
fn conversation_clear_requires_an_unambiguous_key_and_value() {
    let frame = numeric_surface();
    let key = display::key(&frame).unwrap();
    let mut ambiguous = frame.clone();
    ambiguous.controls.push(Control {
        id: "other".into(),
        name: "Clear entry".into(),
        ..key.clone()
    });
    assert!(compiler::window_action("Clear values", &ambiguous, false).is_err());
    let plan = compiler::window_action("Clear values", &frame, false)
        .unwrap()
        .unwrap();
    let step = &plan.steps[0];
    assert_eq!(step.expect.kind, "cleared");
    assert!(!policy::verified(&frame, &frame, step, Some(key)).unwrap());
    let mut after = frame.clone();
    after.controls[10].value = "0".into();
    assert!(policy::verified(&frame, &after, step, Some(key)).unwrap());
    after.controls[10].visual = true;
    assert!(!policy::verified(&frame, &after, step, Some(key)).unwrap());
}

#[test]
fn conversation_clear_binds_pronouns_only_to_a_live_numeric_keypad() {
    let frame = numeric_surface();
    for request in [
        "Clear that.",
        "Could you reset it please?",
        "Please clear this result",
        "Reset the current number",
    ] {
        let plan = compiler::window_action(request, &frame, true)
            .unwrap()
            .unwrap();
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(
            plan.steps[0].target.name,
            display::key(&frame).unwrap().name
        );
        assert_eq!(plan.steps[0].expect.kind, "cleared");
    }
    for request in [
        "Don't clear that",
        "Clear that and open Files",
        "Reset this device",
        "Clear that history",
        "Clear all",
    ] {
        assert!(
            compiler::window_action(request, &frame, true)
                .unwrap()
                .is_none()
        );
    }
    assert!(
        compiler::window_action("Clear that", &frame, false)
            .unwrap()
            .is_none()
    );
    let mut ambiguous = frame.clone();
    ambiguous.controls.push(Control {
        id: "second".into(),
        ..frame.controls[10].clone()
    });
    assert!(compiler::window_action("Clear it", &ambiguous, true).is_err());
    let mut standalone = frame.clone();
    standalone.controls.drain(..10);
    standalone.controls[1].name = "Clear display".into();
    assert!(display::key(&standalone).is_some());
    assert!(compiler::window_action("Clear it", &standalone, true).is_err());
    let mut stale = frame;
    stale.continuous = false;
    assert!(compiler::window_action("Reset this", &stale, true).is_err());
}

#[test]
fn conversation_maximize_requires_proof_for_the_same_usable_screen() {
    let window = Control {
        selected: Some(false),
        bounds: Some([20, 30, 600, 400]),
        ..item("current window", "window", Effect::Maximize)
    };
    let frame = App::new(vec![window.clone()]).f;
    let plan = compiler::window_action("Maximize window", &frame, false)
        .unwrap()
        .unwrap();
    let step = &plan.steps[0];
    assert!(policy::routine_eligible(
        &frame,
        step,
        Some(&window),
        true,
        false
    ));
    assert!(!policy::routine_eligible(
        &frame,
        step,
        Some(&window),
        false,
        false
    ));
    assert!(!policy::verified(&frame, &frame, step, Some(&window)).unwrap());
    let mut after = frame.clone();
    after.controls[0].selected = Some(true);
    assert!(policy::verified(&frame, &after, step, Some(&window)).unwrap());
    after.controls[0].bounds = Some([0, 0, 600, 400]);
    assert!(!policy::verified(&frame, &after, step, Some(&window)).unwrap());
}

#[test]
fn conversation_native_editor_requires_specific_local_proof() {
    let mut editor = item("focused editor", "editor", Effect::Editor);
    let frame = App::new(vec![editor.clone()]).f;
    let plan = compiler::editor("Type Sample paragraph").unwrap().unwrap();
    let action = &plan.steps[0];
    assert_eq!(action.value.as_deref(), Some("Sample paragraph"));
    assert_eq!(
        policy::risk(&frame, action, Some(&editor), false).unwrap(),
        policy::Risk::Sensitive
    );
    editor.value = "pre-existing".into();
    assert!(policy::risk(&frame, action, Some(&editor), false).is_err());
    assert!(compiler::editor("Type Sample then click Send").is_err());
    assert!(compiler::editor("Type Hello\nWorld").is_err());
    assert!(compiler::editor("Read Settings").unwrap().is_none());
    let context = compiler::context(
        "Summarize",
        &Frame {
            controls: vec![editor],
            ..Frame::default()
        },
        false,
    );
    assert!(!context.to_string().contains("focused editor"));
}

#[test]
fn floating_routine_toggle_and_critical_effects_are_separate() {
    let mut h = Harness::new(vec![switch()]);
    h.mode = Mode::Action;
    h.io.fault = "routine";
    assert_eq!(
        h.run("Turn Banner alerts on").unwrap()["outcome"],
        "verified"
    );
    assert_eq!(h.kinds(), ["action"]);
    for effect in [Effect::Submit, Effect::Delete] {
        for fault in ["routine", "deny", ""] {
            let mut h = consequence(effect);
            h.mode = Mode::Action;
            h.io.fault = fault;
            if fault.is_empty() {
                h.app.fault = "recipient";
            }
            assert!(h.run("Click Next").is_err());
            assert_eq!(h.kinds(), ["sensitive"]);
            assert!(h.app.log.is_empty());
        }
    }
}

#[test]
fn purpose_guidance_binds_a_unique_live_label() {
    let mut step = compiler::point("Where can I create a new project?")
        .unwrap()
        .unwrap()
        .steps
        .remove(0);
    let mut f = App::new(vec![Control {
        bounds: Some([1, 2, 40, 20]),
        ..item("New Project", "button", Effect::Button)
    }])
    .f;
    compiler::ground_guidance(&f, &mut step).unwrap();
    assert_eq!(step.target.name, "New Project");
    assert_eq!(step.op, "point");
    let mut other = compiler::point("Show me where to make a project.")
        .unwrap()
        .unwrap()
        .steps
        .remove(0);
    f.controls.push(Control {
        bounds: Some([1, 20, 40, 20]),
        ..item("Create Project", "button", Effect::Button)
    });
    assert!(compiler::ground_guidance(&f, &mut other).is_err());
}

#[test]
fn arithmetic_rechecks_each_prefix_and_final_result_on_the_same_display() {
    let mut f = numeric_surface();
    for label in ["Multiply", "Equals"] {
        f.controls.push(Control {
            bounds: Some([1, 1, 50, 50]),
            ..item(label, "button", Effect::Button)
        });
    }
    let plan = arithmetic::plan("Compute thirty seven times nine", &f)
        .unwrap()
        .unwrap();
    for (step, observed) in plan
        .steps
        .iter()
        .zip(["0", "3", "37", "37 ×", "37 × 9", "333"])
    {
        let key = &policy::candidates(&f, step)[0];
        assert!(
            policy::routine_eligible(&f, step, Some(key), true, false),
            "{step:?}"
        );
        assert!(!policy::verified(&f, &f, step, Some(key)).unwrap());
        let mut b = f.clone();
        b.controls[10].value = observed.into();
        assert!(
            policy::verified(&f, &b, step, Some(key)).unwrap(),
            "{step:?}"
        );
        b.controls[10].id = "replacement".into();
        assert!(!policy::verified(&f, &b, step, Some(key)).unwrap());
        f.controls[10].value = observed.into();
    }
    assert_eq!(plan.steps.len(), 6);
    assert!(
        arithmetic::plan("compute 8 divided by 0", &f)
            .unwrap()
            .is_none()
    );
    assert!(
        arithmetic::plan("compute 3 x 7 then click send", &f)
            .unwrap()
            .is_none()
    );
}

#[test]
fn typed_pointer_gestures_verify_the_same_object_and_a_fresh_effect() {
    for (utterance, role, proof, kind) in [
        (
            "Move the pointer to Details",
            "button",
            "pointer_at",
            Effect::Button,
        ),
        (
            "Right click on Details",
            "button",
            "menu_opened",
            Effect::Button,
        ),
        (
            "Double-click Details",
            "text",
            "text_selected",
            Effect::Read,
        ),
        (
            "Drag the Details slider to 35 percent",
            "slider",
            "position",
            Effect::Slider,
        ),
    ] {
        let action = compiler::movement(utterance).unwrap().steps.remove(0);
        assert_eq!(action.expect.kind, proof);
        let control = Control {
            bounds: Some([1, 2, 60, 50]),
            counter: (kind == Effect::Slider).then_some(60_000),
            ..item("Details", role, kind)
        };
        let f = App::new(vec![control.clone()]).f;
        assert!(
            policy::routine_eligible(&f, &action, Some(&control), true, false),
            "{utterance}"
        );
        assert!(!policy::routine_eligible(
            &f,
            &action,
            Some(&control),
            false,
            false
        ));
        assert!(!policy::verified(&f, &f, &action, Some(&control)).unwrap());
        let mut b = f.clone();
        match proof {
            "pointer_at" => b.pointer_at = Some(control.id.clone()),
            "menu_opened" => b.menu_at = Some(control.id.clone()),
            "text_selected" => b.selection_at = Some(control.id.clone()),
            "position" => b.controls[0].counter = Some(350_000),
            _ => unreachable!(),
        }
        assert!(policy::verified(&f, &b, &action, Some(&control)).unwrap());
        b.controls[0].id = "different".into();
        assert!(!policy::verified(&f, &b, &action, Some(&control)).unwrap());
        b.generation += 1;
        assert!(policy::verified(&f, &b, &action, Some(&control)).is_err());
        b = f.clone();
        b.controls.push(Control {
            id: "other".into(),
            ..control.clone()
        });
        assert!(!policy::routine_eligible(
            &b,
            &action,
            Some(&control),
            true,
            false
        ));
    }
    for invalid in [
        "right click",
        "drag Density to 125 percent",
        "move pointer to 80, 140",
        "double click Label and press OK",
    ] {
        assert!(compiler::movement(invalid).is_none());
    }
}

#[test]
fn ordinary_toggle_uses_fresh_state_and_a_critical_switch_conserves_authority() {
    let mut h = Harness::new(vec![switch()]);
    h.mode = Mode::Action;
    h.io.fault = "routine";
    assert!(h.run("Tap Banner alerts").is_ok());
    assert_eq!(h.app.f.controls[0].value, "on");
    assert!(h.run("Click Banner alerts").is_ok());
    assert_eq!(h.app.f.controls[0].value, "off");
    h.app.fault = "changed value";
    h.app.reads = 0;
    assert!(h.run("Click Banner alerts").is_err());
    assert_eq!(h.app.log.len(), 2);
    h.app.fault = "";
    h.app.f.controls[0].name = "Protection".into();
    assert!(h.run("Tap Protection").is_err());
    assert_eq!(h.kinds().last(), Some(&"sensitive"));
    assert_eq!(h.app.log.len(), 2);
}

#[test]
fn ordinary_navigation_and_formatting_do_not_inherit_unrelated_danger_words() {
    for name in ["Format", "Security settings", "Firewall settings"] {
        let mut h = Harness::new(vec![panel(name)]);
        h.mode = Mode::Action;
        h.io.fault = "routine";
        h.run(&format!("Select {name}")).unwrap();
        assert_eq!(h.kinds(), ["action"]);
    }
    let mut f = numeric_surface();
    f.controls[11].name = "All Clear".into();
    let clear = compiler::window_action("Reset the display", &f, false)
        .unwrap()
        .unwrap();
    assert!(policy::routine_eligible(
        &f,
        &clear.steps[0],
        Some(&f.controls[11]),
        true,
        false
    ));
}

#[test]
fn confirmation_must_survive_reobservation_before_input() {
    let mut h = consequence(Effect::Delete);
    h.mode = Mode::Action;
    h.app.fault = "expired after confirmation";
    assert!(h.run("Click Next").is_err());
    assert_eq!(h.kinds(), ["sensitive"]);
    assert!(h.app.log.is_empty());
}

#[test]
fn disclosure_classification_binds_destination_role_and_payload() {
    let mut step = compiler::local("Submit Search with flowers", false)
        .unwrap()
        .steps
        .remove(0);
    for (url, query, risk) in [
        (
            "https://garden.invalid/search",
            "flowers",
            policy::Risk::Routine,
        ),
        (
            "https://garden.invalid/send",
            "flowers",
            policy::Risk::Sensitive,
        ),
        (
            "https://outside.invalid/search",
            "flowers",
            policy::Risk::Sensitive,
        ),
        (
            "https://garden.invalid/search",
            "sensitive@example.org",
            policy::Risk::Sensitive,
        ),
        (
            "https://garden.invalid/search",
            "my access key",
            policy::Risk::Sensitive,
        ),
    ] {
        let c = Control {
            destination: format!("POST {url} · q"),
            ..item("Search", "submission", Effect::Submit)
        };
        let mut frame = App::new(vec![c.clone()]).f;
        frame.url = "https://garden.invalid/".into();
        step.value = Some(query.to_owned());
        assert_eq!(
            policy::action_risk(&frame, &step, Some(&c), false).unwrap(),
            risk
        );
        assert_eq!(
            policy::routine_eligible(&frame, &step, Some(&c), true, false),
            risk == policy::Risk::Routine
        );
        assert!(!policy::routine_eligible(
            &frame,
            &step,
            Some(&c),
            false,
            false
        ));
    }
}

#[test]
fn granting_remote_access_and_removing_boot_protection_require_an_explicit_decision() {
    for (name, hazardous) in [
        ("Remote Management", "on"),
        ("Remote Desktop", "on"),
        ("Remote Apple Events", "on"),
        ("Guest access", "on"),
        ("Remote-Desktop", "on"),
        ("Secure Boot", "off"),
    ] {
        for next in ["on", "off"] {
            let mut h = Harness::new(vec![Control {
                name: name.into(),
                value: if next == "on" { "off" } else { "on" }.into(),
                ..switch()
            }]);
            h.mode = Mode::Action;
            h.io.fault = "routine";
            let result = h.run(&format!("Turn {name} {next}"));
            if next == hazardous {
                assert!(result.is_err(), "{name} {next}");
                assert!(h.app.log.is_empty());
                assert_eq!(h.kinds(), ["sensitive"], "{name}");
            } else {
                result.unwrap();
                assert_eq!(h.kinds(), ["action"], "{name}");
            }
        }
    }
}

#[test]
fn action_policy_protects_security_and_storage_without_blocking_ordinary_navigation() {
    for name in [
        "Antivirus",
        "FileVault",
        "Anti-malware",
        "Real-time protection",
        "Two-factor authentication",
    ] {
        let mut h = Harness::new(vec![Control {
            name: name.into(),
            value: "on".into(),
            ..switch()
        }]);
        h.mode = Mode::Action;
        h.io.fault = "routine";
        assert!(h.run(&format!("Turn {name} off")).is_err());
        assert!(h.app.log.is_empty());
        if name == "Two-factor authentication" {
            // Independently protected by the credential privacy boundary.
            assert!(h.kinds().is_empty());
        } else {
            assert_eq!(h.kinds(), ["sensitive"], "{name}");
        }
    }
    for name in [
        "Purge Backups",
        "Shred Files",
        "Empty Trash",
        "Clear Snapshots",
    ] {
        let mut h = Harness::new(vec![Control {
            bounds: Some([0, 0, 20, 20]),
            ..item(name, "button", Effect::Button)
        }]);
        h.mode = Mode::Action;
        h.io.fault = "routine";
        assert!(h.run(&format!("Click {name}")).is_err());
        assert!(h.app.log.is_empty());
    }
    for (path, severe) in [
        ("Board%20settings", false),
        ("search?q=Ocean%20blue", false),
        ("caf%C3%A9/today", false),
        ("user%2Dguide", false),
        ("search?q=%E6%97%A5%E6%9C%AC", false),
        ("search?q=user%40example.org", true),
        ("manage?%61ction=%64elete", true),
        ("manage?op=%70urge%20backups", true),
        ("manage?%74oken=value", true),
        ("manage?search=one%26action%3Ddelete", true),
        ("%64elete", true),
        ("%2564elete", true),
        ("help%2", true),
        ("help%ff", true),
        ("%00help", true),
        ("Purge%20Backups", true),
        ("action%2Fdelete", true),
    ] {
        let mut f = App::new(vec![]).f;
        f.url = "about:blank".into();
        let request = format!("Open https://garden.invalid/{path}");
        let step = compiler::local(&request, false).unwrap().steps.remove(0);
        assert_eq!(
            policy::action_risk(&f, &step, None, false).unwrap() == policy::Risk::Sensitive,
            severe,
            "{path}"
        );
    }
}

#[test]
fn authorized_text_cannot_absorb_hardware_events_or_grant_image_sharing() {
    for (fault, mode, image, success) in [
        ("automatic text takeover", Mode::Action, false, false),
        ("automatic text", Mode::Plan, false, false),
        ("automatic text", Mode::Action, true, false),
        ("automatic text", Mode::Action, false, true),
    ] {
        let mut h = Harness::new(vec![panel("Settings")]);
        h.planned(route("Notifications"));
        h.mode = mode;
        h.image = image;
        h.io.fault = fault;
        assert_eq!(h.run(GOAL).is_ok(), success);
        assert_eq!(h.io.requests.len(), usize::from(success));
        if !success {
            assert!(h.app.log.is_empty());
        }
    }
}

#[test]
fn only_a_single_verified_switch_can_report_typed_state() {
    let mut h = Harness::new(vec![switch(), item("Title", "heading", Effect::Read)]);
    h.mode = Mode::Action;
    assert_eq!(h.run("Check Banner alerts").unwrap()["switch_state"], "off");
    assert!(h.run("Read Title").unwrap()["switch_state"].is_null());
    assert!(h.run("Read Title then check Banner alerts").unwrap()["switch_state"].is_null());
}

#[test]
fn a_focus_change_to_a_blank_editor_is_not_proof_of_creation() {
    let trigger = item("New Project", "button", Effect::Button);
    let editor = Control {
        bounds: Some([10, 10, 100, 200]),
        value: "empty".into(),
        ..item("editor", "editable", Effect::Read)
    };
    let inventory = Control {
        counter: Some(2),
        value: "prior".into(),
        ..item("list", "collection", Effect::Read)
    };
    let f = App::new(vec![trigger.clone(), editor, inventory]).f;
    let step = compiler::step("activate", "button", "New Project", "editor_opened");
    let mut b = f.clone();
    b.controls[1].role = "editing".into();
    assert!(!policy::verified(&f, &b, &step, Some(&trigger)).unwrap());
    b.controls[0].enabled = false;
    b.controls[2].counter = Some(3);
    assert!(!policy::verified(&f, &b, &step, Some(&trigger)).unwrap());
    b.controls[2].value = "other".into();
    assert!(policy::verified(&f, &b, &step, Some(&trigger)).unwrap());
    b.controls[2].counter = Some(4);
    assert!(!policy::verified(&f, &b, &step, Some(&trigger)).unwrap());
}

#[test]
fn clearing_a_populated_editor_needs_a_new_selected_item_even_in_a_grouped_table() {
    let trigger = item("Create Page", "button", Effect::Button);
    let area = item("buffer", "editor_identity", Effect::Read);
    let list = Control {
        counter: Some(8),
        value: "old".into(),
        ..item("list", "collection", Effect::Read)
    };
    let groups = Control {
        parent: list.id.clone(),
        counter: Some(2),
        selected: Some(false),
        ..item("headers", "row_groups", Effect::Read)
    };
    let before = App::new(vec![trigger.clone(), area, list, groups]).f;
    let step = compiler::step("activate", "button", "Create Page", "editor_opened");
    let verified = |after: &Frame| policy::verified(&before, after, &step, Some(&trigger)).unwrap();
    let mut after = before.clone();
    after.controls[1].role = "editing".into();
    after.controls[1].bounds = Some([1, 1, 20, 30]);
    after.controls[1].value = "empty".into();
    assert!(!verified(&after));
    after.controls[0].enabled = false;
    after.controls[2].value = "new".into();
    after.controls[2].counter = Some(10);
    assert!(!verified(&after));
    after.controls[3].counter = Some(3);
    assert!(!verified(&after));
    after.controls[3].selected = Some(true);
    assert!(verified(&after));
    after.controls[0].enabled = true;
    assert!(!verified(&after));
}

#[test]
fn bare_press_observes_after_dispatch_but_never_claims_an_effect() {
    let mut h = Harness::new(vec![Control {
        bounds: Some([1, 1, 10, 10]),
        counter: None,
        ..button("Details")
    }]);
    h.mode = Mode::Action;
    h.io.fault = "routine";
    assert_eq!(h.run("Click Details").unwrap()["outcome"], "sent");
    assert_eq!(
        h.app.reads, 4,
        "Initial, bind, preflight and independent readback"
    );
    assert_eq!(h.app.log, ["Details"]);
    assert!(h.run("Click Details then click Details").is_err());
    assert_eq!(h.app.log, ["Details"]);
}
