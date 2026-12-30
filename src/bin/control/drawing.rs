//! Only a full, editable AX layout with an independently linked selected
//! rectangle tool can authorize a gesture. A generic image or drawing view
//! provides no evidence that a drag would create a rectangle.
use super::{Result, Snapshot, capture};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

impl Snapshot {
    pub(super) fn drawing(&self, index: usize) -> Result<Value> {
        let area = &self.elements[index];
        let node = &self.nodes[index];
        if node.role != "AXLayoutArea"
            || !node.enabled
            || !area.flag("AXIsEditable")
            || self.root.outline_text("AXDocument")?.is_empty()
            || self
                .nodes
                .iter()
                .filter(|n| n.role == "AXLayoutArea")
                .count()
                != 1
        {
            return Err("unverified_canvas");
        }
        let bounds = node.bounds.ok_or("no_canvas_bounds")?;
        let rect = [bounds.x, bounds.y, bounds.width, bounds.height];
        if rect
            .iter()
            .any(|v| v.fract() != 0. || !v.is_finite() || v.abs() > 1_000_000.)
            || !(82.0..=4096.).contains(&bounds.width)
            || !(82.0..=4096.).contains(&bounds.height)
        {
            return Err("unsupported_canvas");
        }
        let [x, y, w, h] = rect;
        let [ox, oy] = area.layout_point([x, y])?;
        for [dx, dy] in [[w, 0.], [0., h], [w, h], [w / 2., h / 2.]] {
            let [a, b] = area.layout_point([x + dx, y + dy])?;
            if (a - ox - dx).abs() > 0.01 || (b - oy - dy).abs() > 0.01 {
                return Err("unknown_transform");
            }
        }
        let linked = area.elements("AXLinkedUIElements", 2)?;
        let [tool] = linked.as_slice() else {
            return Err("missing_tool");
        };
        let i = self
            .elements
            .iter()
            .position(|e| e == tool)
            .ok_or("missing_tool")?;
        let group = self.parents[i].ok_or("missing_toolbar")?;
        if self.nodes[i].role != "AXRadioButton"
            || self.nodes[group].role != "AXToolbar"
            || !self.nodes[i].enabled
            || !self.nodes[i].name.eq_ignore_ascii_case("rectangle")
            || tool.numeric_state("AXValue")? != Some(1)
        {
            return Err("unverified_tool");
        }
        let mut objects = Vec::new();
        let children = area.inventory()?;
        let sparse = children.is_none();
        if sparse {
            self.window.uncovered(bounds)?;
            self.fixed_extent(index)?;
            if ox != 0. || oy != 0. {
                return Err("scrolled_canvas");
            }
        } else {
            self.routed_region(index)?;
        }
        for object in children.unwrap_or_default() {
            let i = self
                .elements
                .iter()
                .position(|e| e == &object)
                .ok_or("untracked_shape")?;
            if self.parents[i] != Some(index)
                || self.nodes[i].role != "AXLayoutItem"
                || !object
                    .text("AXRoleDescription")
                    .eq_ignore_ascii_case("rectangle")
                || !object.elements("AXChildren", 1)?.is_empty()
            {
                return Err("unknown_shape");
            }
            let shape = self.nodes[i].bounds.ok_or("missing_geometry")?;
            if !bounds.contains(shape) {
                return Err("offscreen_object");
            }
            objects.push([shape.x, shape.y, shape.width, shape.height].map(|v| v.round() as i32));
        }
        if self.parents.iter().filter(|p| **p == Some(index)).count() != objects.len() {
            return Err("incomplete_inventory");
        }
        Ok(
            json!({"bounds":rect.map(|v|v as i32),"transform":format!("{ox}/{oy}/1"),
            "tool":"rectangle","complete":!sparse,"sparse":sparse,"objects":objects}),
        )
    }
}

