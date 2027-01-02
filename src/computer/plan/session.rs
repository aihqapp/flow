//! One task, one bounded ledger. Adapter calls can never manufacture approvals.
use super::{
    compiler::{self, Plan, safe},
    policy::{self, Risk},
    *,
};
use crate::computer::runtime::nonce;
use anyhow::{Context, bail, ensure};
use serde_json::{Value, json};
use std::{sync::atomic::Ordering, time::Duration};

const REVIEW: Duration = Duration::from_secs(300);
const LOOKUP: Duration = Duration::from_millis(150);
#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Mode {
    Plan,
    Action,
}
#[derive(Clone)]
pub(super) struct Options {
    pub mode: Mode,
    pub conversation: bool,
    pub vision: bool,
    pub image: bool,
    pub allow_switch: bool,
    pub buttons: bool,
    pub provider: String,
    pub goal: String,
}
pub(super) trait Port {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn event(&mut self, event: Value) -> Result<()>;
    fn decision(&mut self, deadline: Instant) -> Result<Value>;
    fn wait(&mut self, duration: Duration) -> Result<()>;
    /// Validate the selected destination and return its review label without
    /// sharing a goal, controls or images.
    fn planner_label(&mut self, provider: &str, image: bool) -> Result<String>;
    fn plan(
        &mut self,
        provider: &str,
        goal: &str,
        context: &Value,
        image: Option<&str>,
        interrupt: &Arc<AtomicBool>,
    ) -> Result<String>;
    fn hardware(&self, stamp: InputStamp) -> Result<()> {
        stamp.check().map_err(anyhow::Error::msg)
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct Scope {
    name: String,
    url: String,
    generation: u64,
}
impl From<&Frame> for Scope {
    fn from(frame: &Frame) -> Self {
        Self {
            name: frame.scope.clone(),
            url: frame.url.clone(),
            generation: frame.generation,
        }
    }
}

pub(super) struct Checkpoint {
    pub plan: Plan,
    pub cursor: usize,
    scope: Scope,
}
impl Checkpoint {
    fn at(plan: &Plan, cursor: usize, frame: &Frame) -> Self {
        Self {
            plan: plan.clone(),
            cursor,
            scope: frame.into(),
        }
    }
    pub fn pending(&self) -> bool {
        self.cursor < self.plan.steps.len()
    }
}

#[derive(PartialEq)]
pub(super) struct Attempt {
    op: String,
    name: String,
    value: Option<String>,
}
impl Attempt {
    fn from_step(step: &Step, control: Option<&Control>) -> Self {
        Self {
            op: step.op.clone(),
            name: compiler::norm(control.map_or(&step.target.name, |v| &v.name)),
            value: step.value.clone(),
        }
    }
}

#[derive(PartialEq)]
enum LocalRoute {
    OnlyTab,
    Child,
}

/// State that survives an intentional pause. Contains no live targets,
/// approvals, image buffers or controller permits.
#[derive(Default)]
pub(super) struct Continuation {
    pub rebind: Option<Checkpoint>,
    pub switched_to: Option<(u32, u64)>,
    pub calls: u8,
    route: Option<LocalRoute>,
    // The scope and destination label the user approved. A repair cannot
    // pick a new provider or look up a new label before the send-time check.
    pub disclosure: Option<(Scope, String)>,
    // Keep the original request on screen, but never send the separately
    // reviewed browser destination to a planner, even after pause/resume.
    remaining_goal: Option<String>,
    // A verified landing can be paused before the first disclosure. Never
    // restore an approval, planner call or browser input from this marker.
    pending_page: Option<Scope>,
    pub ledger: Vec<Attempt>,
    pub readouts: Vec<String>,
    pub receipts: Vec<Value>,
    pub required: Vec<(Step, Control)>,
    pub submitted: std::collections::HashSet<String>,
}
impl Continuation {
    pub fn pending(&self) -> bool {
        self.rebind.as_ref().is_some_and(Checkpoint::pending)
            || (self.pending_page.is_some() && self.calls == 0)
    }

    pub fn edited(&mut self) {
        self.route = None;
        self.rebind = None;
        self.disclosure = None;
        self.remaining_goal = None;
    }
}
pub(super) struct Session<'a> {
    pub id: String,
    pub revision: u64,
    pub stop: Arc<AtomicBool>,
    pub saved: Continuation,
    pub total: usize,
    pub attempted: bool,
    pub deadline: Instant,
    io: &'a mut dyn Port,
    adapter: &'a mut dyn Adapter,
    opts: Options,
    // Snapshot before observation. Only a real user decision may move it.
    routine_origin: InputStamp,
    last_observed: Option<Instant>,
    native_budget: Duration,
    stamp: Option<InputStamp>,
    grant: Option<Instant>,
    // A decision for one effect must still be live after reobservation.
    // It never carries over to an adjacent step or a replacement plan.
    effect_expiry: Option<Instant>,
    reviewed_links: std::collections::HashMap<usize, policy::LinkConstraint>,
}
impl<'a> Session<'a> {
    #[cfg(test)]
    pub fn new(
        io: &'a mut dyn Port,
        adapter: &'a mut dyn Adapter,
        opts: Options,
        stop: Arc<AtomicBool>,
    ) -> Result<Self> {
        Self::with_origin(io, adapter, opts, stop, InputStamp::now())
    }
    pub fn with_origin(
        io: &'a mut dyn Port,
        adapter: &'a mut dyn Adapter,
        opts: Options,
        stop: Arc<AtomicBool>,
        routine_origin: InputStamp,
    ) -> Result<Self> {
        Ok(Self {
            id: nonce()?,
            revision: 1,
            stop,
            saved: Continuation::default(),
            total: 0,
            attempted: false,
            deadline: io.now() + Duration::from_secs(1800),
            io,
            adapter,
            opts,
            routine_origin,
            last_observed: None,
            native_budget: Duration::from_secs(2),
            stamp: None,
            grant: None,
            effect_expiry: None,
            reviewed_links: Default::default(),
        })
    }
    fn check(&self) -> Result<()> {
        ensure!(
            !self.stop.load(Ordering::Acquire) && !crate::interrupted(),
            "Task interrupted."
        );
        ensure!(self.io.now() < self.deadline, "Task expired.");
        if let Some(stamp) = self.stamp {
            self.io.hardware(stamp)?
        }
        Ok(())
    }
    fn observe(&mut self, s: Option<&Step>, until: Instant) -> Result<Frame> {
        self.check()?;
        let limit = until.min(self.deadline);
        ensure!(self.io.now() < limit, "Observation expired.");
        let vision = s.is_some_and(policy::may_use_vision) && self.opts.vision;
        if vision && let Some(step) = s {
            self.adapter.prepare_lookup(step, limit)?;
            self.check()?;
        }
        let start = self.io.now();
        ensure!(start < limit, "Observation expired.");
        let f = self.adapter.observe(s, vision, limit)?;
        self.check()?;
        ensure!(
            self.io.now() <= limit && safe(&f.scope) && f.controls.len() <= 512,
            "Invalid or late observation."
        );
        if f.controls.iter().any(|c| c.visual) {
            ensure!(
                vision && self.io.now().duration_since(start) <= LOOKUP,
                "Local recognition expired."
            );
        }
        // A native AX walk is incremental. The adapter validates the window
        // on return and the overlay separately verifies the live hit before
        // it draws. Preserve the original capture clock for pixel evidence.
        self.last_observed = Some(
            if !f.url.is_empty() || f.controls.iter().any(|c| c.visual) {
                start
            } else {
                // Allow up to three reads of a large tree. This is a bounded
                // deadline, never a delay before the first read or an input.
                self.native_budget = (self.io.now().saturating_duration_since(start) * 3)
                    .clamp(Duration::from_secs(2), Duration::from_secs(8));
                self.io.now()
            },
        );
        Ok(f)
    }
    fn current_guidance(&self, frame: &Frame, step: &Step) -> Option<Value> {
        if self.opts.mode != Mode::Action
            || self.io.now().saturating_duration_since(self.last_observed?) > LOOKUP
        {
            return None;
        }
        let window = self.adapter.guidance_window(frame)?;
        self.io.hardware(self.routine_origin).ok()?;
        guidance::verified(window, frame, step)
    }

