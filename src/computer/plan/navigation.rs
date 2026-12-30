//! Isolated browser with a new document for each verified navigation.
use super::*;

const ROOT: &str = "https://fixture.invalid/start";
const SECTION: &str = "https://fixture.invalid/start/preferences";
const DETAIL: &str = "https://fixture.invalid/start/notices";
const LOCAL: &str = "Open https://fixture.invalid/start, then click Preferences, then click Notices, then read Banner alerts";
const INDIRECT: &str =
    "Could you open https://fixture.invalid/start and tell me if Banner alerts is on?";

fn link(name: &str, url: &str) -> Control {
    Control {
        role: "link".into(),
        id: "node".into(),
        parent: "doc.nav".into(),
        name: name.into(),
        enabled: true,
        effect: Effect::Navigate,
        destination: url.into(),
        ..Default::default()
    }
}

struct Browser {
    frame: Frame,
    first: Control,
    fault: &'static str,
    sent: Vec<String>,
    reads: usize,
}
impl Default for Browser {
    fn default() -> Self {
        Self {
            frame: Frame {
                scope: "Fixture tab".into(),
                url: "about:blank".into(),
                continuous: true,
                ..Default::default()
            },
            first: link("Preferences", SECTION),
            sent: vec![],
            fault: "",
            reads: 0,
        }
    }
}
impl Adapter for Browser {
    fn supports(&self, s: &Step) -> bool {
        matches!(
            s.op.as_str(),
            "navigate" | "activate" | "read" | "draw_rectangle"
        )
    }
    fn observe(&mut self, step: Option<&Step>, vision: bool, _: Instant) -> Result<Frame> {
        self.reads += 1;
        if self.fault.starts_with("board-raster") && step.is_some_and(|s| s.op == "draw_rectangle")
        {
            assert!(vision);
            let board = self.frame.canvas.as_mut().unwrap();
            board.complete = true;
            board.pixels.get_or_insert_with(|| vec![255; 120 * 120]);
            self.frame.controls[0].visual = true;
            match self.fault {
                "board-raster-swap" => self.frame.controls[0].id = "replacement".into(),
                "board-raster-zoom" => board.transform.push('2'),
                "board-raster-dirty" => board.pixels.as_mut().unwrap()[1] = 0,
                _ => {}
            }
        }
        if self.frame.generation == 1 && self.reads == 2 {
            match self.fault {
                "swap" => self.frame.controls[0].destination = DETAIL.into(),
                "replace" => self.frame.controls[0].id = "replacement".into(),
                "focus" => self.frame.scope = "Other tab".into(),
                "visual" => self.frame.controls[0].visual = true,
                "disable" => self.frame.controls[0].enabled = false,
                "stale" => self.frame.generation += 1,
                "board-swap" => self.frame.controls[0].id = "other".into(),
                "board-zoom" => self.frame.canvas.as_mut().unwrap().transform = "2x".into(),
                _ => {}
            }
        }
        if self.reads == 3 && self.fault == "board-duplicate" {
            self.frame.controls.push(Control {
                id: "other".into(),
                name: "Other board".into(),
                ..self.frame.controls[0].clone()
            });
        }
        Ok(self.frame.clone())
    }
    fn dispatch(&mut self, p: Permit) -> Result<Receipt> {
        assert_eq!(p.generation, self.frame.generation);
        assert_eq!(p.scope, self.frame.scope);
        assert_eq!(p.ordinal, self.sent.len() + 1);
        if p.step.op == "draw_rectangle" {
            let c = p.control.unwrap();
            assert_eq!(c.name, "Draft 17");
            assert_eq!(p.step.rect, Some([20, 20, 80, 80]));
            let board = self.frame.canvas.as_mut().unwrap();
            if let Some(pixels) = &mut board.pixels {
                for i in 20..=100 {
                    for edge in [20, 100] {
                        pixels[edge * 120 + i] = 0;
                        pixels[i * 120 + edge] = 0;
                    }
                }
                if self.fault == "board-raster-extra" {
                    pixels[0] = 0;
                }
            } else {
                board.objects.push(p.step.rect.unwrap());
            }
            self.sent.push(c.id);
            return Ok(Receipt::Acknowledged);
        }
        let url = match p.control {
            Some(c) => {
                assert!(self.frame.controls.contains(&c));
                assert_eq!(c.role, "link");
                c.destination
            }
            None => p.step.value.unwrap(),
        };
        self.sent.push(url.clone());
        if self.fault == "uncertain" {
            return Ok(Receipt::PossiblySent);
        }
        self.reads = 0;
        self.frame.generation += 1;
        self.frame.url = if self.fault == "redirect" {
            DETAIL.into()
        } else {
            url
        };
        self.frame.controls = match self.sent.len() {
            1 if self.fault.starts_with("board") => {
                let bounds = [0, 0, 120, 120];
                let raster = self.fault.starts_with("board-raster");
                self.frame.canvas = Some(Canvas {
                    bitmap: raster,
                    bounds,
                    transform: "1x".into(),
                    tool: "rectangle".into(),
                    complete: !raster,
                    objects: vec![],
                    pixels: None,
                });
                vec![Control {
                    id: "sheet".into(),
                    parent: "editor".into(),
                    name: "Draft 17".into(),
                    role: "canvas".into(),
                    enabled: true,
                    effect: Effect::Draw,
                    bounds: Some(bounds),
                    ..Default::default()
                }]
            }
            1 if self.fault == "visible" => vec![Control {
                id: "notice".into(),
                role: "switch".into(),
                name: "Banner alerts".into(),
                value: "on".into(),
                enabled: true,
                effect: Effect::Read,
                ..Default::default()
            }],
            1 => vec![
                self.first.clone(),
                Control {
                    id: "private".into(),
                    role: "field".into(),
                    name: "PRIVATE".into(),
                    value: "PRIVATE".into(),
                    ..Default::default()
                },
            ],
            2 if self.fault == "next ambiguous" => vec![
                link("Notices", DETAIL),
                Control {
                    id: "other".into(),
                    ..link("Notices", DETAIL)
                },
            ],
            2 => {
                let mut next = link("Notices", DETAIL);
                match self.fault {
                    "next missing" => next.name = "Unrelated".into(),
                    "next disabled" => next.enabled = false,
                    "next unknown" => next.effect = Effect::Unknown,
                    _ => {}
                }
                vec![next]
            }
            3 => vec![Control {
                id: "notice".into(),
                role: "switch".into(),
                name: "Banner alerts".into(),
                value: "off".into(),
                enabled: true,
                effect: Effect::Read,
                ..Default::default()
            }],
            _ => panic!("unexpected dispatch"),
        };
        if self.fault == "duplicate" {
            self.frame.controls.push(Control {
                id: "duplicate".into(),
                ..self.first.clone()
            });
        }
        Ok(Receipt::Acknowledged)
    }
}

