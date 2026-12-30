//! Protocol 2. Adapters provide evidence, never permission. Only the executor
//! can issue a permit. It is moved into exactly one adapter call.
use crate::takeover::InputStamp;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, atomic::AtomicBool},
    time::Instant,
};

#[derive(Default, Clone, Debug, PartialEq)]
pub(crate) struct Frame {
    pub scope: String,
    pub generation: u64,
    pub url: String,
    pub scroll: i64,
    pub controls: Vec<Control>,
    pub continuous: bool,
    pub canvas: Option<Canvas>,
    // Fresh native observations. A permit or a dispatch acknowledgement
    // cannot populate these postconditions.
    pub pointer_at: Option<String>,
    pub menu_at: Option<String>,
    pub selection_at: Option<String>,
}
#[derive(Default, Clone, Debug, PartialEq)]
pub(crate) struct Control {
    pub id: String,
    pub parent: String,
    pub within: String,
    /// Normalized: button, tab, tool, switch, group, text,
    /// link, field, option, canvas or heading.
    pub role: String,
    pub name: String,
    pub value: String,
    pub enabled: bool,
    pub selected: Option<bool>,
    pub counter: Option<i64>,
    pub effect: Effect,
    pub destination: String,
    pub visual: bool,
    pub bounds: Option<[i32; 4]>,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    #[default]
    Unknown,
    Read,
    Press,
    Button,
    Editor,
    Maximize,
    Select,
    Navigate,
    Switch,
    Draft,
    Setting,
    Submit,
    Delete,
    Draw,
    Scroll,
    Slider,
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Canvas {
    /// An independently attested raster editor. Pixels alone never set this.
    pub bitmap: bool,
    pub bounds: [i32; 4],
    pub transform: String,
    pub tool: String,
    pub complete: bool,
    pub objects: Vec<[i32; 4]>,
    pub pixels: Option<Vec<u8>>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Selector {
    pub role: String,
    pub name: String,
    #[serde(default)]
    pub within: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Expect {
    pub kind: String,
    #[serde(default)]
    pub target: Option<Selector>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Step {
    pub op: String,
    pub target: Selector,
    pub expect: Expect,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub rect: Option<[i32; 4]>,
}
pub(crate) struct Permit {
    pub session: String,
    pub revision: u64,
    pub ordinal: usize,
    pub scope: String,
    pub generation: u64,
    pub deadline: Instant,
    pub hardware: InputStamp,
    pub interrupt: Arc<AtomicBool>,
    pub step: Step,
    pub control: Option<Control>,
    #[cfg(test)]
    pub fixture: bool,
    _private: (),
}
impl Permit {
    pub fn check(&self) -> Result<()> {
        anyhow::ensure!(
            Instant::now() < self.deadline
                && !self.interrupt.load(std::sync::atomic::Ordering::Acquire)
                && !crate::interrupted(),
            "Task interrupted or expired."
        );
        #[cfg(test)]
        if self.fixture {
            return Ok(());
        }
        self.hardware.check().map_err(anyhow::Error::msg)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Receipt {
    Rejected,
    Acknowledged,
    PossiblySent,
}
pub(crate) trait Adapter {
    /// Only the native adapter can attest that this exact observation is
    /// still bound to a desktop window. Browser coordinates are viewport-local.
    fn guidance_window(&self, _frame: &Frame) -> Option<&super::native::Window> {
        None
    }
    /// The last locally verified application activation, bound to the
    /// process ID and kernel start time. An input receipt cannot supply it.
    fn application_process(&self) -> Option<(u32, u64)> {
        None
    }
    /// Permit a cold, synthetic recognizer initialization when the previous
    /// observation exposed an unnamed control. No target pixels or input.
    fn prepare_lookup(&mut self, _step: &Step, _deadline: Instant) -> Result<()> {
        Ok(())
    }
    fn planner_image(
        &mut self,
        _frame: &Frame,
        _controls: &serde_json::Value,
        _deadline: Instant,
    ) -> Result<Option<String>> {
        Ok(None)
    }
    fn focus_change(&self) -> Option<(&super::native::Window, &super::native::Window)> {
        None
    }
    fn supports(&self, step: &Step) -> bool;
    fn observe(
        &mut self,
        step: Option<&Step>,
        local_vision: bool,
        deadline: Instant,
    ) -> Result<Frame>;
    /// Require a live permit at the input boundary. For visual operations
    /// enforce a maximum age of 100 ms from acquisition of the final frame,
    /// separately from the session's 150 ms total lookup budget.
    fn dispatch(&mut self, permit: Permit) -> Result<Receipt>;
}
#[cfg(test)]
impl Permit {
    pub fn fixture(frame: &Frame, step: Step, control: Option<Control>) -> Self {
        Self {
            session: "isolated".into(),
            revision: 1,
            ordinal: 1,
            scope: frame.scope.clone(),
            generation: frame.generation,
            deadline: Instant::now() + std::time::Duration::from_secs(3),
            hardware: InputStamp::now(),
            interrupt: Arc::new(AtomicBool::new(false)),
            step,
            control,
            fixture: true,
            _private: (),
        }
    }
}
mod apps;
mod arithmetic;
mod compiler;
mod display;
mod guidance;
mod pointer;
mod policy;
pub(crate) use policy::critical;
mod session;
mod wire;
pub(crate) use wire::run;
#[cfg(test)]
mod acceptance;