impl Snapshot {
    // No scroll bars is ambiguous (auto-hidden, unsupported or infinite).
    // Require explicit zero range on both axes of the single content view.
    fn fixed_extent(&self, index: usize) -> Result<()> {
        let area = &self.elements[index];
        let parent = self.parents[index].ok_or("missing_scroll_area")?;
        let owner = &self.elements[parent];
        let bounds = area.bounds().ok_or("no_extent")?;
        if self.nodes[parent].role != "AXScrollArea"
            || self.parents[parent] != Some(0)
            || owner.elements("AXContents", 2)?.as_slice() != std::slice::from_ref(area)
            || !owner.bounds().is_some_and(|r| r.contains(bounds))
            || self.nodes[index].bounds != Some(bounds)
            || area.flag("AXHidden")
            || owner.flag("AXHidden")
            || !area.empty_selection()?
            || self.nodes.iter().any(|n| n.role == "AXLayoutItem")
        {
            return Err("unknown_extent");
        }
        let mut seen = None;
        for (key, orientation) in [
            ("AXHorizontalScrollBar", "AXHorizontalOrientation"),
            ("AXVerticalScrollBar", "AXVerticalOrientation"),
        ] {
            let bar = owner.element(key).ok_or("missing_axis")?;
            if seen.as_ref() == Some(&bar)
                || bar.identity()?.0 != "AXScrollBar"
                || bar.text("AXOrientation") != orientation
                || bar.element("AXParent").as_ref() != Some(owner)
                || !self.elements.contains(&bar)
                || !fixed_axis([
                    bar.integer("AXMinValue")?,
                    bar.integer("AXValue")?,
                    bar.integer("AXMaxValue")?,
                ])
            {
                return Err("unknown_scroll_extent");
            }
            seen = Some(bar);
        }
        Ok(())
    }
}

fn fixed_axis(values: [Option<i64>; 3]) -> bool {
    values == [Some(0); 3]
}

// An initially uniform opaque canvas has an exact, lossless four-byte
// representation. Raw pixels stay in the ScreenCaptureKit callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sample {
    color: [u8; 4],
    scale: usize,
    square: bool,
}

pub(super) fn sample(
    bytes: &[u8],
    stride: usize,
    [w, h]: [usize; 2],
    [width, height]: [usize; 2],
    previous: Option<Sample>,
    sent: bool,
    deadline: Instant,
) -> Result<Sample> {
    if !(82..=4096).contains(&width)
        || !(82..=4096).contains(&height)
        || w > 8192
        || h > 8192
        || stride < w * 4
        || bytes.len() > 64 * 1024 * 1024
        || stride.checked_mul(h) != Some(bytes.len())
        || sent && previous.is_none()
    {
        return Err("incomplete_canvas");
    }
    let scale = w / width;
    if !matches!(scale, 1 | 2)
        || w != width * scale
        || h != height * scale
        || previous.is_some_and(|p| p.scale != scale)
    {
        return Err("changed_scale");
    }
    let color = previous.map_or_else(|| [bytes[0], bytes[1], bytes[2], bytes[3]], |v| v.color);
    let (ox, oy) = ((width - 80) / 2, (height - 80) / 2);
    let mut changed = 0;
    for (y, row) in bytes.chunks_exact(stride).enumerate() {
        if Instant::now() >= deadline {
            return Err("expired_canvas");
        }
        for (x, pixel) in row[..w * 4].as_chunks::<4>().0.iter().enumerate() {
            if pixel[3] != 255 {
                return Err("transparent_canvas");
            }
            if *pixel == color {
                continue;
            }
            let (u, v) = (x / scale, y / scale);
            let edge = ((u == ox || u == ox + 80) && (oy..=oy + 80).contains(&v))
                || ((v == oy || v == oy + 80) && (ox..=ox + 80).contains(&u));
            if !sent || !edge || !(0..3).any(|j| pixel[j].abs_diff(color[j]) >= 32) {
                return Err("unexplained_pixels");
            }
            changed += 1;
        }
    }
    // A partial contour is not proof. The session can observe again as
    // drawing settles, but must never dispatch again.
    Ok(Sample {
        color,
        scale,
        square: changed == 320 * scale * scale,
    })
}

pub(super) struct Proof {
    key: (String, u64, Value),
    owner: super::ax::Element,
    tool: super::ax::Element,
    baseline: Sample,
    pub(super) acquired: Instant,
    pub(super) sent: bool,
}