#[derive(Default)]
struct Reviewer {
    reviews: Vec<Value>,
    calls: Vec<(String, Value)>,
    deny: Option<usize>,
    response: Option<Value>,
    pause_on_share: Option<Arc<AtomicBool>>,
}
impl Port for Reviewer {
    fn event(&mut self, event: Value) -> Result<()> {
        if event["kind"].is_string() {
            self.reviews.push(event);
        }
        Ok(())
    }
    fn decision(&mut self, _: Instant) -> Result<Value> {
        let mut v = self.reviews.last().unwrap().clone();
        if v["kind"] == "share"
            && let Some(flag) = self.pause_on_share.take()
        {
            flag.store(true, Ordering::Release);
            bail!("Paused");
        }
        v["op"] = json!(if v["kind"] == "question" {
            "answer"
        } else {
            "decide"
        });
        v["text"] = json!("1");
        v["decision"] = json!(if self.deny == Some(self.reviews.len()) {
            "deny"
        } else {
            "approve"
        });
        Ok(v)
    }
    fn hardware(&self, _: InputStamp) -> Result<()> {
        Ok(())
    }
    fn wait(&mut self, _: Duration) -> Result<()> {
        bail!("no new evidence")
    }
    fn planner_label(&mut self, provider: &str, image: bool) -> Result<String> {
        ensure!(
            provider == "local:1234/fixture" && !image,
            "Unexpected planner."
        );
        Ok("local model fixture on port 1234".into())
    }
    fn plan(
        &mut self,
        _: &str,
        goal: &str,
        context: &Value,
        image: Option<&str>,
        _: &Arc<AtomicBool>,
    ) -> Result<String> {
        assert!(image.is_none());
        self.calls.push((goal.into(), context.clone()));
        let response = self.response.take().context("Unexpected model call.")?;
        if response.get("question").is_some() && response.get("version").is_none() {
            use crate::computer::planner::{Format, expand_switch_fixture};
            let Format::Switch(target) = compiler::proposal_format(goal, context) else {
                bail!("Expected compact switch planning.");
            };
            return expand_switch_fixture(&response.to_string(), &target, context);
        }
        Ok(response.to_string())
    }
}
impl Reviewer {
    fn kinds(&self) -> Vec<&str> {
        self.reviews
            .iter()
            .map(|v| v["kind"].as_str().unwrap())
            .collect()
    }
    fn run(&mut self, b: &mut Browser, goal: &str, mode: Mode) -> Result<Value> {
        let opts = Options {
            conversation: false,
            mode,
            vision: true,
            image: false,
            buttons: false,
            allow_switch: false,
            provider: if self.response.is_some() {
                "local:1234/fixture".into()
            } else {
                "offline".into()
            },
            goal: goal.into(),
        };
        Session::new(self, b, opts, Arc::new(AtomicBool::new(false)))?.run()
    }
    fn planned() -> Self {
        Self {
            response: Some(json!({"version":1, "steps":[
            {"op":"activate","target":{"role":"link","name":"Preferences"},"expect":{"kind":"appeared","target":{"role":"link","name":"Notices"}}},
            {"op":"activate","target":{"role":"link","name":"Notices"},"expect":{"kind":"appeared","target":{"role":"switch","name":"Banner alerts"}}},
            {"op":"read","target":{"role":"switch","name":"Banner alerts"},"expect":{"kind":"state"}}
        ], "outcomes":[{"step":3,"kind":"report_state"}]})),
            ..Default::default()
        }
    }
}

