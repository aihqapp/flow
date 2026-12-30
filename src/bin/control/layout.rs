//! A fully opaque, synthetic layout for one planner request. The renderer
//! accepts geometry and already disclosed AX names only. It never sees a
//! screenshot, node values, text buffers, local Vision data, or a window title.
use super::{
    Bounds, Node, Result, Snapshot, capture,
    cf::{Object, Raw},
};
use serde_json::{Value, json};
use std::{
    ptr::{null, null_mut},
    time::Instant,
};

/// Permit only known, completely inspected controls. An unknown leaf, empty
/// group, editor, image, embedded view or sparse canvas disables the layout.
pub(super) fn complete(nodes: &[Node], parents: &[Option<usize>]) -> bool {
    if nodes.len() < 2
        || nodes.len() > 512
        || nodes.len() != parents.len()
        || nodes[0].role != "AXWindow"
    {
        return false;
    }
    let mut has_child = [false; 512];
    for &parent in parents.iter().flatten() {
        if parent >= nodes.len() {
            return false;
        }
        has_child[parent] = true;
    }
    nodes.iter().enumerate().all(|(i, n)| {
        !n.secure
            && !n.incomplete_text
            && match n.role.as_str() {
                "AXWindow" => i == 0 && has_child[i],
                "AXGroup" | "AXToolbar" | "AXTabGroup" | "AXRadioGroup" | "AXIncrementor"
                | "AXScrollBar" => has_child[i],
                "AXStaticText" | "AXHeading" => true,
                "AXButton" | "AXCheckBox" | "AXSwitch" | "AXRadioButton" => {
                    !n.name.trim().is_empty() && n.bounds.is_some()
                }
                _ => false,
            }
    })
}

struct Tile<'a> {
    index: usize,
    name: &'a str,
    bounds: Bounds,
}

fn select<'a>(
    window: Bounds,
    nodes: &'a [Node],
    ids: &[String],
    requested: &Value,
) -> Option<Vec<Tile<'a>>> {
    let list = requested.as_array()?;
    if !(1..=120).contains(&list.len()) {
        return None;
    }
    let mut tiles: Vec<Tile<'a>> = Vec::with_capacity(list.len());
    for id in list {
        let index = ids.iter().position(|s| id == s)?;
        let node = nodes.get(index)?;
        let bounds = node.bounds?;
        if !matches!(
            node.role.as_str(),
            "AXButton" | "AXCheckBox" | "AXSwitch" | "AXRadioButton"
        ) || !node.enabled
            || node.secure
            || !window.contains(bounds)
            || node.name.trim().is_empty()
            || node.name.len() > 256
            || node.name.chars().any(char::is_control)
            || crate::privacy::blocked("Control", "", &node.name)
            || tiles.iter().any(|t| t.index == index)
        {
            return None;
        }
        tiles.push(Tile {
            index,
            bounds,
            name: &node.name,
        });
    }
    Some(tiles)
}

pub(super) fn image(
    state: &Snapshot,
    ids: &[String],
    request: &Value,
    deadline: Instant,
) -> Result<Value> {
    let withheld = json!({"status":"withheld"});
    let bounds = state.window.bounds;
    if state.unsafe_to_capture()
        || !complete(&state.nodes, &state.parents)
        || !capture::allowed()
        || state.window.uncovered(bounds).is_err()
    {
        return Ok(withheld);
    }
    let Some(tiles) = select(bounds, &state.nodes, ids, &request["ids"]) else {
        return Ok(withheld);
    };
    if tiles
        .iter()
        .any(|t| state.elements[t.index].flag("AXHidden"))
        || Instant::now() >= deadline
    {
        return Ok(withheld);
    }
    let Ok(mut result) = render(bounds, &tiles) else {
        return Ok(withheld);
    };
    // Drop even a synthetic image if the inspected tree changed, including
    // any elements which were omitted from the planner's observation.
    let live = Snapshot::read(state.window.pid, Some(state.window.window_id), 512)?;
    if state.window != live.window
        || state.nodes != live.nodes
        || state.elements != live.elements
        || state.parents != live.parents
        || live.unsafe_to_capture()
    {
        return Err("target_changed");
    }
    if !capture::allowed() || live.window.uncovered(bounds).is_err() || Instant::now() >= deadline {
        return Ok(withheld);
    }
    result["status"] = json!("masked");
    Ok(result)
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGColorSpaceCreateDeviceRGB() -> Raw;
    fn CGBitmapContextCreate(
        data: *mut std::ffi::c_void,
        width: usize,
        height: usize,
        bits: usize,
        stride: usize,
        space: Raw,
        format: u32,
    ) -> Raw;
    fn CGBitmapContextCreateImage(context: Raw) -> Raw;
    fn CGContextSetRGBFillColor(context: Raw, r: f64, g: f64, b: f64, a: f64);
    fn CGContextFillRect(context: Raw, bounds: Bounds);
    fn CGContextSaveGState(context: Raw);
    fn CGContextRestoreGState(context: Raw);
    fn CGContextClipToRect(context: Raw, bounds: Bounds);
    fn CGContextSetTextPosition(context: Raw, x: f64, y: f64);
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFAttributedStringCreate(alloc: Raw, text: Raw, attributes: Raw) -> Raw;
}
#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTLineCreateWithAttributedString(string: Raw) -> Raw;
    fn CTLineDraw(line: Raw, context: Raw);
}