    // A local literal can use the just-returned AX outline for binding.
    // A review row is not a permit: dispatch still obtains its own current
    // frame after the decision, and verification observes the effect anew.
    fn native_binding(&self, frame: &Frame, step: &Step) -> Option<Control> {
        if !self.opts.conversation
            || self.opts.buttons
            || self.saved.calls != 0
            || self.saved.route.is_some()
            || self.revision != 1
            || !frame.url.is_empty()
            || !frame.continuous
            || frame.generation == 0
            || step.target.role == "picked"
            || frame.controls.iter().any(|c| c.visual)
            || self.io.now().saturating_duration_since(self.last_observed?) > LOOKUP
        {
            return None;
        }
        self.adapter.guidance_window(frame)?;
        self.io.hardware(self.routine_origin).ok()?;
        let mut candidates = policy::candidates(frame, step).into_iter();
        let control = candidates.next()?;
        (candidates.next().is_none() && (control.enabled || step.op == "read")).then_some(control)
    }
    fn progress(&mut self, text: &str) -> Result<()> {
        self.io.event(json!({"event":"progress","session":self.id,"revision":self.revision,"paused":false,"text":text,"total":self.total,"receipts":self.saved.receipts}))
    }
    fn prompt(
        &mut self,
        kind: &str,
        scope: &str,
        index: usize,
        rows: Vec<Value>,
        reason: &str,
        choices: &[String],
    ) -> Result<usize> {
        self.check()?;
        let eligible = self.opts.conversation
            && kind == "action"
            && choices.is_empty()
            && rows.first().is_some_and(|row| {
                row["ordinal"] == index + 1
                    && row["classification"] == "routine"
                    && row["routine_eligible"] == true
            });
        self.stamp = None;
        let issued = self.io.now();
        let validity = if self.opts.conversation && kind == "sensitive" {
            Duration::from_secs(30)
        } else {
            REVIEW
        };
        let expiry = (issued + validity).min(self.deadline);
        let token = nonce()?;
        let prompt = nonce()?;
        let question = !choices.is_empty();
        self.io.event(
            json!({"event":if question{"question"}else{"review"},"session":self.id,
            "revision":self.revision,"prompt":prompt,"token":token,"kind":kind,"scope":scope,
            "planner_image":kind=="share" && self.opts.image,
            "text":if kind == "share" { self.planner_goal() } else { &self.opts.goal },
            "total":self.total,"current":index+1,"rows":rows,"choices":choices,"reason":reason,
            "expires_in_ms":expiry.saturating_duration_since(self.io.now()).as_millis().max(1)}),
        )?;
        let reply = self.io.decision(expiry)?;
        self.check()?;
        ensure!(
            self.io.now() < expiry
                && reply["session"] == self.id
                && reply["revision"] == self.revision
                && reply["prompt"] == prompt
                && reply["token"] == token,
            "Expired or stale decision."
        );
        if question {
            ensure!(reply["op"] == "answer", "A separate choice is required.");
            self.routine_origin = InputStamp::now();
            let text = reply["text"].as_str().context("No choice.")?;
            return choices
                .iter()
                .position(|s| s == text)
                .or_else(|| text.parse::<usize>().ok()?.checked_sub(1))
                .filter(|i| *i < choices.len())
                .context("Invalid choice.");
        }
        ensure!(reply["op"] == "decide", "Expected a decision.");
        match reply["decision"].as_str() {
            Some("routine") if eligible => {
                ensure!(
                    self.io.now() < issued + Duration::from_secs(2),
                    "Stale routine action."
                );
                // A silent round trip is never a new takeover baseline.
                self.io.hardware(self.routine_origin)?;
            }
            Some("authorized_text")
                if kind == "share"
                    && self.opts.conversation
                    && !self.opts.image
                    && self.revision == 1
                    && self.saved.calls == 0
                    && self.saved.receipts.is_empty()
                    && self.saved.ledger.is_empty() =>
            {
                // Permission to consult the configured text provider is
                // not a human click. Never absorb intervening user input.
                self.io.hardware(self.routine_origin)?;
            }
            Some("approve") => self.routine_origin = InputStamp::now(),
            _ => bail!("Review denied. Remaining work discarded."),
        }
        self.stamp = Some(self.routine_origin);
        if self.opts.conversation && kind == "sensitive" {
            self.effect_expiry = Some(expiry);
        }
        Ok(0)
    }
    fn planner_goal(&self) -> &str {
        self.saved
            .remaining_goal
            .as_deref()
            .unwrap_or(&self.opts.goal)
    }
    // Check the destination only once we need a model. The transport checks
    // again before sending in case the selected CLI changed during review.
    fn check_planner(&mut self) -> Result<String> {
        ensure!(
            !self.opts.buttons,
            "In Buttons, use a button’s exact name, such as “Click Next”."
        );
        ensure!(
            !matches!(self.opts.provider.trim(), "" | "offline"),
            "Choose an AI provider in Task tools → AI settings or name the exact control."
        );
        self.io.planner_label(&self.opts.provider, self.opts.image)
    }
    fn proposal(&mut self, f: &Frame, repair: bool) -> Result<Plan> {
        ensure!(
            compiler::shareable(self.planner_goal()),
            "Private destination or sensitive input. Keep this task local."
        );
        let scope = Scope::from(f);
        ensure!(
            self.saved.calls == u8::from(repair),
            "Planner budget exhausted."
        );
        let (activity, label) = if repair {
            let (_, label) = self
                .saved
                .disclosure
                .as_ref()
                .filter(|(approved, _)| approved == &scope)
                .context("Disclosure scope changed. No repair shared.")?;
            // This revision retains the verified prefix. Its new length
            // will only be known once a validated replacement arrives.
            self.total = 0;
            ("Updating the plan", label.clone())
        } else {
            let label = self.check_planner()?;
            let image = if self.opts.image {
                "Flow may include one masked layout of those controls."
            } else {
                "Text only."
            };
            let goal = if self.saved.remaining_goal.is_some() {
                "the remaining request (page address excluded)"
            } else {
                "your request"
            };
            let reason = format!(
                "Share {goal} with {label} for a plan and up to one text-only revision. Each request can include names, types and enabled states for up to 120 controls. {image}"
            );
            self.prompt(
                "share",
                &f.scope,
                self.saved.receipts.len(),
                vec![],
                &reason,
                &[],
            )?;
            self.saved.disclosure = Some((scope, label.clone()));
            ("Planning", label)
        };
        self.progress(&format!("{activity} with {label}…"))?;
        let current = self.observe(None, self.deadline)?;
        ensure!(
            policy::same_scope(f, &current),
            "Target changed before planning."
        );
        let goal = self.planner_goal().to_owned();
        let mut context = compiler::context(&goal, &current, repair);
        if repair {
            context["verified_prefix"] = json!(self.saved.receipts.len());
            context["remaining_steps"] = json!(32 - self.saved.receipts.len());
            if let Some(point) = &self.saved.rebind {
                let missing = &point.plan.steps[point.cursor].target;
                if goal.contains(&missing.name) {
                    context["missing"] = json!(missing);
                }
            }
        }
        let image = if !repair && self.opts.image {
            self.check()?;
            let png = self
                .adapter
                .planner_image(&current, &context, self.deadline)?;
            self.check()?;
            if png.is_some() {
                let fresh = self.observe(None, self.deadline)?;
                ensure!(
                    fresh == current,
                    "The target changed while preparing the layout. Nothing shared."
                );
            }
            png
        } else {
            None
        };
        self.saved.calls += 1;
        self.check()?;
        let raw = self.io.plan(
            &self.opts.provider,
            &goal,
            &context,
            image.as_deref(),
            &self.stop,
        )?;
        self.check()?;
        let plan = compiler::decode(&raw, &goal)?;
        for step in &plan.steps {
            // Omission cannot authorize binding an existing control.
            for control in policy::candidates(&current, step) {
                ensure!(
                    context["controls"].as_array().is_some_and(|list| list
                        .iter()
                        .any(|v| v["name"] == control.name && v["role"] == control.role)),
                    "Proposed target was outside the shared controls."
                );
            }
        }
        if plan.clarify {
            let description = plan
                .outcomes
                .iter()
                .map(|outcome| {
                    let step = &plan.steps[outcome.step - 1];
                    format!(
                        "{} · {} · {} {}",
                        outcome.kind.replace('_', " "),
                        step.target.role,
                        step.target.name,
                        step.value.as_deref().unwrap_or("")
                    )
                })
                .collect::<Vec<_>>()
                .join(" / ");
            ensure!(safe(&description), "Specify the intended result.");
            let choice = self.prompt(
                "question",
                &f.scope,
                self.saved.receipts.len(),
                vec![],
                "Which result do you want? This choice grants no approval.",
                &[description, "Cancel and edit the goal".into()],
            )?;
            ensure!(choice == 0, "Clarify the result and submit again.");
            self.revision += 1;
            self.grant = None;
        }
        Ok(plan)
    }