#[test]
fn a07_a14_navigation_approval_requires_stable_unique_drawing_surface() {
    for fault in ["board", "board-swap", "board-zoom", "board-duplicate"] {
        let mut browser = Browser {
            fault,
            ..Default::default()
        };
        let mut io = Reviewer::default();
        let result = io.run(
            &mut browser,
            &format!("Open {ROOT}, then draw a square"),
            Mode::Plan,
        );
        assert_eq!(io.kinds(), ["plan"]);
        assert!(
            io.reviews[0]["rows"][1]["effect"]
                .as_str()
                .unwrap()
                .contains("80 × 80")
        );
        if fault == "board" {
            result.unwrap();
            assert_eq!(browser.sent, [ROOT, "sheet"]);
        } else {
            assert!(result.is_err(), "{fault}");
            assert_eq!(browser.sent, [ROOT]);
        }
    }
}

#[test]
fn a07_a25_bitmap_requires_disclosed_vision_stable_surface_and_exact_pixels() {
    for fault in [
        "board-raster",
        "board-raster-swap",
        "board-raster-zoom",
        "board-raster-dirty",
        "board-raster-extra",
    ] {
        let mut browser = Browser {
            fault,
            ..Default::default()
        };
        let mut io = Reviewer::default();
        let result = io.run(
            &mut browser,
            &format!("Open {ROOT}, then draw a square"),
            Mode::Plan,
        );
        assert_eq!(io.kinds(), ["plan"]);
        let effect = io.reviews[0]["rows"][1]["effect"].as_str().unwrap();
        assert!(
            effect.contains("bitmap")
                && effect.contains("entire")
                && effect.contains("local vision")
        );
        assert_eq!(
            result.is_ok(),
            fault == "board-raster",
            "{fault} {result:?}"
        );
        if matches!(fault, "board-raster" | "board-raster-extra") {
            assert_eq!(browser.sent, [ROOT, "sheet"]);
        } else {
            assert_eq!(browser.sent, [ROOT]);
        }
    }
}

