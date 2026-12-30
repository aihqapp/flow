//! A planner can get one synthetic layout of the controls disclosed by the
//! shared compiler. No screen pixels or local-vision evidence leave the device.
use super::*;

impl Planned {
    pub(super) fn masked_layout(
        &mut self,
        frame: &Frame,
        context: &Value,
        deadline: Instant,
    ) -> Result<Option<String>> {
        if self.buttons
            || self.layout_requested
            || !self.layout_complete
            || self.latest.as_ref() != Some(frame)
            || !frame.continuous
            || frame.canvas.is_some()
            || self.visual_handle.is_some()
            || frame.controls.iter().any(|c| c.visual)
            || self.offered.is_some()
            || self.transition.is_some()
            || context["repair"] != false
        {
            return Ok(None);
        }
        let Some(items) = context["controls"].as_array().filter(|v| v.len() <= 120) else {
            return Ok(None);
        };
        let mut ids = Vec::new();
        for item in items {
            let mut matches = frame.controls.iter().filter(|c| {
                matches!(c.role.as_str(), "button" | "switch" | "tab" | "tool")
                    && c.enabled
                    && c.bounds.is_some()
                    && !c.name.is_empty()
                    && item["name"] == c.name
                    && item["role"] == c.role
                    && item["enabled"] == c.enabled
            });
            if let Some(c) = matches.next()
                && matches.next().is_none()
                && !ids.contains(&&c.id)
            {
                ids.push(&c.id);
            }
        }
        if ids.is_empty() {
            return Ok(None);
        }
        self.layout_requested = true;
        let response=self.controller.request_until(json!({
            "cmd":"planner_image","pid":self.pid,"window_id":self.window,"generation":frame.generation,
            "observation":self.observation,"ids":ids,"deadline_ns":monotonic_deadline(deadline)?,
        }),deadline)?;
        if response["status"] == "withheld" {
            return Ok(None);
        }
        let window = &self.anchor.as_ref().context("No pinned window.")?.window;
        let png = response["png"].as_str().context("Missing layout image.")?;
        ensure!(
            response["status"] == "masked"
                && response["width"] == window.bounds.width.ceil() as u64
                && response["height"] == window.bounds.height.ceil() as u64
                && png.starts_with("iVBORw0KGgo")
                && png.len() <= 16 * 1024 * 1024
                && Instant::now() < deadline,
            "Invalid or expired layout image."
        );
        Ok(Some(png.to_owned()))
    }
}