    fn resolve(&mut self, frame: &mut Frame, s: &Step) -> Result<Option<Control>> {
        let mut matches = policy::candidates(frame, s);
        if s.op == "point" {
            ensure!(
                matches.len() == 1,
                "Name one unique visible control to point to."
            );
        }
        if matches.len() > 1 || s.target.role == "picked" {
            matches.retain(|c| {
                c.enabled
                    && !c.name.is_empty()
                    && (s.target.role != "picked"
                        || matches!(c.effect, Effect::Select | Effect::Press | Effect::Navigate))
            });
            ensure!(!matches.is_empty(), "Point to an identifiable control.");
            let labels: Vec<_> = matches
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    format!(
                        "{}. {} · {} · {} {:?}",
                        i + 1,
                        c.name,
                        c.role,
                        c.within,
                        c.bounds
                    )
                })
                .collect();
            let selected = self.prompt(
                "question",
                &frame.scope,
                0,
                vec![],
                "Choose the exact control. This does not approve input.",
                &labels,
            )?;
            self.revision += 1;
            self.grant = None;
            // A choice identifies a control. Both read-only steps and
            // already-satisfied states need current evidence after the wait.
            let mut chosen = matches.swap_remove(selected);
            let fresh = self.observe(Some(s), self.io.now() + self.native_budget)?;
            ensure!(
                policy::same_scope(frame, &fresh),
                "Target changed during selection."
            );
            let mut hits = fresh.controls.iter().filter(|c| c.id == chosen.id);
            let current = hits.next().context("Chosen control disappeared.")?;
            if s.op == "read" {
                chosen.value.clone_from(&current.value);
            }
            ensure!(
                hits.next().is_none() && *current == chosen,
                "The selected control changed. Choose again."
            );
            *frame = fresh;
            return Ok(Some(chosen));
        }
        Ok(matches.pop())
    }
    fn bind(&mut self, f: &Frame, plan: &mut Plan, i: usize, c: Option<&Control>) -> Result<Risk> {
        let independent = plan.independent_presses;
        let arithmetic = plan
            .steps
            .last()
            .is_some_and(|s| s.expect.kind == "numeric")
            && plan
                .steps
                .iter()
                .all(|s| matches!(s.expect.kind.as_str(), "numeric" | "cleared"));
        // A literal instruction to open a control and inspect something
        // inside it provides an independent expected result. Do not infer
        // that a successful AXPress alone opened the requested panel.
        let arrival = if self.opts.conversation
            && plan.literal
            && i == 0
            && self.saved.receipts.is_empty()
            && c.is_some_and(|v| v.effect == Effect::Button)
            && let [first, next] = plan.steps.as_slice()
            && first.op == "activate"
            && first.expect.kind == "effect"
            && matches!(next.op.as_str(), "read" | "wait_for")
        {
            Some(next.target.clone())
        } else {
            None
        };
        if c.is_some_and(|control| matches!(control.effect, Effect::Button | Effect::Editor))
            && !matches!(plan.steps[i].op.as_str(), "point" | "read" | "wait_for")
        {
            ensure!(
                plan.literal
                    && (arithmetic
                        || arrival.is_some()
                        || (plan.steps.len() == 1 && self.saved.receipts.is_empty())),
                "This control needs a separate, explicit request. No input sent."
            );
        }
        let standalone = plan.steps.len() == 1;
        let s = &mut plan.steps[i];
        if let Some(target) = arrival {
            s.expect = Expect {
                kind: "appeared".into(),
                target: Some(target),
            };
        }
        // Selecting a tab can reveal a heading with the same text. Keep
        // the selected control's actual role for final identity readback.
        if self.opts.conversation
            && s.op == "select"
            && s.target.role == "any"
            && let Some(item) = c.filter(|c| c.effect == Effect::Select)
        {
            s.target.role.clone_from(&item.role);
        }
        // A literal press on a real binary switch requests a toggle. Bind
        // the inverse once, before review. A subsequent state change
        // invalidates the press instead of inverting the new state.
        if self.opts.conversation
            && independent
            && standalone
            && plan.literal
            && s.op == "activate"
            && s.expect.kind == "effect"
            && let Some(toggle) =
                c.filter(|v| v.effect == Effect::Setting && v.role == "switch" && !v.visual)
        {
            let desired = match toggle.value.as_str() {
                "on" => "off",
                "off" => "on",
                _ => bail!("I couldn't determine the current switch state."),
            };
            s.op = "set_state".into();
            s.target.role = "switch".into();
            s.value = Some(desired.into());
            s.expect.kind = "value_equals".into();
        }
        policy::specialize(f, s, c, plan.literal, independent)?;
        if self.opts.conversation {
            if s.expect.kind == "input_count"
                && c.is_some_and(|v| v.effect == Effect::Button && policy::opens_editor(&v.name))
            {
                s.expect.kind = "editor_opened".into();
            } else if s.expect.kind == "input_count" && c.is_some() && display::key(f) == c {
                s.expect.kind = "cleared".into();
            } else if s.expect.kind == "input_count" && c.is_some_and(|v| display::press(f, v)) {
                s.expect.kind = "digit".into();
            }
            policy::action_risk(f, s, c, self.opts.vision)
        } else {
            policy::risk(f, s, c, self.opts.vision)
        }
    }
    fn review(
        &mut self,
        plan: &Plan,
        i: usize,
        f: &Frame,
        c: Option<&Control>,
        risk: Risk,
        preparing_page: bool,
    ) -> Result<()> {
        let per_action = self.opts.mode == Mode::Action;
        let granted = self.grant.is_some_and(|end| end > self.io.now());
        if risk == Risk::Routine && granted && !per_action {
            return Ok(());
        }
        let mut rows = vec![];
        let mut future_scope = false;
        let mut base = None;
        let mut links = std::collections::HashMap::new();
        for (j, item) in plan.steps.iter().enumerate().skip(i) {
            let possible = if future_scope {
                vec![]
            } else {
                policy::candidates(f, item)
            };
            let found = if j == i {
                c
            } else if possible.len() == 1 {
                possible.first()
            } else {
                None
            };
            future_scope |= matches!(item.op.as_str(), "switch_app" | "navigate")
                || found.is_some_and(|v| v.effect == Effect::Navigate);
            let mut reviewed = item.clone();
            if j > i && found.is_some() && reviewed.op != "draw_rectangle" {
                policy::specialize(
                    f,
                    &mut reviewed,
                    found,
                    plan.literal,
                    plan.independent_presses,
                )?;
            }
            let r = if j == i {
                risk
            } else if reviewed.op != "draw_rectangle"
                && (found.is_some() || matches!(reviewed.op.as_str(), "scroll" | "navigate"))
            {
                policy::risk(f, &reviewed, found, self.opts.vision)?
            } else if matches!(item.op.as_str(), "read" | "wait_for") {
                Risk::Inspect
            } else if matches!(item.op.as_str(), "set_state" | "set_text" | "switch_app") {
                Risk::Sensitive
            } else {
                Risk::Routine
            };
            if j > i && reviewed.expect.kind == "effect" {
                reviewed.expect.kind = if !f.url.is_empty() && policy::named_link(&reviewed) {
                    "destination"
                } else {
                    "verify reviewed selection or linked counter"
                }
                .into();
            }
            if plan.literal && !per_action && risk == Risk::Routine && !f.url.is_empty() {
                if reviewed.op == "navigate" {
                    base = reviewed.value.clone();
                } else if found.is_none()
                    && let Some(constraint) = base
                        .as_deref()
                        .and_then(|url| policy::preview_link(url, &reviewed))
                {
                    links.insert(j, constraint);
                }
            }
            rows.push(policy::row(
                self.saved.receipts.len() + j - i,
                &reviewed,
                found,
                r,
                self.opts.vision,
                !f.url.is_empty(),
                links.get(&j),
            ));
        }
        let kind = if risk == Risk::Sensitive {
            "sensitive"
        } else if per_action {
            "action"
        } else {
            "plan"
        };
        let reason = if preparing_page {
            "Open only this address to inspect its controls locally. Sharing and further actions require separate review."
        } else if self.opts.conversation && risk == Risk::Sensitive {
            match c.map(|v| v.effect) {
                Some(Effect::Delete) => {
                    "This may permanently remove data. Confirm this exact destination."
                }
                Some(Effect::Submit) => {
                    "This sends the displayed value outside the app. Check the recipient and contents."
                }
                Some(Effect::Setting | Effect::Slider) => {
                    "This change may reduce protection or expose data. Check the control and requested value."
                }
                _ => {
                    "This destination may disclose information or cause an irreversible change. Check the exact effect."
                }
            }
        } else if risk == Risk::Sensitive {
            "Confirm this specific effect before it happens."
        } else if self.saved.route == Some(LocalRoute::OnlyTab) {
            "Look for this setting in the only available tab. Its contents are unknown. No setting will be changed."
        } else if self.saved.calls == 2 || self.saved.route == Some(LocalRoute::Child) {
            "The route changed. Review the remaining steps."
        } else {
            "Check the target and required results."
        };
        if self.opts.conversation
            && kind == "action"
            && policy::routine_eligible(f, &plan.steps[i], c, plan.literal, self.opts.vision)
        {
            rows[0]["routine_eligible"] = json!(true);
            // This is a transient cursor binding, never result evidence.
            // No new observation or planner request is needed for display.
            let step = &plan.steps[i];
            if matches!(
                step.op.as_str(),
                "activate" | "select" | "select_tool" | "set_state"
            ) && let Some(cursor) = self.current_guidance(f, step)
                && c.is_some_and(|item| !item.visual && cursor["identity"] == item.id)
            {
                rows[0]["cursor"] = cursor;
            }
        }
        self.prompt(kind, &f.scope, self.saved.receipts.len(), rows, reason, &[])?;
        if kind == "plan" {
            self.reviewed_links = links;
            self.grant = Some(self.deadline.min(self.io.now() + REVIEW))
        }
        Ok(())
    }
    fn settle(
        &mut self,
        before: &Frame,
        s: &Step,
        bound: Option<&Control>,
        deadline: Instant,
    ) -> Result<Frame> {
        let mut backoff = Duration::from_millis(20);
        loop {
            let f = self.observe(Some(s), deadline)?;
            if policy::verified(before, &f, s, bound)? {
                return Ok(f);
            }
            let left = deadline.saturating_duration_since(self.io.now());
            ensure!(!left.is_zero(), "No evidence.");
            self.io.wait(backoff.min(left))?;
            backoff = (backoff * 2).min(Duration::from_millis(160));
        }
    }
    fn verify_required(&self, frame: &Frame) -> Result<()> {
        for (step, original) in &self.saved.required {
            let hits = policy::candidates(frame, step);
            ensure!(
                hits.len() == 1
                    && hits[0].id == original.id
                    && hits[0].parent == original.parent
                    && hits[0].effect == original.effect
                    && hits[0].role == original.role
                    && hits[0].within == original.within
                    && if step.expect.kind == "selected" {
                        hits[0].selected == Some(true)
                    } else {
                        policy::satisfied(step, hits.first())
                    },
                "Final target or state changed."
            );
        }
        Ok(())
    }

    fn dispatch_once(
        &mut self,
        idx: usize,
        s: &Step,
        c: Option<&Control>,
        live: &Frame,
        deadline: Instant,
    ) -> Result<()> {
        let key = Attempt::from_step(s, c);
        ensure!(
            self.saved.calls < 2 || !self.saved.ledger.contains(&key),
            "Refusing a repeated effect."
        );
        self.check()?;
        let deadline = self
            .effect_expiry
            .take()
            .map_or(deadline, |until| until.min(deadline));
        ensure!(self.io.now() < deadline, "Permission expired.");
        let permit = Permit {
            session: self.id.clone(),
            revision: self.revision,
            ordinal: idx + 1,
            scope: live.scope.clone(),
            generation: live.generation,
            deadline,
            hardware: self.stamp.context("Missing approval.")?,
            interrupt: self.stop.clone(),
            step: s.clone(),
            control: c.cloned(),
            #[cfg(test)]
            fixture: false,
            _private: (),
        };
        self.saved.ledger.push(key);
        self.attempted = true;
        let receipt = self.adapter.dispatch(permit);
        match receipt {
            Ok(Receipt::Rejected) => {
                self.attempted = false;
                bail!("Rejected before input.")
            }
            Ok(Receipt::Acknowledged) => {}
            _ => bail!(
                "Action unconfirmed. Check the target and any held inputs. Flow will not retry."
            ),
        }
        Ok(())
    }
    fn dispatch(
        &mut self,
        idx: usize,
        s: &Step,
        c: Option<Control>,
        observed: &Frame,
    ) -> Result<Frame> {
        let deadline = self
            .grant
            .unwrap_or(self.io.now() + REVIEW)
            .min(self.deadline);
        let live = self.observe(Some(s), deadline)?;
        if s.op == "switch_app" {
            // The destination may contain controls with identical names
            // and adapter-local IDs. Close the source's proofs while pinned.
            self.verify_required(&live)?;
        }
        let current = policy::candidates(&live, s);
        ensure!(
            policy::same_scope(observed, &live)
                && live.continuous
                && (self.saved.route.is_none() || s.op != "select" || *observed == live)
                && (!c.as_ref().is_some_and(|v| v.effect == Effect::Button) || *observed == live)
                && live.canvas == observed.canvas
                && live.scroll == observed.scroll
                && (current.len() <= 1
                    || s.target.role == "picked"
                    || current == policy::candidates(observed, s))
                && c.as_ref().is_none_or(|v| current.contains(v)),
            "Target changed during review. No input sent."
        );
        if self.opts.conversation {
            let risk = policy::action_risk(&live, s, c.as_ref(), self.opts.vision)?;
            ensure!(
                risk != Risk::Sensitive || &live == observed,
                "The confirmed effect changed. No input sent."
            );
        } else {
            policy::risk(&live, s, c.as_ref(), self.opts.vision)?;
        }
        // Observation limits total lookup time. The adapter owns the
        // acquisition timestamp and clips the actual input to its frame age.
        self.dispatch_once(idx, s, c.as_ref(), &live, deadline)?;
        if s.expect.kind == "input_count" {
            // Delivery has no independently specified semantic result. Read
            // back the window, but never promote a repaint to verification.
            let observed = self
                .observe(Some(s), deadline.min(self.io.now() + self.native_budget))
                .context("Press sent. I could not check the window. I will not retry.")?;
            ensure!(
                policy::same_scope(&live, &observed),
                "Press sent. The window changed. Check the result."
            );
            self.attempted = false;
            return Ok(observed);
        }
        let window =
            if s.op == "navigate" || c.as_ref().is_some_and(|v| v.effect == Effect::Navigate) {
                Duration::from_secs(5)
            } else {
                self.native_budget
            };
        let result = self
            .settle(&live, s, c.as_ref(), deadline.min(self.io.now() + window))
            .map_err(|_| anyhow::anyhow!("Sent to app · check result. No retry."))?;
        self.attempted = false;
        Ok(result)
    }

    fn record(&mut self, result: &str, native_input: Option<&Step>) -> Result<()> {
        let ordinal = self.saved.receipts.len() + 1;
        self.saved
            .receipts
            .push(json!({"ordinal":ordinal,"outcome":result}));
        let text = format!("Step {ordinal} · {result}");
        let Some(step) = native_input else {
            return self.progress(&text);
        };
        let mut event = json!({"event":"progress","session":self.id,"revision":self.revision,"paused":false,"text":text,"total":self.total,"receipts":self.saved.receipts});
        if step.op == "switch_app"
            && let Some((from, to)) = self.adapter.focus_change()
        {
            self.saved.switched_to = Some((to.pid, u64::from(to.window_id)));
            super::super::runtime::undo::planned_focus(from, to, &mut event)?;
        } else {
            super::super::runtime::undo::invalidate_redo(&mut event)?;
        }
        self.io.event(event)
    }
    fn initial_plan(&mut self, last: &mut Frame) -> Result<Plan> {
        if let Some(scope) = &self.saved.pending_page {
            ensure!(
                last.continuous && *scope == Scope::from(&*last),
                "The verified browser page changed. Nothing shared."
            );
        }
        if self.saved.remaining_goal.is_none() {
            let goal = &self.opts.goal;
            if self.opts.conversation
                && !self.opts.buttons
                && let Some(mut point) = compiler::point(goal)?
            {
                compiler::ground_guidance(last, &mut point.steps[0])?;
                return Ok(point);
            }
            if self.opts.conversation && !self.opts.buttons && last.url.is_empty() {
                if let Some(calc) = arithmetic::plan(goal, last)? {
                    return Ok(calc);
                }
                if let Some(movement) = compiler::movement(goal) {
                    return Ok(movement);
                }
            }
            if !self.opts.buttons
                && last.url.is_empty()
                && let Some(local) = compiler::window_action(goal, last, self.opts.conversation)?
            {
                return Ok(local);
            }
            if !self.opts.buttons
                && last.url.is_empty()
                && let Some(edit) = compiler::editor(goal)?
            {
                ensure!(
                    last.controls
                        .iter()
                        .any(|control| control.effect == Effect::Editor),
                    "Focus a blank, writable local document first. Flow will not overwrite text or type into a form."
                );
                return Ok(edit);
            }
            let local = compiler::for_frame(goal, self.opts.buttons, last).filter(|plan|{
                // In conversation, even a direct question may concern a
                // setting behind a panel. Try a local panel or the configured
                // planner rather than silently losing the hidden read.
                !(self.opts.conversation && !self.opts.buttons
                    && matches!(plan.steps.as_slice(),[s] if s.op=="read" && s.target.role=="switch" && !policy::switch_visible(last,s)))
            });
            let can_prepare = last.url == "about:blank"
                && !self.opts.buttons
                && self.saved.ledger.is_empty()
                && self.saved.receipts.is_empty()
                && self.saved.calls == 0;
            let indirect_read = can_prepare && compiler::indirect_read(goal)
                && local.as_ref().is_some_and(|plan| matches!(plan.steps.as_slice(),
                    [first, read] if first.op == "navigate" && read.op == "read" && read.target.role == "switch"));
            if let Some(plan) = local
                && !indirect_read
            {
                return Ok(plan);
            }
            if can_prepare {
                self.prepare_page(last, indirect_read)?;
            } else if !self.opts.buttons
                && self.saved.ledger.is_empty()
                && self.saved.calls == 0
                && let Some(tab) = policy::only_tab(last)
                && let Some(lookup) = compiler::local(goal, false)
                && let [read] = lookup.steps.as_slice()
                && read.op == "read"
                && read.target.role == "switch"
                && compiler::valid_selector(&read.target)
                && !crate::privacy::blocked("Control", "", &read.target.name)
            {
                self.saved.route = Some(LocalRoute::OnlyTab);
                return Ok(read_through(tab, read));
            }
        }
        if let Some(goal) = &self.saved.remaining_goal
            && let Some(plan) = compiler::local(goal, false)
            && let [read] = plan.steps.as_slice()
            && read.op == "read"
            && read.target.role == "switch"
            && policy::switch_visible(last, read)
        {
            return Ok(plan);
        }
        self.proposal(last, false)
    }

    // A planner cannot see the requested site's controls on about:blank.
    // Only a complete, explicit URL can be reviewed as a separate first
    // operation. Never run a partially understood list of actions.
    fn prepare_page(&mut self, last: &mut Frame, indirect_read: bool) -> Result<()> {
        let (first, Some(rest)) = compiler::clauses(compiler::instruction(&self.opts.goal)) else {
            return Ok(());
        };
        let Some(page) = compiler::local(first, false) else {
            return Ok(());
        };
        let [step] = page.steps.as_slice() else {
            return Ok(());
        };
        if step.op != "navigate" {
            return Ok(());
        }
        let goal = rest.trim().to_owned();
        ensure!(
            safe(&goal.replace('\n', " "))
                && compiler::shareable(&self.opts.goal)
                && compiler::shareable(&goal)
                && (indirect_read || compiler::local(&goal, false).is_none())
                && last.continuous
                && self.adapter.supports(step),
            "Provide a public address and a separate planning request."
        );
        // A fully understood switch question may be answered on arrival.
        // Other requests need a usable planner before opening even the URL.
        if !indirect_read {
            self.check_planner()?;
        }
        let risk = policy::risk(last, step, None, false)?;
        self.total = 1;
        self.review(&page, 0, last, None, risk, true)?;
        *last = self.dispatch(0, step, None, last)?;
        self.grant = None;
        self.reviewed_links.clear();
        self.saved.disclosure = None;
        self.saved.remaining_goal = Some(goal);
        self.saved.pending_page = Some(Scope::from(&*last));
        self.record("verified", None)?;
        self.check()?;
        // Swift accepts a new plan length only on a fresh revision. Keep
        // the navigation receipt and ledger to prevent retry or replay.
        self.revision += 1;
        self.total = 0;
        self.progress("Page verified. Checking the remaining request…")
    }

    // No planner can emit this operation. The application adapter resolves
    // the entire explicit request before we grant any launch permission.
    pub fn run_applications(&mut self) -> Result<Value> {
        self.progress("Finding applications on this Mac…")?;
        let frame = self.observe(None, self.deadline)?;
        let plan = apps::plan(&frame)?;
        let exact = apps::exact_list(&self.opts.goal, &frame);
        let cursor = if let Some(point) = self.saved.rebind.take() {
            ensure!(
                point.scope == Scope::from(&frame) && point.plan.steps == plan.steps,
                "The previous application list changed. Start a fresh task."
            );
            point.cursor
        } else {
            0
        };
        let pending = &plan.steps[cursor..];
        self.total = self.saved.receipts.len() + pending.len();
        ensure!(
            self.total <= 32 && !pending.is_empty(),
            "Invalid application plan length."
        );
        ensure!(
            pending.iter().all(|step| self.adapter.supports(step)
                && !self.saved.ledger.contains(&Attempt::from_step(step, None))),
            "The plan would repeat an earlier launch."
        );
        self.saved.rebind = Some(Checkpoint::at(&plan, cursor, &frame));
        for i in cursor..plan.steps.len() {
            self.check()?;
            let ordinal = self.saved.receipts.len() + 1;
            let individual = self.opts.mode == Mode::Action;
            if individual || self.grant.is_none() {
                let mut rows: Vec<_> = plan.steps[i..]
                    .iter()
                    .enumerate()
                    .map(|(offset, step)| apps::row(ordinal + offset, step))
                    .collect();
                if individual && self.opts.conversation && exact {
                    rows[0]["routine_eligible"] = json!(true);
                }
                self.prompt(
                    if individual { "action" } else { "plan" },
                    &frame.scope,
                    ordinal - 1,
                    rows,
                    "Open the listed applications in order. No typing, clicks or calls.",
                    &[],
                )?;
                self.grant = Some(self.deadline.min(self.io.now() + REVIEW));
            }
            let deadline = self.grant.context("Missing application approval.")?;
            let step = &plan.steps[i];
            let live = self.observe(Some(step), deadline)?;
            ensure!(frame == live, "Application changed after review.");
            self.dispatch_once(ordinal - 1, step, Some(&live.controls[i]), &live, deadline)?;
            self.check()?;
            let (pid, started) = self
                .adapter
                .application_process()
                .filter(|(p, t)| *p > 0 && *t > 0)
                .context("Application launch unconfirmed. Check the app before retrying.")?;
            self.attempted = false;
            self.saved.rebind = Some(Checkpoint::at(&plan, i + 1, &frame));
            self.record("verified", None)?;
            if i + 1 == plan.steps.len() {
                self.check()?;
                return Ok(
                    json!({"event":"result","session":self.id,"revision":self.revision,
                    "total":self.total,"receipts":self.saved.receipts,"outcome":"verified",
                    "application_pid":pid,"application_started":started,"application_path":live.controls[i].id,
                    "text":format!("{} is in front.",live.controls[i].name)}),
                );
            }
        }
        bail!("No application to open.")
    }

    pub fn run(&mut self) -> Result<Value> {
        self.progress("Checking the selected target…")?;
        ensure!(
            safe(&self.opts.goal.replace('\n', " ")),
            "Unsafe or oversized request."
        );
        // A window resize only needs the window itself. Never walk the
        // contents of a document to act on its window frame.
        let resize = compiler::maximize(&self.opts.goal)
            .filter(|step| !self.opts.buttons && self.adapter.supports(step));
        let point = if self.opts.conversation && !self.opts.buttons {
            compiler::point(&self.opts.goal)?
                .and_then(|p| p.steps.into_iter().next())
                .filter(|step| self.adapter.supports(step))
        } else {
            None
        };
        let movement = if self.opts.conversation && !self.opts.buttons {
            compiler::movement(&self.opts.goal)
                .and_then(|p| p.steps.into_iter().next())
                .filter(|s| self.adapter.supports(s))
        } else {
            None
        };
        let inspection = if self.opts.conversation && !self.opts.buttons {
            compiler::local(&self.opts.goal, false)
                .filter(|p| p.steps.len() == 1)
                .and_then(|p| p.steps.into_iter().next())
                .filter(|s| s.op == "read" && s.target.role == "switch" && self.adapter.supports(s))
        } else {
            None
        };
        let mut last = self.observe(
            resize
                .as_ref()
                .or(point.as_ref())
                .or(movement.as_ref())
                .or(inspection.as_ref()),
            self.deadline,
        )?;
        let (mut plan, mut i) = if let Some(point) = self.saved.rebind.take() {
            // The evidence for an unexpected child panel lives only for
            // this uninterrupted revision. Never reconstruct it on resume.
            ensure!(
                self.saved.route.is_none() || point.cursor != 0,
                "The proposed panel needs a fresh task after a pause."
            );
            // A browser keeps its continuous observer. Native observers reopen
            // and require the same pinned window and fresh review.
            ensure!(
                point.scope.name == last.scope
                    && (last.url.is_empty() && point.scope.url.is_empty()
                        || Scope::from(&last) == point.scope),
                "The previous target is no longer available."
            );
            (point.plan, point.cursor)
        } else {
            let proposed = self.initial_plan(&mut last)?;
            if !self.saved.ledger.is_empty() {
                ensure!(
                    proposed
                        .steps
                        .iter()
                        .all(|s| !self.saved.ledger.contains(&Attempt::from_step(s, None))),
                    "Correction repeats completed work."
                );
            }
            (proposed, 0)
        };
        self.total = self.saved.receipts.len() + plan.steps.len() - i;
        ensure!(
            self.total <= if self.opts.buttons { 12 } else { 32 },
            "Task operation budget exhausted."
        );
        ensure!(
            plan.steps[i..].iter().all(|s| self.adapter.supports(s)
                && (s.op != "switch_app"
                    || self.opts.allow_switch && plan.literal && !self.opts.buttons)),
            "Unsupported operation on this surface."
        );
        if plan.steps.len() > 1 {
            ensure!(
                last.continuous,
                "Continuous identity required for grouped work."
            );
        }

        let mut pinned: Vec<Option<Control>> = vec![None; plan.steps.len()];
        let mut revealed_by: Option<Control> = None;
        let mut child: Option<Control> = None;

        self.saved.rebind = Some(Checkpoint::at(&plan, i, &last));
        self.saved.pending_page = None;
        while i < plan.steps.len() {
            self.check()?;
            let arrived = i > 0
                && plan.steps[i - 1].op == "navigate"
                && !last.url.is_empty()
                && plan.steps[i - 1].value.as_ref() == Some(&last.url);
            let mut candidate = child.take().filter(|_| {
                i + 1 == plan.steps.len()
                    && compiler::local(self.planner_goal(), false)
                        .is_some_and(|goal| goal.steps.as_slice() == &plan.steps[i..])
            });
            let s = &mut plan.steps[i];
            if self.grant.is_some_and(|expiry| self.io.now() >= expiry) {
                self.grant = None;
                self.stamp = None
            }
            // macOS can compile the local text model on first use. Only
            // eligible sparse controls trigger this synthetic initialization.
            // Keep the task and grant clocks running, then reobserve before
            // binding. No pixels or control evidence survive preparation.
            if self.opts.vision && policy::may_use_vision(s) {
                let until = self.deadline.min(self.grant.unwrap_or(self.deadline));
                self.adapter.prepare_lookup(s, until)?;
                self.check()?;
            }
            let end = (self.io.now()
                + if s.op == "wait_for" {
                    REVIEW
                } else {
                    self.native_budget
                })
            .min(self.deadline)
            .min(self.grant.unwrap_or(self.deadline));
            let mut delay = Duration::from_millis(20);
            let mut repair = None;
            let (frame, c) = loop {
                // A named native point already has a fresh, point-only
                // observation. Reuse it only for this read, never for
                // dispatch. The overlay will validate the actual AX hit.
                if i == 0
                    && s.op == "point"
                    && point.is_some()
                    && last.url.is_empty()
                    && self.current_guidance(&last, s).is_some()
                {
                    break (last.clone(), policy::candidates(&last, s).pop());
                }
                // Ordinary AX targets need no projection. Window geometry
                // and movement evidence are valid only for the exact intent
                // supplied with the first snapshot.
                if plan.literal
                    && (matches!(s.op.as_str(), "activate" | "read" | "set_state")
                        || (i == 0 && resize.as_ref().or(movement.as_ref()) == Some(&*s)))
                    && let Some(control) = self.native_binding(&last, s)
                {
                    break (last.clone(), Some(control));
                }
                // A literal URL needs no selector lookup. Use the initial
                // binding or previous readback for review only. Dispatch
                // still reobserves, checks continuity and verifies the result.
                if s.op == "navigate" && plan.literal {
                    break (last.clone(), None);
                }
                let mut frame = self.observe(Some(s), end)?;
                ensure!(
                    self.saved.route.is_none() || s.op != "select" || frame == last,
                    "Panel changed before review. Check the setting again."
                );
                ensure!(
                    policy::same_scope(&last, &frame),
                    "Target changed between steps."
                );
                if plan.literal
                    && s.op == "draw_rectangle"
                    && s.rect.is_none()
                    && frame.canvas.is_some()
                {
                    let surface = policy::drawing_surface(&frame)?;
                    s.target.name.clone_from(&surface.name);
                    // Plan review describes the centered, unsaved draft.
                    // Reuse it only on the exact freshly verified arrival.
                    if arrived
                        && self.grant.is_some()
                        && surface.bounds.is_some()
                        && last.canvas.is_some()
                    {
                        ensure!(
                            policy::same_drawing_surface(&last, &frame, self.opts.vision)?,
                            "Drawing surface changed after navigation."
                        );
                        pinned[i] = Some(surface.clone());
                    }
                }
                let c = self.resolve(&mut frame, s)?;
                if candidate.is_some() && !policy::same_panel(&last, &frame) {
                    candidate = None;
                }
                // A missing final switch after a verified panel selection
                // can have a unique local route. Require the new panel to
                // survive two backoff intervals before proposing anything.
                if delay >= Duration::from_millis(80)
                    && s.op == "read"
                    && s.target.role == "switch"
                    && !policy::switch_visible(&frame, s)
                    && let Some(tab) = &candidate
                {
                    repair = Some(tab.clone());
                    break (frame, None);
                }
                if c.as_ref().is_some_and(|c| c.enabled || s.op == "read")
                    || matches!(s.op.as_str(), "navigate" | "scroll")
                    || self.io.now() >= end
                    || (i == 0 && s.op != "wait_for" && s.target.role != "picked")
                {
                    break (frame, c);
                }
                self.io
                    .wait(delay.min(end.saturating_duration_since(self.io.now())))?;
                if self.io.now() >= end {
                    break (frame, c);
                }
                delay = (delay * 2).min(Duration::from_millis(160));
            };
            if c.is_none() && !matches!(s.op.as_str(), "navigate" | "scroll") {
                ensure!(
                    self.saved.calls < 2
                        && self.saved.route != Some(LocalRoute::Child)
                        && (self.saved.calls == 1 || repair.is_some())
                        && !plan.literal
                        && self.saved.ledger.len()
                            > usize::from(self.saved.remaining_goal.is_some()),
                    "No safe match. Choose a visible control."
                );

                self.grant = None;
                self.revision += 1;
                let revised = if let Some(tab) = &repair {
                    self.saved.route = Some(LocalRoute::Child);
                    read_through(tab, s)
                } else {
                    self.proposal(&frame, true)?
                };
                ensure!(
                    revised.steps.len() + self.saved.receipts.len() <= 32,
                    "Plan budget exhausted."
                );
                ensure!(
                    revised.steps.iter().all(|s| self.adapter.supports(s)),
                    "Unsupported repair on this surface."
                );
                for need in plan.outcomes.iter().filter(|o| o.step > i) {
                    let old = &plan.steps[need.step - 1];
                    ensure!(
                        revised.outcomes.iter().any(|new| {
                            let new_step = &revised.steps[new.step - 1];
                            need.kind == new.kind
                                && old.target == new_step.target
                                && old.value == new_step.value
                                && old.op == new_step.op
                        }),
                        "Repair lost a required result."
                    );
                }
                ensure!(
                    !revised
                        .steps
                        .iter()
                        .any(|s| self.saved.ledger.contains(&Attempt::from_step(s, None))),
                    "Repair repeats a completed action."
                );
                plan = revised;
                self.total = self.saved.receipts.len() + plan.steps.len();
                pinned = vec![None; plan.steps.len()];
                pinned[0] = repair;
                revealed_by = None;
                i = 0;
                last = frame;
                self.saved.rebind = Some(Checkpoint::at(&plan, i, &last));
                continue;
            }
            let previous_panel = revealed_by.take();
            if let Some(old) = &pinned[i] {
                ensure!(
                    c.as_ref() == Some(old),
                    "Previously reviewed control changed."
                )
            }
            if let Some(control) = &c
                && control.effect == Effect::Submit
            {
                ensure!(
                    !self.saved.submitted.contains(&control.destination),
                    "Submission already attempted. No repeated submit."
                );
            }
            let risk = self.bind(&frame, &mut plan, i, c.as_ref())?;
            let s = &plan.steps[i];
            ensure!(
                !self.opts.conversation
                    || s.expect.kind != "input_count"
                    || i + 1 == plan.steps.len(),
                "I can't independently verify this press before taking the next step."
            );
            if s.expect.kind == "numeric" {
                ensure!(
                    arithmetic::starts_at(&last, &frame, plan.steps[..i].last()),
                    "The expression changed. I stopped before pressing another key."
                );
            }
            let native = frame.url.is_empty();
            let original = c.clone();
            let satisfied = policy::satisfied(s, c.as_ref())
                || c.as_ref().is_some_and(|v| pointer::satisfied(&frame, s, v));
            if risk == Risk::Inspect || satisfied {
                let c = c.context("No readable state.")?;
                if s.op == "point" {
                    ensure!(
                        self.current_guidance(&frame, s).is_some(),
                        "No current screen location. Ask again in the visible window."
                    );
                }
                if s.op == "read" || (satisfied && s.op == "set_state" && c.role == "switch") {
                    let value =
                        if c.value.is_empty() && matches!(c.role.as_str(), "heading" | "text") {
                            &c.name
                        } else {
                            &c.value
                        };
                    ensure!(
                        safe(value)
                            && (c.role != "switch" || matches!(value.as_str(), "on" | "off")),
                        "No unambiguous state."
                    );
                    self.saved.readouts.push(format!("{} · {}", c.name, value));
                }
                last = frame;
            } else {
                ensure!(frame.continuous, "Continuous target identity unavailable.");
                // A new destination needs review unless it is the exact
                // named link pinned at a verified transition below.
                if pinned[i].is_none()
                    && (c.as_ref().is_some_and(|v| {
                        !v.destination.is_empty()
                            || !previous_panel.as_ref().is_some_and(|panel| {
                                v.parent == panel.id
                                    || (!v.within.is_empty()
                                        && compiler::norm(&v.within) == compiler::norm(&panel.name))
                            })
                    }) || s.rect.is_some()
                        || s.expect.kind == "input_count")
                {
                    self.grant = None;
                }
                if self.grant.is_none() || self.opts.mode == Mode::Action {
                    for (j, future) in plan.steps.iter().enumerate().skip(i + 1) {
                        let previous = if j == i + 1 {
                            c.as_ref()
                        } else {
                            pinned[j - 1].as_ref()
                        };
                        if matches!(plan.steps[j - 1].op.as_str(), "switch_app" | "navigate")
                            || previous.is_some_and(|c| c.effect == Effect::Navigate)
                        {
                            break;
                        }
                        let matches = policy::candidates(&frame, future);
                        if matches.len() == 1 {
                            pinned[j] = matches.into_iter().next();
                        }
                    }
                }
                self.review(&plan, i, &frame, c.as_ref(), risk, false)?;
                last = self.dispatch(self.saved.receipts.len(), s, c, &frame)?;
                if s.op == "navigate"
                    || original
                        .as_ref()
                        .is_some_and(|c| c.effect == Effect::Navigate)
                {
                    pinned.fill(None);
                    if risk == Risk::Sensitive {
                        self.grant = None;
                    } else if self.grant.is_some()
                        && let Some((j, next)) = plan
                            .steps
                            .iter()
                            .enumerate()
                            .skip(i + 1)
                            .find(|(_, s)| !matches!(s.op.as_str(), "read" | "wait_for"))
                    {
                        pinned[j] = self
                            .reviewed_links
                            .get(&j)
                            .and_then(|reviewed| policy::arrival_link(&last, next, reviewed));
                    }
                }
                if !native && s.op == "draw_rectangle" {
                    let surface = if last.canvas.as_ref().is_some_and(|v| v.pixels.is_some()) {
                        "bitmap"
                    } else {
                        "SVG"
                    };
                    self.saved.readouts.push(format!(
                        "Verified square · In-tab {surface} draft only · not saved"
                    ));
                }
                // Only the reviewed and verified parent transition can
                // explain a new control in the next panel. An unrelated
                // press, redraw or value change never supplies this proof.
                if let Some(panel) = &original
                    && panel.effect == Effect::Select
                    && panel.selected == Some(false)
                    && last
                        .controls
                        .iter()
                        .any(|v| v.id == panel.id && v.selected == Some(true))
                {
                    revealed_by = Some(panel.clone());
                    if !plan.literal
                        && self.saved.calls < 2
                        && self.saved.route != Some(LocalRoute::Child)
                    {
                        child = policy::child_tab(&frame, &last, panel);
                    }
                }
                if s.op == "switch_app" {
                    self.grant = None;
                    self.saved.disclosure = None;
                    self.saved.required.clear();
                    self.opts.vision = false;
                    self.opts.image = false;
                    pinned.fill(None);
                }
                // A repeated literal press may advance its own reviewed counter.
                for pending in pinned.iter_mut().skip(i + 1).flatten() {
                    if let Some(next) = last.controls.iter().find(|v| v.id == pending.id)
                        && s.expect.kind == "counter_delta"
                        && policy::matches(pending, &s.target)
                    {
                        pending.counter = next.counter;
                    }
                }
            }
            if let Some(original) = original {
                if original.effect == Effect::Submit {
                    self.saved.submitted.insert(original.destination.clone());
                    if original.role == "submission" {
                        self.saved
                            .readouts
                            .push(format!("Confirmed {}", original.destination));
                    }
                } else if matches!(s.op.as_str(), "set_state" | "set_text")
                    || (s.expect.kind == "selected"
                        && plan.outcomes.iter().any(|o| o.step == i + 1)
                        && (!plan.literal || matches!(s.op.as_str(), "select" | "select_tool")))
                {
                    if original.role == "draft" {
                        let field = last
                            .controls
                            .iter()
                            .find(|v| v.id == original.id)
                            .context("Draft no longer available.")?;
                        self.saved.readouts.push(format!(
                            "Local browser draft only · {} · {}",
                            field.name, field.value
                        ));
                    }
                    self.saved.required.push((s.clone(), original));
                }
            }
            self.saved.rebind = Some(Checkpoint::at(&plan, i + 1, &last));
            self.record(
                if satisfied {
                    "satisfied"
                } else if s.expect.kind == "input_count" {
                    "sent"
                } else {
                    "verified"
                },
                (native && !self.opts.buttons && !satisfied && risk != Risk::Inspect).then_some(s),
            )?;
            i += 1;
        }
        self.verify_required(&last)?;
        ensure!(
            self.saved.receipts.len() == self.total,
            "Missing step receipt."
        );
        self.check()?;
        let sent = self.saved.receipts.iter().any(|v| v["outcome"] == "sent");
        let text = if sent {
            "Sent to app".to_owned()
        } else if self.saved.readouts.is_empty() {
            match self.saved.receipts.len() {
                1 => "Verified 1 step.".to_owned(),
                n => format!("Verified {n} steps."),
            }
        } else {
            self.saved.readouts.join("\n")
        };
        let mut event = json!({"event":"result","session":self.id,"revision":self.revision,"total":self.total,"text":text,"outcome":if sent{"sent"}else{"verified"},"receipts":self.saved.receipts});
        if !sent
            && let Some(step) = plan.steps.last()
            && step.expect.kind == "numeric"
        {
            let value = step
                .value
                .as_deref()
                .context("Missing calculated result.")?
                .parse::<i64>()?;
            event["text"] = json!(format!("Result is {value}."));
        } else if !sent
            && let [step] = plan.steps.as_slice()
            && let Some(reply) = pointer::feedback(step)
        {
            event["text"] = json!(reply);
        } else if !sent && plan.steps.len() == 1 && plan.steps[0].expect.kind == "editor_opened" {
            event["text"] = json!("An empty editor is focused.");
        } else if !sent && plan.steps.len() == 1 && plan.steps[0].expect.kind == "scrolled" {
            event["text"] = json!(format!(
                "Scrolled {}.",
                plan.steps[0].value.as_deref().unwrap_or("")
            ));
        } else if !sent && plan.steps.len() == 1 && plan.steps[0].expect.kind == "cleared" {
            event["text"] = json!("Value cleared.");
        } else if !sent && plan.steps.len() == 1 && plan.steps[0].expect.kind == "maximized" {
            event["text"] = json!("Window maximized.");
        } else if !sent
            && let Some(step) = plan.steps.last()
            && let Some(guide) = self.current_guidance(&last, step)
        {
            event["guidance"] = guide;
        }
        // A navigation step followed by one verified switch read has
        // one unambiguous answer, just like a standalone inspection.
        let inspection = match plan.steps.as_slice() {
            [read] => Some(read),
            [open, read] if open.op == "activate" && open.expect.kind == "appeared" => Some(read),
            _ => None,
        };
        if !sent
            && let Some(step) = inspection
            && step.op == "read"
            && let [control] = policy::candidates(&last, step).as_slice()
            && control.role == "switch"
            && matches!(control.value.as_str(), "on" | "off")
            && self.saved.readouts.len() == 1
        {
            event["switch_state"] = json!(control.value);
        }
        if plan.steps.last().is_some_and(|s| s.op == "point") {
            let label = event["guidance"]["label"]
                .as_str()
                .context("No current screen location. Ask again in the visible window.")?;
            event["text"] = json!(format!("Found {label}."));
        }
        Ok(event)
    }
}

fn read_through(tab: &Control, read: &Step) -> Plan {
    let select = Step {
        op: "select".into(),
        target: Selector {
            role: "tab".into(),
            name: tab.name.clone(),
            within: Some(tab.within.clone()),
        },
        expect: Expect {
            kind: "selected".into(),
            target: None,
        },
        value: None,
        rect: None,
    };
    Plan {
        steps: vec![select, read.clone()],
        outcomes: vec![compiler::Outcome {
            step: 2,
            kind: "report_state".into(),
        }],
        literal: false,
        independent_presses: false,
        clarify: false,
    }
}

#[cfg(test)]
#[path = "navigation.rs"]
mod navigation;