#[test]
fn a14_one_plan_across_named_links_or_each_action_by_preference() {
    for mode in [Mode::Plan, Mode::Action] {
        let mut browser = Browser::default();
        let mut io = Reviewer::default();
        let result = io.run(&mut browser, LOCAL, mode).unwrap();
        assert_eq!(result["text"], "Banner alerts · off");
        assert_eq!(browser.sent, [ROOT, SECTION, DETAIL]);
        assert!(io.calls.is_empty());
        let rows = &io.reviews[0]["rows"];
        assert_eq!(rows[1]["target"], "Preferences");
        assert_eq!(rows[1]["proof"], "destination");
        if mode == Mode::Plan {
            assert!(rows[1]["effect"].as_str().unwrap().contains("same-origin"));
            assert_eq!(rows[1]["values"], SECTION);
            assert_eq!(rows[2]["values"], DETAIL);
            assert_eq!(io.kinds(), ["plan"]);
        } else {
            assert_eq!(io.kinds(), ["action", "action", "action"]);
        }
    }
}

#[test]
fn a06_a14_arrival_binding_cannot_be_swapped() {
    for fault in [
        "swap",
        "replace",
        "stale",
        "disable",
        "focus",
        "redirect",
        "uncertain",
        "visual",
    ] {
        let mut browser = Browser {
            fault,
            ..Default::default()
        };
        let mut io = Reviewer::default();
        assert!(io.run(&mut browser, LOCAL, Mode::Plan).is_err(), "{fault}");
        assert_eq!(browser.sent, [ROOT]);
        assert!(io.calls.is_empty());
    }
}

#[test]
fn a05_new_origins_sensitive_actions_and_opaque_destinations_require_specific_review() {
    for (name, url) in [
        ("Preferences", "https://other.invalid/home"),
        ("Preferences", "https://fixture.invalid:8443/home"),
        ("Preferences", "http://fixture.invalid/home"),
        ("Preferences", "https://fixture.invalid/delete/document"),
        ("Preferences", "https://fixture.invalid/deleteAccount"),
        ("Preferences", "https://fixture.invalid/close-account"),
        ("Preferences", "https://fixture.invalid/home?task=1"),
        ("Delete document", SECTION),
        ("Sign out", SECTION),
    ] {
        let mut browser = Browser {
            first: link(name, url),
            ..Default::default()
        };
        let mut io = Reviewer {
            deny: Some(2),
            ..Default::default()
        };
        let goal = LOCAL.replace("Preferences", name);
        assert!(io.run(&mut browser, &goal, Mode::Plan).is_err(), "{url}");
        assert_eq!(io.kinds(), ["plan", "sensitive"]);
        if name != "Preferences" {
            assert_eq!(io.reviews[0]["rows"][1]["classification"], "sensitive");
        }
        assert!(
            io.reviews[1]["rows"][0]["values"]
                .as_str()
                .unwrap()
                .contains(url)
        );
        assert_eq!(browser.sent, [ROOT]);
    }
}

