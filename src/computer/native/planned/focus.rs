//! A switch has two observed scopes. The controller owns both AX roots and
//! monitors both across review. The app name cannot substitute for a binding.
use super::*;

pub(super) struct Switch {
    handle: u64,
    source: Window,
    destination: Window,
    generation: u64,
    selected: bool,
}

pub(super) fn scope(w: &Window) -> String {
    format!(
        "{} · {} · PID {} · launch {}.{:06} · window {}",
        w.app_name,
        w.bundle_id,
        w.pid,
        w.launched / 1_000_000,
        w.launched % 1_000_000,
        w.window_id
    )
}

impl Switch {
    pub(super) fn offered(
        source: &Window,
        name: &str,
        generation: u64,
        offer: &Value,
    ) -> Result<Self> {
        let to = Window::deserialize(&offer["window"])
            .ok()
            .context("No unique destination window.")?;
        let next = generation.checked_add(1).context("Switch expired.")?;
        let handle = offer["handle"]
            .as_u64()
            .filter(|n| *n > 0)
            .context("No switch identity.")?;
        let selected = offer["selected"].as_bool().context("No focus state.")?;
        ensure!(
            offer["continuous"] == true
                && offer["generation"] == next
                && (1..=i32::MAX as u32).contains(&to.pid)
                && to.window_id > 0
                && to.launched > 0
                && !to.bundle_id.is_empty()
                && to.bundle_id != "app.aihq.flow.voice"
                && !to.app_name.is_empty()
                && normalized(&to.app_name) == normalized(name)
                && !crate::privacy::blocked(&to.app_name, &to.bundle_id, &to.title)
                && !scope(&to).chars().any(char::is_control)
                && (if source.pid == to.pid {
                    source == &to && selected
                } else {
                    !selected
                }),
            "The destination is protected, ambiguous or changed."
        );
        Ok(Self {
            handle,
            source: source.clone(),
            destination: to,
            generation: next,
            selected,
        })
    }

    pub(super) fn control(&self) -> Control {
        Control {
            id: format!("switch-{}", self.handle),
            parent: "workspace".into(),
            role: "app".into(),
            name: self.destination.app_name.clone(),
            effect: Effect::Switch,
            enabled: true,
            selected: Some(self.selected),
            destination: scope(&self.destination),
            ..Control::default()
        }
    }

    pub(super) fn verify(
        self,
        anchor: &Anchor,
        frame: &Frame,
        answer: &Value,
    ) -> Result<(Window, Window)> {
        ensure!(
            anchor.window == self.destination
                && frame.continuous
                && frame.generation == self.generation
                && answer["frontmost"] == true,
            "Reviewed destination did not take focus."
        );
        Ok((self.source, self.destination))
    }
}

impl Planned {
    pub fn allow_switch(mut self, allow: bool) -> Self {
        self.switches = allow && !self.buttons;
        self
    }

    pub(super) fn activate(&mut self, permit: &Permit, control: &Control) -> Result<Receipt> {
        let Some(switch) = self.offered.take() else {
            return Ok(Receipt::Rejected);
        };
        if !self.switches
            || switch.selected
            || switch.control() != *control
            || permit.step.target.role != "app"
            || normalized(&permit.step.target.name) != normalized(&control.name)
            || permit.step.target.within.is_some()
            || permit.step.op != "switch_app"
            || permit.step.expect.kind != "window"
            || permit.step.expect.target.is_some()
            || permit.step.value.is_some()
            || permit.step.rect.is_some()
            || permit.check().is_err()
        {
            return Ok(Receipt::Rejected);
        }
        let request = json!({"cmd":"act","pid":self.pid,"observation":self.observation,"window_id":self.window,
            "generation":permit.generation,"identity":control.id,"session":permit.session,
            "revision":permit.revision,"ordinal":permit.ordinal,"input":permit.hardware,
            "action":{"kind":"switch_app","handle":switch.handle}});
        self.focus = None;
        match self.controller.request_until(request, permit.deadline) {
            Ok(reply) if reply["dispatched"] == true => {
                self.pid = switch.destination.pid;
                self.window = Some(switch.destination.window_id.into());
                self.transition = Some(switch);
                self.anchor = None;
                self.editor_write = None;
                self.counters.clear();
                self.references.clear();
                Ok(Receipt::Acknowledged)
            }
            Ok(reply) if reply["rejected_before_input"] == true => Ok(Receipt::Rejected),
            _ => Ok(Receipt::PossiblySent),
        }
    }
}