pub(super) fn inspect(
    state: &Snapshot,
    index: usize,
    drawing: &Value,
    key: (String, u64),
    previous: Option<Proof>,
    deadline: Instant,
) -> Result<(Proof, Value)> {
    let key = (key.0, key.1, drawing.clone());
    let owner = state.elements[state.parents[index].ok_or("missing_scroll_area")?].clone();
    let tool = state.elements[index]
        .elements("AXLinkedUIElements", 1)?
        .pop()
        .ok_or("missing_tool")?;
    if previous
        .as_ref()
        .is_some_and(|p| p.key != key || p.owner != owner || p.tool != tool)
        || state.unsafe_to_capture()
        || Instant::now() >= deadline
    {
        return Err("surface_changed");
    }
    let sent = previous.as_ref().is_some_and(|p| p.sent);
    let area = state.nodes[index].bounds.ok_or("no_extent")?;
    let acquired = Instant::now();
    let current = capture::canvas(
        &state.window,
        area,
        deadline,
        previous.map(|p| p.baseline),
        sent,
    )?;
    let current_state = Snapshot::read(state.window.pid, Some(state.window.window_id), 512)?;
    if !capture::allowed()
        || current_state.unsafe_to_capture()
        || current_state.window != state.window
        || current_state.elements != state.elements
        || current_state.parents != state.parents
        || current_state.nodes != state.nodes
        || &current_state.drawing(index)? != drawing
        || Instant::now() >= deadline
    {
        return Err("changed_canvas");
    }
    let mut result = drawing.clone();
    result["complete"] = json!(true);
    result["visual"] = json!(true);
    result["transform"] = json!(format!(
        "{}/{}",
        drawing["transform"].as_str().ok_or("no_transform")?,
        current.scale
    ));
    // Return only the measured contour. The shared verifier compares
    // this complete inventory to the exact approved geometry.
    if current.square {
        result["objects"] = json!([[
            area.x as i32 + (area.width as i32 - 80) / 2,
            area.y as i32 + (area.height as i32 - 80) / 2,
            80,
            80
        ]]);
    }
    Ok((
        Proof {
            key,
            owner,
            tool,
            baseline: current,
            acquired,
            sent,
        },
        result,
    ))
}

impl Proof {
    pub(super) fn expires(&self) -> Instant {
        self.acquired + Duration::from_millis(100)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a20_a25_sparse_canvas_requires_full_native_pixel_coverage() {
        for scale in [1, 2] {
            let (w, h) = (120 * scale, 100 * scale);
            let stride = w * 4 + 8;
            let blank = vec![255; stride * h];
            let read = |bytes: &[u8], previous, sent| {
                sample(
                    bytes,
                    stride,
                    [w, h],
                    [120, 100],
                    previous,
                    sent,
                    Instant::now() + Duration::from_secs(1),
                )
            };
            let before = read(&blank, None, false).unwrap();
            assert!(!before.square);
            let mut shape = blank.clone();
            for y in 10 * scale..91 * scale {
                for x in 20 * scale..101 * scale {
                    if (21..100).contains(&(x / scale)) && (11..90).contains(&(y / scale)) {
                        continue;
                    }
                    shape[y * stride + 4 * x..y * stride + 4 * x + 3].fill(0);
                }
            }
            assert!(read(&shape, Some(before), true).unwrap().square);
            assert!(read(&shape, None, false).is_err());
            assert!(read(&shape, Some(before), false).is_err());
            let mut open = shape.clone();
            open[10 * scale * stride + 4 * 35 * scale..10 * scale * stride + 4 * 35 * scale + 4]
                .fill(255);
            assert!(!read(&open, Some(before), true).unwrap().square);
            let mut shifted = shape.clone();
            shifted.rotate_right(4 * scale);
            assert!(read(&shifted, Some(before), true).is_err());
            shape[0] -= 1;
            assert!(read(&shape, Some(before), true).is_err());
            assert!(read(&blank[1..], None, false).is_err());
            assert!(
                read(
                    &blank,
                    Some(Sample {
                        scale: 3 - scale,
                        ..before
                    }),
                    true
                )
                .is_err()
            );
            assert!(
                sample(
                    &blank,
                    stride,
                    [w, h],
                    [120, 100],
                    None,
                    false,
                    Instant::now()
                )
                .is_err()
            );
        }
    }

    #[test]
    fn a25_missing_or_scrollable_axis_never_proves_full_extent() {
        assert!(fixed_axis([Some(0); 3]));
        for bad in [None, Some(1), Some(-1)] {
            for i in 0..3 {
                let mut axis = [Some(0); 3];
                axis[i] = bad;
                assert!(!fixed_axis(axis));
            }
        }
    }
}