#[test]
fn a25_browser_square_discloses_temporary_centered_draft_even_before_binding() {
    let shape = compiler::local("Draw square", false).unwrap();
    let canvas = Control {
        role: "canvas".into(),
        effect: Effect::Draw,
        ..Default::default()
    };
    for bound in [None, Some(&canvas)] {
        let row = policy::row(0, &shape.steps[0], bound, Risk::Routine, false, true, None);
        let text = row["effect"].as_str().unwrap();
        assert!(
            text.contains("80 × 80") && text.contains("SVG draft") && text.contains("not saved")
        );
    }
}

#[test]
fn a06_ambiguous_binding_gets_fresh_review() {
    let mut b = Browser {
        fault: "duplicate",
        ..Default::default()
    };
    let mut io = Reviewer {
        deny: Some(3),
        ..Default::default()
    };
    assert!(io.run(&mut b, LOCAL, Mode::Plan).is_err());
    assert_eq!(io.kinds(), ["plan", "question", "plan"]);
    assert_eq!(b.sent, [ROOT]);
}

#[test]
fn compact_browser_route_requires_a_new_unique_link_and_independent_review() {
    for fault in [
        "",
        "next missing",
        "next ambiguous",
        "next disabled",
        "next unknown",
        "deny next",
    ] {
        let mut b = Browser {
            fault,
            ..Default::default()
        };
        let mut io = Reviewer {
            response: Some(json!({"question":"", "steps":[
                {"role":"link","name":"Preferences"},
                {"role":"link","name":"Notices"}
            ]})),
            deny: (fault == "deny next").then_some(4),
            ..Default::default()
        };
        let result = io.run(&mut b, INDIRECT, Mode::Plan);
        assert_eq!(io.calls.len(), 1, "{fault}");
        assert_eq!(
            io.calls[0].1["controls"],
            json!([{"role":"link","name":"Preferences","enabled":true}])
        );
        if fault.is_empty() {
            assert_eq!(result.unwrap()["text"], "Banner alerts · off");
            assert_eq!(io.kinds(), ["plan", "share", "plan", "plan"]);
            assert_eq!(b.sent, [ROOT, SECTION, DETAIL]);
        } else {
            assert!(result.is_err(), "{fault}");
            assert_eq!(b.sent, [ROOT, SECTION], "{fault}");
        }
    }
}

#[test]
fn a11_a14_open_page_then_plan_from_only_approved_visible_names() {
    let mut b = Browser::default();
    let mut io = Reviewer::planned();
    let result = io.run(&mut b, INDIRECT, Mode::Plan).unwrap();
    assert_eq!(b.sent, [ROOT, SECTION, DETAIL]);
    assert_eq!(io.kinds(), ["plan", "share", "plan", "plan"]);
    assert_eq!(io.reviews[0]["total"], 1);
    assert_eq!(io.reviews[1]["revision"], 2);
    assert_eq!(io.reviews[2]["current"], 2);
    assert_eq!(io.reviews[2]["total"], 4);
    assert_eq!(io.calls.len(), 1);
    assert_eq!(io.calls[0].0, "tell me if Banner alerts is on?");
    assert_eq!(
        io.calls[0].1,
        json!({"controls":[{"role":"link","name":"Preferences","enabled":true}],"omitted":true,"repair":false})
    );
    assert_eq!(result["text"], "Banner alerts · off");
    assert_eq!(result["receipts"].as_array().unwrap().len(), 4);
}