fn render(window: Bounds, tiles: &[Tile<'_>]) -> Result<Value> {
    let width = window.width.ceil() as usize;
    let height = window.height.ceil() as usize;
    if width == 0 || height == 0 || width.saturating_mul(height) > 16_777_216 {
        return Err("invalid_layout_dimensions");
    }
    // SAFETY: All Create results are retained by Object. The context owns its
    // entire 8-bpc RGBA backing store. Bounds has CGRect layout on 64-bit macOS.
    unsafe {
        let rgb = Object::own(CGColorSpaceCreateDeviceRGB()).ok_or("no_rgb")?;
        let context = Object::own(CGBitmapContextCreate(
            null_mut(),
            width,
            height,
            8,
            width * 4,
            rgb.raw(),
            1,
        ))
        .ok_or("no_context")?;
        let cg = context.raw();
        CGContextSetRGBFillColor(cg, 0.90, 0.92, 0.95, 1.);
        CGContextFillRect(
            cg,
            Bounds {
                x: 0.,
                y: 0.,
                width: width as f64,
                height: height as f64,
            },
        );
        for tile in tiles {
            let b = tile.bounds;
            let rect = Bounds {
                x: b.x - window.x,
                y: height as f64 - (b.y - window.y) - b.height,
                ..b
            };
            CGContextSaveGState(cg);
            CGContextClipToRect(cg, rect);
            CGContextSetRGBFillColor(cg, 1., 1., 1., 1.);
            CGContextFillRect(cg, rect);
            let name = Object::string(tile.name);
            let text = Object::own(CFAttributedStringCreate(null(), name.raw(), null()))
                .ok_or("invalid_text")?;
            let line =
                Object::own(CTLineCreateWithAttributedString(text.raw())).ok_or("invalid_text")?;
            CGContextSetRGBFillColor(cg, 0., 0., 0., 1.);
            CGContextSetTextPosition(cg, rect.x + 2., rect.y + rect.height * 0.5 - 4.);
            CTLineDraw(line.raw(), cg);
            CGContextRestoreGState(cg);
        }
        let image = Object::own(CGBitmapContextCreateImage(cg)).ok_or("image_failed")?;
        capture::png(image.raw(), width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(role: &str, name: &str, x: f64) -> Node {
        Node {
            role: role.into(),
            subrole: String::new(),
            name: name.into(),
            enabled: true,
            bounds: Some(Bounds {
                x,
                y: 42.,
                width: 102.,
                height: 28.,
            }),
            secure: false,
            incomplete_text: false,
            reference: String::new(),
            identifier: String::new(),
            value: "never share".into(),
            focused: false,
            hidden: false,
        }
    }

    #[test]
    fn a11_unrelated_labels_titles_and_values_do_not_change_any_png_byte() {
        let bounds = Bounds {
            x: -32.,
            y: 18.,
            width: 320.,
            height: 240.,
        };
        let mut nodes = vec![
            node("AXWindow", "Title", 0.),
            node("AXButton", "Blue", 0.),
            node("AXButton", "Omitted", 112.),
        ];
        let ids = vec!["w".into(), "a".into(), "b".into()];
        let masked = |nodes: &[Node]| {
            let tiles = select(bounds, nodes, &ids, &json!(["a"])).unwrap();
            render(bounds, &tiles).unwrap()
        };
        let before = masked(&nodes);
        nodes[0].name = "Distinct title".into();
        nodes[1].value = "Private selection".into();
        nodes[2].name = "Unrelated control".into();
        assert!(masked(&nodes) == before);
        nodes[1].name = "Green".into();
        assert!(masked(&nodes) != before);
    }

    #[test]
    fn a06_a16_render_only_the_admitted_labels_or_withhold() {
        let bounds = Bounds {
            x: -32.,
            y: 18.,
            width: 320.,
            height: 240.,
        };
        let mut nodes = vec![
            node("AXWindow", "Window title", 0.),
            node("AXButton", "Blue", 0.),
            node("AXStaticText", "Private note", 122.),
            node("AXCheckBox", "Private control", 24.),
        ];
        let parents = vec![None, Some(0), Some(0), Some(0)];
        let ids = vec!["w".into(), "a".into(), "b".into(), "c".into()];
        assert!(complete(&nodes, &parents));
        let tiles = select(bounds, &nodes, &ids, &json!(["a"])).unwrap();
        assert_eq!(tiles.len(), 1);
        assert_eq!(tiles[0].name, "Blue");
        let image = render(bounds, &tiles).unwrap();
        assert_eq!(image["width"], 320);
        assert_eq!(image["height"], 240);
        assert!(image["png"].as_str().unwrap().starts_with("iVBORw0KGgo"));
        for ids_in in [
            json!([]),
            json!(["w"]),
            json!(["b"]),
            json!(["a", "a"]),
            json!(["z"]),
        ] {
            assert!(select(bounds, &nodes, &ids, &ids_in).is_none());
        }
        for role in [
            "AXWebArea",
            "AXLayoutArea",
            "AXTextField",
            "AXImage",
            "AXUnknown",
            "AXGroup",
        ] {
            nodes[3].role = role.into();
            assert!(!complete(&nodes, &parents), "{role}");
        }
        nodes[3] = node("AXButton", "", 24.);
        assert!(!complete(&nodes, &parents));
        nodes[3] = node("AXButton", "Hidden", 24.);
        nodes[3].secure = true;
        assert!(!complete(&nodes, &parents));
        nodes[3] = node("AXButton", "Covered", 300.);
        assert!(select(bounds, &nodes, &ids, &json!(["c"])).is_none());
    }
}