#[test]
fn a11_no_disclosure_before_verified_landing_or_on_refusal() {
    for fault in [
        "redirect",
        "focus",
        "uncertain",
        "stale",
        "deny open",
        "deny share",
    ] {
        let mut b = Browser {
            fault,
            ..Default::default()
        };
        let mut io = Reviewer::planned();
        io.deny = match fault {
            "deny open" => Some(1),
            "deny share" => Some(2),
            _ => None,
        };
        assert!(io.run(&mut b, INDIRECT, Mode::Plan).is_err(), "{fault}");
        assert!(io.calls.is_empty(), "{fault}");
        assert_eq!(b.sent.len(), usize::from(fault != "deny open"));
    }
    // A fully parsed question can stay local, even without a provider.
    let mut visible = Browser {
        fault: "visible",
        ..Default::default()
    };
    let mut offline = Reviewer::default();
    assert_eq!(
        offline.run(&mut visible, INDIRECT, Mode::Plan).unwrap()["text"],
        "Banner alerts · on"
    );
    assert!(offline.calls.is_empty());
    assert_eq!(visible.sent, [ROOT]);
    assert_eq!(offline.kinds(), ["plan"]);
    let unsupported = INDIRECT.replace(
        "tell me if Banner alerts is on?",
        "find the best configuration",
    );
    for goal in [
        unsupported.clone(),
        INDIRECT.replace(ROOT, "https://fixture.invalid/?session=x"),
        INDIRECT.replace("Banner alerts", "password"),
        INDIRECT.replace("Banner alerts", "API key"),
    ] {
        let mut b = Browser::default();
        let mut io = if goal == unsupported {
            Reviewer::default()
        } else {
            Reviewer::planned()
        };
        assert!(io.run(&mut b, &goal, Mode::Plan).is_err());
        assert!(b.sent.is_empty() && io.calls.is_empty() && io.reviews.is_empty());
    }
}

#[test]
fn a09_bad_proposal_or_refused_suffix_never_replays_preparation() {
    for fault in ["missing", "denied", "malformed"] {
        let mut b = Browser::default();
        let mut io = Reviewer::planned();
        match fault {
            "missing" => {
                io.response.as_mut().unwrap()["steps"][0]["target"]["name"] = json!("Absent")
            }
            "denied" => io.deny = Some(3),
            _ => io.response = Some(json!({})),
        }
        assert!(io.run(&mut b, INDIRECT, Mode::Plan).is_err());
        assert_eq!(b.sent, [ROOT]);
        assert_eq!(io.calls.len(), 1);
    }
}

#[test]
fn a14_no_undisclosed_or_synthetic_destination() {
    for href in [
        "https://fixture.invalid/done",
        "https://fixture.invalid/start/Preferences",
        "https://fixture.invalid/start/preferences/",
    ] {
        for deny in [true, false] {
            let mut browser = Browser {
                first: link("Preferences", href),
                ..Default::default()
            };
            let mut io = Reviewer {
                deny: deny.then_some(2),
                ..Default::default()
            };
            let request = format!("Open {ROOT}, then click Preferences");
            assert_eq!(io.run(&mut browser, &request, Mode::Plan).is_ok(), !deny);
            assert_eq!(io.kinds(), ["plan", "plan"]);
            assert_eq!(io.reviews[0]["rows"][1]["values"], SECTION);
            assert!(
                io.reviews[1]["rows"][0]["values"]
                    .as_str()
                    .unwrap()
                    .contains(href)
            );
            if deny {
                assert_eq!(browser.sent, [ROOT]);
            } else {
                assert_eq!(browser.sent, [ROOT, href]);
            }
        }
    }
    for label in ["Blue one", "a/b", "Delete", "a#b", "a%20b", "page.html"] {
        let p = compiler::local(&format!("Click {label}"), false).unwrap();
        assert!(policy::preview_link(ROOT, &p.steps[0]).is_none());
    }
}

#[test]
fn a24_sensitive_visual_links_stop_before_review_or_input() {
    for href in [
        "https://other.invalid/start",
        "https://fixture.invalid/close-account",
    ] {
        let mut b = Browser {
            fault: "visual",
            first: link("Preferences", href),
            ..Default::default()
        };
        let mut io = Reviewer::default();
        let error = io.run(&mut b, LOCAL, Mode::Plan).unwrap_err();
        assert!(error.to_string().contains("Sensitive navigation"));
        assert_eq!(b.sent, [ROOT]);
        assert_eq!(io.kinds(), ["plan"]);
    }
}

#[test]
fn a04_indirect_url_read_prefers_local_state_and_only_plans_for_absence() {
    let goal =
        "Could you open https://fixture.invalid/start and check whether Banner alerts is on?";
    for visible in [true, false] {
        let mut b = Browser {
            fault: if visible { "visible" } else { "" },
            ..Default::default()
        };
        let mut io = Reviewer::planned();
        let result = io.run(&mut b, goal, Mode::Plan).unwrap();
        if visible {
            assert_eq!(io.kinds(), ["plan"]);
            assert_eq!(b.sent, [ROOT]);
            assert!(io.calls.is_empty());
            assert_eq!(result["text"], "Banner alerts · on");
            assert_eq!(result["total"], 2);
        } else {
            assert_eq!(io.calls.len(), 1);
            assert_eq!(io.calls[0].0, "check whether Banner alerts is on?");
            assert_eq!(b.sent, [ROOT, SECTION, DETAIL]);
            assert_eq!(result["text"], "Banner alerts · off");
        }
    }
    let mut b = Browser::default();
    let mut io = Reviewer::default();
    let error = io.run(&mut b, goal, Mode::Plan).unwrap_err().to_string();
    assert!(error.contains("Task tools → AI settings"), "{error}");
    assert_eq!(b.sent, [ROOT]);
    assert_eq!(io.kinds(), ["plan"]);
    assert!(io.calls.is_empty());
}

#[test]
fn a12_pause_at_page_disclosure_rechecks_scope_without_replay() {
    for case in ["resume", "refuse", "stale", "edit"] {
        let mut b = Browser::default();
        let mut io = Reviewer::planned();
        let stop = Arc::new(AtomicBool::new(false));
        io.pause_on_share = Some(stop.clone());
        let mut opts = Options {
            conversation: false,
            mode: Mode::Plan,
            vision: false,
            image: false,
            buttons: false,
            allow_switch: false,
            provider: "local:1234/fixture".into(),
            goal: INDIRECT.into(),
        };
        let mut paused = Session::new(&mut io, &mut b, opts.clone(), stop.clone()).unwrap();
        assert!(paused.run().is_err() && stop.load(Ordering::Acquire));
        assert!(paused.saved.pending());
        let (id, revision, mut saved) = (paused.id, paused.revision, paused.saved);
        assert!(saved.disclosure.is_none() && io.calls.is_empty());
        assert_eq!(b.sent, [ROOT]);
        assert_eq!(io.kinds(), ["plan", "share"]);
        opts.mode = Mode::Action;
        match case {
            "stale" => b.frame.generation += 1,
            "refuse" => io.deny = Some(3),
            "edit" => {
                saved.edited();
                opts.goal = "Click Preferences".into();
            }
            _ => {}
        }
        let mut resumed =
            Session::new(&mut io, &mut b, opts, Arc::new(AtomicBool::new(false))).unwrap();
        resumed.id = id;
        resumed.revision = revision + 1;
        resumed.saved = saved;
        let result = resumed.run();
        match case {
            "resume" => {
                assert_eq!(result.unwrap()["text"], "Banner alerts · off");
                assert_eq!(io.kinds(), ["plan", "share", "share", "action", "action"]);
                assert_ne!(io.reviews[1]["token"], io.reviews[2]["token"]);
                assert_eq!(io.calls.len(), 1);
                assert_eq!(b.sent, [ROOT, SECTION, DETAIL]);
            }
            "edit" => {
                assert!(result.is_ok());
                assert_eq!(io.kinds(), ["plan", "share", "action"]);
                assert!(io.calls.is_empty());
                assert_eq!(b.sent, [ROOT, SECTION]);
            }
            _ => {
                assert!(result.is_err() && io.calls.is_empty());
                assert_eq!(io.reviews.len(), if case == "stale" { 2 } else { 3 });
                assert_eq!(b.sent, [ROOT]);
            }
        }
    }
}
