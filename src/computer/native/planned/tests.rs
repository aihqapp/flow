use super::*;
use crate::computer::plan::{Expect, Selector};
use std::{fs, time::Duration};

fn snapshot() -> Value {
    let bounds = json!({"x":20,"y":10,"width":320,"height":240});
    json!({
        "front_window":{"pid":64,"app_name":"Fixture","title":"Example","bundle_id":"fixture","launched":4,
                      "window_id":19,"bounds":bounds},
        "generation":1,"truncated":false,"continuous":true,"layout_complete":true,"outline":[
            {"ref":"c1","identity":"a1","name":"Example","role":"AXWindow","subrole":"AXStandardWindow","bounds":bounds},
            {"ref":"c2","identity":"a2","parent":"a3","name":"Blue","role":"AXButton","subrole":"AXIncrementArrow","actions":["AXPress"],"operation":"press_increment_arrow","enabled":true,"bounds":bounds,"counter":"a3"},
            {"ref":"c3","identity":"a3","parent":"a1","name":"","role":"AXIncrementor","state":0,"enabled":true,"bounds":bounds},
            {"ref":"c4","identity":"a4","parent":"a1","name":"Visible","role":"AXCheckBox","actions":["AXPress"],"enabled":true,"bounds":bounds,"state":0},
        ]
    })
}

fn controller(mut replies: Vec<Value>) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fixture");
    #[cfg(windows)]
    super::super::tests::install_controller(&path, &mut replies);
    #[cfg(unix)]
    {
        let mut script = String::from("#!/bin/sh\nset -eu\n");
        for (i, reply) in replies.iter_mut().enumerate() {
            reply["id"] = json!(i + 1);
            if reply.get("ok").is_none() {
                reply["ok"] = json!(true);
            }
            script += &format!(
                "IFS= read -r request\nprintf '%s\\n' \"$request\" >> \"$0.requests\"\nprintf '%s\\n' '{reply}'\n"
            );
        }
        fs::write(&path, script).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    (dir, path)
}

fn health() -> Value {
    json!({"ax_trusted":true,"protocol":2,"interrupt":true})
}

#[test]
fn a23_scope_loss_during_preparation_stops_without_retry_or_permission_advice() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let (_dir, path) = controller(vec![health(), json!({"ok":false, "code":"scope_changed"})]);
    let mut helper = Controller::planned(&path, Arc::new(AtomicBool::new(false))).unwrap();
    let message = helper
        .request(json!({"cmd":"prepare_visual"}))
        .unwrap_err()
        .to_string();
    assert!(message.contains("reselect the window"));
    assert!(message.contains("Earlier actions"));
    assert!(!message.contains("permissions"));
    let requests = fs::read_to_string(path.with_extension("requests")).unwrap();
    assert_eq!(requests.lines().count(), 2);
}

fn step() -> Step {
    Step {
        op: "activate".into(),
        target: Selector {
            role: "button".into(),
            name: "Blue".into(),
            within: None,
        },
        expect: Expect {
            kind: "counter_delta".into(),
            target: None,
        },
        value: None,
        rect: None,
    }
}

#[test]
fn a01_a04_a15_local_controls_supply_typed_evidence_without_visual_work() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let mut after = snapshot();
    after["outline"][2]["state"] = json!(1);
    let (_dir, path) = controller(vec![
        health(),
        snapshot(),
        json!({"dispatched":true}),
        after,
    ]);
    let mut adapter =
        Planned::open(&path, 64, Some(19), false, Arc::new(AtomicBool::new(false))).unwrap();
    let observe = |a: &mut Planned| {
        a.observe(Some(&step()), true, Instant::now() + Duration::from_secs(2))
            .unwrap()
    };
    let before = observe(&mut adapter);
    assert_eq!(before.controls[0].counter, Some(0));
    assert_eq!(before.controls[1].effect, Effect::Setting);
    assert_eq!(before.controls[1].value, "off");
    assert!(before.controls.iter().all(|v| !v.visual));
    let permit = Permit::fixture(&before, step(), Some(before.controls[0].clone()));
    assert_eq!(adapter.dispatch(permit).unwrap(), Receipt::Acknowledged);
    let sent = last_action(&path);
    assert_eq!(
        sent,
        json!({"kind":"press","ref":"c2","operation":"press_increment_arrow","from":0})
    );
    let updated = observe(&mut adapter);
    assert_eq!(updated.controls[0].counter, Some(1));
    let replay = Permit::fixture(&updated, step(), Some(updated.controls[0].clone()));
    assert_eq!(adapter.dispatch(replay).unwrap(), Receipt::Rejected);
}

#[test]
fn a15_a17_warm_only_a_missing_label_and_keep_switch_matching_read_only() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let mut state = snapshot();
    let bounds = state["front_window"]["bounds"].clone();
    let nodes = state["outline"].as_array_mut().unwrap();
    nodes.push(json!({"ref":"c5","identity":"a5","parent":"a1","name":"Options","role":"AXGroup","bounds":bounds}));
    nodes.push(
        json!({"ref":"c6","identity":"a6","parent":"a5","name":"","role":"AXSwitch",
       "actions":["AXPress"],"enabled":true,"state":0,"bounds":bounds}),
    );
    let (_dir, path) = controller(vec![
        health(),
        state.clone(),
        json!({"prepared":true,"inline_read":true}),
        {
            state["outline"][3]["state"] = json!(1);
            state["label_read"] =
                json!({"identity":"a6","parent_id":"a5","name":"Missing label","generation":1});
            state
        },
    ]);
    let mut a =
        Planned::open(&path, 64, Some(19), false, Arc::new(AtomicBool::new(false))).unwrap();
    let end = Instant::now() + Duration::from_secs(2);
    a.observe(None, false, end).unwrap();
    let mut read = step();
    read.op = "read".into();
    read.target.role = "switch".into();
    read.expect.kind = "state".into();
    read.target.name = "Visible".into();
    a.prepare_lookup(&read, end).unwrap();
    a.prepare_lookup(&step(), end).unwrap();
    assert!(!a.recognition_ready);
    read.target.name = "Missing label".into();
    a.prepare_lookup(&read, end).unwrap();
    a.prepare_lookup(&read, end).unwrap();
    assert!(a.recognition_ready);
    let frame = a.observe(Some(&read), true, end).unwrap();
    let target = frame.controls.iter().find(|v| v.id == "a6").unwrap();
    assert!(target.visual);
    assert_eq!(target.value, "off");
    assert_eq!(target.effect, Effect::Read);
    assert!(a.visual_handle.is_none());
    let mut write = read.clone();
    write.op = "set_state".into();
    write.value = Some("on".into());
    assert_eq!(
        a.dispatch(Permit::fixture(&frame, write, Some(target.clone())))
            .unwrap(),
        Receipt::Rejected
    );
    let requests = fs::read_to_string(path.with_extension("requests")).unwrap();
    let requests: Vec<Value> = requests
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[2]["cmd"], "prepare_visual");
    assert!(requests[2].get("name").is_none());
    assert_eq!(requests[3]["cmd"], "ax_snapshot");
    assert_eq!(requests[3]["label_read"]["parent_id"], "a5");
    assert_eq!(requests[3]["label_read"]["observation"], 2);
    assert_eq!(
        frame.controls.iter().find(|c| c.id == "a4").unwrap().value,
        "on"
    );
}

#[test]
fn a06_a16_complete_identity_and_privacy_are_mandatory() {
    let inspect = |r: &Value| decode(r, 64, Some(19), false);
    let mut changed = snapshot();
    changed["outline"][2]["identity"] = json!("a2");
    assert!(inspect(&changed).is_err());
    let mut changed = snapshot();
    changed["outline"][1]["parent"] = json!("a2");
    assert!(inspect(&changed).is_err());
    let mut changed = snapshot();
    changed["outline"][2]["parent"] = json!("a9");
    assert!(inspect(&changed).is_err());
    let mut changed = snapshot();
    changed["truncated"] = json!(true);
    assert!(inspect(&changed).is_err());
    let mut changed = snapshot();
    changed["outline"][3]["subrole"] = json!("AXSecureTextField");
    assert!(inspect(&changed).is_err());
    let mut changed = snapshot();
    changed["front_window"]["app_name"] = json!("Passwords");
    assert!(inspect(&changed).is_err());
    let mut changed = snapshot();
    changed["outline"][3]["state"] = json!(2);
    let (_, frame, _, _) = inspect(&changed).unwrap();
    assert_eq!(frame.controls[1].effect, Effect::Read);
    assert_eq!(frame.controls[1].value, "mixed");
}

#[test]
fn a23_incompatible_helper_missing_observer_and_replaced_window_block_dispatch() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let open = |path: &Path| Planned::open(path, 64, None, false, Arc::new(AtomicBool::new(false)));
    let (_dir, path) = controller(vec![json!({"ax_trusted":true})]);
    assert!(open(&path).is_err());
    let mut first = snapshot();
    first["continuous"] = json!(false);
    let mut second = snapshot();
    second["front_window"]["launched"] = json!(9);
    let (_dir, path) = controller(vec![health(), first, second]);
    let mut a = open(&path).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    let initial = a.observe(None, false, deadline).unwrap();
    let permit = Permit::fixture(&initial, step(), Some(initial.controls[0].clone()));
    assert_eq!(a.dispatch(permit).unwrap(), Receipt::Rejected);
    assert!(a.observe(None, false, deadline).is_err());
}

#[test]
fn editor_returns_only_a_confirmed_write_in_the_same_document() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let mut before = snapshot();
    let bounds = before["front_window"]["bounds"].clone();
    before["document_id"] = json!("document-1");
    before["outline"].as_array_mut().unwrap().truncate(1);
    before["outline"].as_array_mut().unwrap().push(json!({
        "ref":"c2","identity":"a3","parent":"a1","role":"AXScrollArea","bounds":bounds
    }));
    before["outline"].as_array_mut().unwrap().push(json!({
        "ref":"c3","identity":"a2","parent":"a3","role":"AXTextArea","subrole":"",
        "name":"","enabled":true,"focused":true,"secure":false,"value":null,"bounds":bounds,
        "operation":"fill_editor","editor_status":"empty"
    }));
    let mut after = before.clone();
    after["outline"][2]["editor_status"] = json!("matched");
    // Neither a forged acknowledgement nor an existing field's contents
    // may be reflected into an unbound frame.
    for (key, value) in [
        ("editor_status", json!("matched")),
        ("editor_status", json!("occupied")),
        ("operation", Value::Null),
        ("role", json!("AXTextField")),
        ("focused", json!(false)),
        ("value", json!("Existing document")),
    ] {
        let mut invalid = before.clone();
        invalid["outline"][2][key] = value;
        let (anchor, mut frame, _, _) = decode(&invalid, 64, None, false).unwrap();
        let _ = editor::observe(&invalid, &anchor.window, &mut frame, None);
        assert!(frame.controls.is_empty(), "{key}");
    }
    let mut stale = after.clone();
    stale["outline"][2]["identity"] = json!("a4");
    let (_dir, path) = controller(vec![
        health(),
        before,
        json!({"dispatched":true}),
        after,
        stale,
    ]);
    let mut adapter =
        Planned::open(&path, 64, None, false, Arc::new(AtomicBool::new(false))).unwrap();
    let mut edit = step();
    edit.op = "set_text".into();
    edit.target.role = "editor".into();
    edit.target.name = "focused editor".into();
    edit.expect.kind = "value_equals".into();
    edit.value = Some("Autumn afternoon".into());
    let end = Instant::now() + Duration::from_secs(2);
    assert!(adapter.supports(&edit));
    for text in ["", " ", "One\nTwo", "Enter\r", &"a".repeat(1025)] {
        let mut invalid = edit.clone();
        invalid.value = Some(text.into());
        assert!(!adapter.supports(&invalid));
    }
    let frame = adapter.observe(Some(&edit), false, end).unwrap();
    assert_eq!(frame.controls.len(), 1);
    let editor = frame.controls[0].clone();
    assert_eq!(editor.name, "focused editor");
    assert_eq!(editor.effect, Effect::Editor);
    assert!(editor.value.is_empty());
    let permit = Permit::fixture(&frame, edit.clone(), Some(editor));
    assert_eq!(adapter.dispatch(permit).unwrap(), Receipt::Acknowledged);
    assert_eq!(
        last_action(&path),
        json!({"kind":"fill_editor","ref":"c3","value":"Autumn afternoon"})
    );
    let frame = adapter.observe(Some(&edit), false, end).unwrap();
    assert_eq!(frame.controls[0].value, "Autumn afternoon");
    let replaced = adapter.observe(Some(&edit), false, end).unwrap();
    assert!(replaced.controls.is_empty());
}

#[test]
fn plain_button_requires_an_attested_press_and_only_reports_delivery() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let mut state = snapshot();
    let bounds = state["front_window"]["bounds"].clone();
    state["outline"][1] = json!({"ref":"c2","identity":"a2","parent":"a1",
        "name":"7","role":"AXButton","subrole":"","actions":["AXPress"],
        "operation":"press_button","enabled":true,"bounds":bounds});
    state["outline"][2] = json!({"ref":"c3","identity":"a3","parent":"a1",
        "name":"Display","role":"AXStaticText","value":"0","bounds":bounds});
    let (_dir, path) = controller(vec![health(), state.clone(), json!({"dispatched":true})]);
    let mut adapter =
        Planned::open(&path, 64, None, false, Arc::new(AtomicBool::new(false))).unwrap();
    let mut press = step();
    press.target.name = "7".into();
    press.expect.kind = "input_count".into();
    let frame = adapter
        .observe(Some(&press), false, Instant::now() + Duration::from_secs(2))
        .unwrap();
    let button = frame.controls[0].clone();
    assert_eq!(button.counter, None);
    let permit = Permit::fixture(&frame, press, Some(button));
    assert_eq!(adapter.dispatch(permit).unwrap(), Receipt::Acknowledged);
    assert_eq!(
        last_action(&path),
        json!({"kind":"press","operation":"press_button","ref":"c2"})
    );
    for (key, value) in [
        ("operation", Value::Null),
        ("actions", json!([])),
        ("subrole", json!("AXCloseButton")),
        ("counter", json!("a3")),
        ("name", json!(" ")),
        ("enabled", json!(false)),
    ] {
        let mut bad = state.clone();
        bad["outline"][1][key] = value;
        let (_, frame, _, _) = decode(&bad, 64, None, false).unwrap();
        assert_eq!(frame.controls[0].effect, Effect::Unknown, "{key}");
    }
}

#[test]
fn a24_linked_numeric_label_cannot_authorize_a_generic_press() {
    for name in ["Blue", "Next"] {
        let mut unknown = snapshot();
        let node = &mut unknown["outline"][1];
        node["name"] = json!(name);
        node["parent"] = json!("a1");
        node["subrole"] = Value::Null;
        unknown["outline"][2]["role"] = json!("AXStaticText");
        unknown["outline"][2]["value"] = json!("0");
        // Even a forged operation field on a generic button is insufficient.
        for actions in [json!(["AXPress"]), json!(["AXIncrement"])] {
            unknown["outline"][1]["actions"] = actions;
            let (_, frame, _, _) = decode(&unknown, 64, None, true).unwrap();
            assert_eq!(frame.controls.len(), 1);
            assert_eq!(frame.controls[0].effect, Effect::Unknown);
            assert_eq!(frame.controls[0].counter, None);
        }
    }
}

#[test]
fn a17_sparse_tab_requires_selection_capability_and_uses_the_controller_handle() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let mut sparse = snapshot();
    let bounds = sparse["front_window"]["bounds"].clone();
    let nodes = sparse["outline"].as_array_mut().unwrap();
    nodes.push(json!({"ref":"c5","identity":"a5","parent":"a1","name":"Panel","role":"AXTabGroup","bounds":bounds}));
    nodes.push(
        json!({"ref":"c6","identity":"a6","parent":"a5","name":"","role":"AXRadioButton",
       "actions":["AXPress"],"enabled":true,"selected":false,"bounds":bounds}),
    );
    let (_dir, path) = controller(vec![
        health(),
        sparse.clone(),
        sparse,
        json!({"status":"match","identity":"a6","handle":4}),
        json!({"dispatched":true}),
    ]);
    let mut a = Planned::open(&path, 64, None, false, Arc::new(AtomicBool::new(false))).unwrap();
    let mut choose = step();
    choose.target.role = "any".into();
    choose.target.name = "More options".into();
    choose.expect.kind = "selected".into();
    let deadline = Instant::now() + Duration::from_secs(2);
    let before = a.observe(Some(&choose), false, deadline).unwrap();
    assert!(before.controls.iter().all(|c| !c.visual));
    let live = a.observe(Some(&choose), true, deadline).unwrap();
    let item = live.controls.iter().find(|v| v.visual).unwrap();
    assert_eq!(item.role, "tab");
    assert_eq!(item.within, "Panel");
    assert_eq!(item.name, "More options");
    assert_eq!(item.effect, Effect::Select);
    assert_eq!(
        a.dispatch(Permit::fixture(&live, choose, Some(item.clone())))
            .unwrap(),
        Receipt::Acknowledged
    );
}

#[test]
fn a07_a25_canvas_must_have_known_geometry_and_document() {
    let mut evidence = snapshot();
    let bounds = evidence["front_window"]["bounds"].clone();
    evidence["outline"].as_array_mut().unwrap().push(
        json!({"ref":"c5","identity":"a5","parent":"a1","role":"AXLayoutArea","bounds":bounds,
        "enabled":true,"drawing":{"bounds":[20,10,320,240],"tool":"rectangle","transform":"10/12/1",
                                  "complete":true,"objects":[]}}),
    );
    assert!(decode(&evidence, 64, None, false).is_err());
    evidence["document_id"] = json!("document-1");
    let (_, frame, _, _) = decode(&evidence, 64, None, false).unwrap();
    assert!(frame.canvas.unwrap().objects.is_empty());
    evidence["outline"][4]["drawing"]["bounds"] = json!([20, 10, 100, 100]);
    assert!(decode(&evidence, 64, None, false).is_err());
}

#[test]
fn a05_linked_count_does_not_authorize_a_concealed_send() {
    let mut changed = snapshot();
    changed["outline"][1]["name"] = json!("Send file");
    let (_, frame, _, _) = decode(&changed, 64, None, true).unwrap();
    assert_eq!(frame.controls[0].effect, Effect::Unknown);
}

#[test]
fn a21_pick_offers_only_identified_toolbar_icons_and_revalidates_handles() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let mut sparse = snapshot();
    let bounds = sparse["front_window"]["bounds"].clone();
    let nodes = sparse["outline"].as_array_mut().unwrap();
    nodes.push(json!({"ref":"c5","identity":"a5","parent":"a1","name":"","role":"AXToolbar","bounds":bounds}));
    for (id, name, selected) in [(6, "", false), (7, "Pen", true)] {
        nodes.push(json!({"ref":format!("c{id}"),"identity":format!("a{id}"),"parent":"a5","name":name,
            "role":"AXRadioButton","actions":["AXPress"],"enabled":true,"selected":selected,"bounds":bounds}));
    }
    let mut after = sparse.clone();
    after["outline"][5]["selected"] = json!(true);
    after["outline"][6]["selected"] = json!(false);
    let matched =
        |handle, icon| json!({"status":"match","identity":"a6","handle":handle,"icon":icon});
    let (_dir, path) = controller(vec![
        health(),
        sparse.clone(),
        matched(3, false),
        sparse.clone(),
        matched(5, true),
        sparse,
        matched(7, true),
        json!({"dispatched":true}),
        after,
        matched(10, true),
    ]);
    let mut a = Planned::open(&path, 64, None, false, Arc::new(AtomicBool::new(false))).unwrap();
    let mut pick = step();
    pick.target.role = "picked".into();
    pick.target.name = "this".into();
    pick.expect.kind = "selected".into();
    let observe = |a: &mut Planned| {
        a.observe(Some(&pick), true, Instant::now() + Duration::from_secs(2))
            .unwrap()
    };
    assert!(!observe(&mut a).controls.iter().any(|v| v.visual));
    let before = observe(&mut a);
    let tool = before.controls.iter().find(|v| v.visual).unwrap().clone();
    assert_eq!(tool.name, "Rectangle");
    assert_eq!(tool.effect, Effect::Select);
    assert_eq!(tool.selected, Some(false));
    let live = observe(&mut a);
    assert!(live.controls.contains(&tool));
    assert_eq!(a.visual_handle, Some(json!(7)));
    assert_eq!(
        a.dispatch(Permit::fixture(&live, pick.clone(), Some(tool)))
            .unwrap(),
        Receipt::Acknowledged
    );
    let updated = observe(&mut a);
    assert_eq!(
        updated.controls.iter().find(|v| v.visual).unwrap().selected,
        Some(true)
    );
    assert_eq!(
        updated
            .controls
            .iter()
            .find(|v| v.name == "Pen")
            .unwrap()
            .selected,
        Some(false)
    );
}

fn last_action(path: &Path) -> Value {
    let lines = fs::read_to_string(path.with_extension("requests")).unwrap();
    serde_json::from_str::<Value>(lines.lines().last().unwrap()).unwrap()["action"].clone()
}

#[test]
fn a24_a27_only_a_typed_arrow_press_can_increase_a_count() {
    let typed = snapshot();
    let (_, frame, _, _) = decode(&typed, 64, None, true).unwrap();
    assert_eq!(frame.controls[0].effect, Effect::Press);
    assert_eq!(frame.controls[0].counter, Some(0));
    for (index, key, bad) in [
        (1, "operation", json!("increment")),
        (1, "operation", Value::Null),
        (1, "subrole", json!("AXDecrementArrow")),
        (1, "subrole", Value::Null),
        (1, "actions", json!(["AXIncrement"])),
        (1, "counter", json!("a4")),
        (1, "counter", Value::Null),
        (1, "parent", json!("a1")),
        (2, "role", json!("AXGroup")),
        (2, "enabled", json!(false)),
        (2, "state", Value::Null),
        (2, "state", json!("0")),
        (2, "state", json!(true)),
        (2, "state", json!(-1)),
    ] {
        let mut bad_frame = typed.clone();
        bad_frame["outline"][index][key] = bad;
        let (_, frame, _, _) = decode(&bad_frame, 64, None, true).unwrap();
        assert_eq!(frame.controls[0].effect, Effect::Unknown, "{index} {key}");
        assert_eq!(frame.controls[0].counter, None);
    }
    let mut raw = snapshot();
    raw["outline"][1]["role"] = json!("AXIncrementor");
    raw["outline"][1]["actions"] = json!(["AXIncrement"]);
    raw["outline"][1]["operation"] = json!("increment");
    assert!(decode(&raw, 64, None, true).unwrap().1.controls.is_empty());
}

#[test]
fn a27_only_explicit_input_count_can_press_a_scroll_arrow() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let mut scroll = snapshot();
    scroll["outline"][2]["role"] = json!("AXScrollBar");
    scroll["outline"][2]["state"] = Value::Null;
    scroll["outline"][1]["operation"] = json!("press_scroll_arrow");
    scroll["outline"][1]["counter"] = Value::Null;
    let (_dir, path) = controller(vec![
        health(),
        scroll.clone(),
        scroll,
        json!({"dispatched":true}),
    ]);
    let mut a = Planned::open(&path, 64, None, true, Arc::new(AtomicBool::new(false))).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    let before = a.observe(None, false, deadline).unwrap();
    let target = before.controls[0].clone();
    assert_eq!(target.effect, Effect::Press);
    assert_eq!(target.counter, None);
    assert_eq!(
        a.dispatch(Permit::fixture(&before, step(), Some(target.clone())))
            .unwrap(),
        Receipt::Rejected
    );
    let current = a.observe(None, false, deadline).unwrap();
    let mut input = step();
    input.expect.kind = "input_count".into();
    let mut permit = Permit::fixture(&current, input, Some(target));
    permit.ordinal = 2;
    assert_eq!(a.dispatch(permit).unwrap(), Receipt::Acknowledged);
    assert_eq!(
        last_action(&path),
        json!({"kind":"press","ref":"c2","operation":"press_scroll_arrow"})
    );
}

#[test]
fn a20_full_canvas_pixel_requests_require_explicit_local_permission_and_a_draw_step() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let mut evidence = snapshot();
    let bounds = evidence["front_window"]["bounds"].clone();
    evidence["document_id"] = json!("document");
    evidence["outline"].as_array_mut().unwrap().push(json!({
        "ref":"c5","identity":"a5","parent":"a1","role":"AXLayoutArea","bounds":bounds,"enabled":true,
        "drawing":{"bounds":[20,10,320,240],"tool":"rectangle","transform":"0/0/1/2","complete":true,"objects":[],"visual":true,"sparse":true}
    }));
    let mut draw = step();
    draw.target.role = "canvas".into();
    draw.target.name = "canvas".into();
    draw.op = "draw_rectangle".into();
    draw.rect = Some([140, 90, 80, 80]);
    draw.expect.kind = "rectangle_at".into();
    let (_dir, path) = controller(vec![
        health(),
        evidence.clone(),
        evidence.clone(),
        evidence,
        json!({"dispatched":true}),
    ]);
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut a = Planned::open(&path, 64, None, false, Arc::new(AtomicBool::new(false))).unwrap();
    assert!(a.observe(None, true, deadline).is_err());
    assert!(a.observe(Some(&draw), false, deadline).is_err());
    let f = a.observe(Some(&draw), true, deadline).unwrap();
    let c = f
        .controls
        .iter()
        .find(|c| c.effect == Effect::Draw)
        .unwrap();
    assert!(c.visual);
    assert_eq!(
        a.dispatch(Permit::fixture(&f, draw, Some(c.clone())))
            .unwrap(),
        Receipt::Acknowledged
    );
    let requests = fs::read_to_string(path.with_extension("requests")).unwrap();
    let flags: Vec<_> = requests
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap()["draw_pixels"] == true)
        .collect();
    assert_eq!(flags, [false, false, false, true, false]);
    assert_eq!(last_action(&path)["local_vision"], true);
}

fn switching() -> Step {
    let mut s = step();
    s.op = "switch_app".to_owned();
    s.target.role = "app".to_owned();
    s.target.name = "Other".to_owned();
    s.expect.kind = "window".to_owned();
    s
}

fn destination() -> Value {
    let mut dest = snapshot();
    dest["front_window"]["pid"] = json!(83);
    dest["front_window"]["app_name"] = json!("Other");
    dest["front_window"]["bundle_id"] = json!("other");
    dest["front_window"]["window_id"] = json!(44);
    dest["generation"] = json!(2);
    dest["frontmost"] = json!(true);
    dest
}

fn offered() -> Value {
    let mut source = snapshot();
    source["switch"] = json!({"window":destination()["front_window"],"handle":2,
         "generation":2,"continuous":true,"selected":false});
    source
}

#[test]
fn a05_a10_switch_requires_opt_in_and_rebinds_exact_window_before_undo() {
    #[cfg(windows)]
    let _slot = crate::process::exclusive_fixture_slot();
    // Set up the seven disposable executables before starting the shared
    // deadline. Every controller launch and operation remains timed.
    let disabled =
        [(false, false), (true, true)].map(|case| (case, controller(vec![health(), offered()])));
    let cases = ["", "lost", "front", "replaced", "transient"].map(|fault| {
        let mut result = destination();
        match fault {
            "front" => result["frontmost"] = json!(false),
            "replaced" => result["front_window"]["launched"] = json!(5),
            "transient" => result["generation"] = json!(4),
            _ => {}
        }
        let (_dir, path) = controller(vec![
            health(),
            offered(),
            offered(),
            json!({"dispatched":fault!="lost"}),
            result,
        ]);
        (fault, _dir, path)
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    for ((allow, buttons), (_dir, path)) in disabled {
        let mut a = Planned::open(&path, 64, None, buttons, Arc::new(AtomicBool::new(false)))
            .unwrap()
            .allow_switch(allow);
        assert!(!a.supports(&switching()));
        assert!(a.observe(Some(&switching()), false, deadline).is_err());
        assert_eq!(
            fs::read_to_string(path.with_extension("requests"))
                .unwrap()
                .lines()
                .count(),
            1
        );
    }
    for (fault, _dir, path) in cases {
        let mut a = Planned::open(&path, 64, None, false, Arc::new(AtomicBool::new(false)))
            .unwrap()
            .allow_switch(true);
        assert!(a.supports(&switching()));
        let before = a.observe(Some(&switching()), false, deadline).unwrap();
        let c = before.controls.iter().find(|c| c.role == "app").unwrap();
        assert_eq!(c.selected, Some(false));
        assert_eq!(c.effect, Effect::Switch);
        let live = a.observe(Some(&switching()), false, deadline).unwrap();
        assert!(live.controls.contains(c));
        let receipt = a
            .dispatch(Permit::fixture(&live, switching(), Some(c.clone())))
            .unwrap();
        assert!(a.focus_change().is_none());
        assert_eq!(last_action(&path), json!({"kind":"switch_app","handle":2}));
        if fault == "lost" {
            assert_eq!(receipt, Receipt::PossiblySent);
            continue;
        }
        assert_eq!(receipt, Receipt::Acknowledged);
        let after = a.observe(Some(&switching()), false, deadline);
        if !fault.is_empty() {
            assert!(after.is_err());
            assert!(a.focus_change().is_none());
            continue;
        }
        assert_eq!(after.unwrap().scope, c.destination);
        let (from, to) = a.focus_change().unwrap();
        assert_eq!((from.pid, to.pid), (64, 83));
    }
}

#[test]
fn a06_a16_share_one_layout_for_admitted_controls_only() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let context = json!({"controls":[{"name":"Visible","role":"switch","enabled":true}],"omitted":true,"repair":false});
    let png = "iVBORw0KGgoAAAANSUhEUgAAAUA";
    let cases = ["masked", "withheld"].map(|status| {
        let reply = if status == "masked" {
            json!({"status":status,"width":320,"height":240,"png":png})
        } else {
            json!({"status":status})
        };
        let (dir, path) = controller(vec![health(), snapshot(), reply]);
        (status, dir, path)
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    for (status, _dir, path) in cases {
        let mut a =
            Planned::open(&path, 64, None, false, Arc::new(AtomicBool::new(false))).unwrap();
        let f = a.observe(None, false, deadline).unwrap();
        let image = a.planner_image(&f, &context, deadline).unwrap();
        assert_eq!(image.as_deref(), (status == "masked").then_some(png));
        assert_eq!(a.planner_image(&f, &context, deadline).unwrap(), None);
        let rows = fs::read_to_string(path.with_extension("requests")).unwrap();
        assert_eq!(rows.lines().count(), 3);
        let r: Value = serde_json::from_str(rows.lines().last().unwrap()).unwrap();
        assert_eq!(r["cmd"], "planner_image");
        assert_eq!(r["ids"], json!(["a4"]));
        assert_eq!(r["observation"], 2);
        assert_eq!(r["window_id"], 19);
        assert_eq!(r["generation"], 1);
        assert!(r["deadline_ns"].as_u64().unwrap() > 0);
        assert!(!rows.contains("Blue") && !rows.contains("Visible"));
    }
}

#[test]
fn a06_a16_never_forward_sparse_visual_unobserved_or_repair_layouts() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    for fault in [
        "repair",
        "sparse",
        "unknown",
        "discontinuous",
        "undisclosed",
        "stale",
        "buttons",
    ] {
        let mut state = snapshot();
        let mut context =
            json!({"controls":[{"name":"Visible","role":"switch","enabled":true}],"repair":false});
        match fault {
            "repair" => context["repair"] = json!(true),
            "sparse" => {
                state["outline"][1]["role"] = json!("AXLayoutArea");
                state["layout_complete"] = json!(false);
            }
            "unknown" => {
                state["outline"][1]["role"] = json!("AXWebArea");
                state["layout_complete"] = Value::Null;
            }
            "discontinuous" => state["continuous"] = json!(false),
            "undisclosed" => context["controls"] = json!([]),
            _ => {}
        }
        let (_dir, path) = controller(vec![health(), state]);
        let mut a = Planned::open(
            &path,
            64,
            None,
            fault == "buttons",
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut f = a.observe(None, false, deadline).unwrap();
        if fault == "stale" {
            f.generation += 1;
        }
        assert_eq!(
            a.planner_image(&f, &context, deadline).unwrap(),
            None,
            "{fault}"
        );
        assert_eq!(
            fs::read_to_string(path.with_extension("requests"))
                .unwrap()
                .lines()
                .count(),
            2
        );
    }
}

#[test]
fn a05_a23_already_focused_replacement_and_invalid_offers_cannot_activate() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let source = Window::deserialize(&snapshot()["front_window"]).unwrap();
    let mut same = offered()["switch"].clone();
    same["window"] = json!(source);
    same["selected"] = json!(true);
    let app = focus::Switch::offered(&source, "Fixture", 1, &same)
        .unwrap()
        .control();
    assert_eq!(app.selected, Some(true));
    assert_eq!(app.destination, focus::scope(&source));
    for change in [
        "name",
        "unsafe",
        "selected",
        "observer",
        "generation",
        "stale",
    ] {
        let mut offer = offered()["switch"].clone();
        match change {
            "name" => offer["window"]["app_name"] = json!("Other App"),
            "unsafe" => offer["window"]["title"] = json!("Sign in"),
            "selected" => offer["selected"] = json!(true),
            "observer" => offer["continuous"] = json!(false),
            "generation" => offer["generation"] = json!(3),
            _ => offer["handle"] = json!(0),
        }
        assert!(
            focus::Switch::offered(&source, "Other", 1, &offer).is_err(),
            "{change}"
        );
    }
    let mut changed = offered();
    changed["switch"]["window"]["launched"] = json!(7);
    let (_dir, path) = controller(vec![health(), offered(), changed]);
    let mut a = Planned::open(&path, 64, None, false, Arc::new(AtomicBool::new(false)))
        .unwrap()
        .allow_switch(true);
    let deadline = Instant::now() + Duration::from_secs(3);
    let before = a.observe(Some(&switching()), false, deadline).unwrap();
    let c = before
        .controls
        .into_iter()
        .find(|c| c.role == "app")
        .unwrap();
    let live = a.observe(Some(&switching()), false, deadline).unwrap();
    assert_eq!(
        a.dispatch(Permit::fixture(&live, switching(), Some(c)))
            .unwrap(),
        Receipt::Rejected
    );
    assert_eq!(
        fs::read_to_string(path.with_extension("requests"))
            .unwrap()
            .lines()
            .count(),
        3
    );
}

fn maximize_fixture() -> (Step, Value, Value) {
    let mut resize = step();
    resize.op = "maximize".into();
    resize.target.role = "window".into();
    resize.target.name = "current window".into();
    resize.expect.kind = "maximized".into();
    let mut before = snapshot();
    before["frontmost"] = json!(true);
    before["document_id"] = json!("same-document");
    before["outline"].as_array_mut().unwrap().truncate(1);
    before["maximize"] = json!({"bounds":{"x":-1280,"y":24,"width":1280,"height":742}});
    let mut after = before.clone();
    after["front_window"]["bounds"] = before["maximize"]["bounds"].clone();
    after["outline"][0]["bounds"] = before["maximize"]["bounds"].clone();
    (resize, before, after)
}

#[test]
fn maximize_allows_only_a_matching_one_point_bottom_inset_on_the_same_root() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let (resize, before, after) = maximize_fixture();
    let mut bad_window = after.clone();
    bad_window["front_window"]["window_id"] = json!(15);
    let mut bad_launch = after.clone();
    bad_launch["front_window"]["launched"] = json!(811);
    let mut bad_root = after.clone();
    bad_root["outline"][0]["identity"] = json!("x");
    let mut inset = after.clone();
    inset["front_window"]["bounds"]["height"] = json!(741);
    inset["outline"][0]["bounds"]["height"] = json!(741);
    let mut mismatch = after.clone();
    mismatch["outline"][0]["bounds"]["height"] = json!(741);
    let mut bad_geometry = after.clone();
    bad_geometry["front_window"]["bounds"]["height"] = json!(740);
    bad_geometry["outline"][0]["bounds"]["height"] = json!(740);
    let mut wrong_width = after.clone();
    wrong_width["front_window"]["bounds"]["width"] = json!(1279);
    wrong_width["outline"][0]["bounds"]["width"] = json!(1279);
    let mut bad_screen = after.clone();
    bad_screen["maximize"]["bounds"]["width"] = json!(900);
    let mut changed = after.clone();
    changed["generation"] = json!(2);
    let mut background = after.clone();
    background["frontmost"] = json!(false);
    for result in [
        after.clone(),
        inset.clone(),
        mismatch,
        wrong_width,
        bad_window,
        bad_launch,
        bad_root,
        bad_geometry,
        bad_screen,
        changed,
        background,
    ] {
        let (_dir, path) = controller(vec![
            health(),
            before.clone(),
            json!({"dispatched":true}),
            result.clone(),
        ]);
        let mut adapter =
            Planned::open(&path, 64, Some(19), false, Arc::new(AtomicBool::new(false))).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        assert!(adapter.supports(&resize));
        let frame = adapter.observe(Some(&resize), false, deadline).unwrap();
        let control = &frame.controls[0];
        assert_eq!(control.id, "a1");
        assert_eq!(control.effect, Effect::Maximize);
        assert_eq!(control.selected, Some(false));
        let permit = Permit::fixture(&frame, resize.clone(), Some(control.clone()));
        assert_eq!(adapter.dispatch(permit).unwrap(), Receipt::Acknowledged);
        assert_eq!(
            last_action(&path),
            json!({"kind":"maximize","ref":"c1","bounds":before["maximize"]["bounds"]})
        );
        let checked = adapter.observe(Some(&resize), false, deadline);
        if result == after || result == inset {
            let verified = checked.unwrap();
            assert_eq!(verified.controls[0].selected, Some(true));
            assert_eq!(verified.controls[0].bounds, control.bounds);
            assert_eq!(verified.controls[0].id, control.id);
        } else {
            assert!(checked.is_err());
        }
    }
}

#[test]
fn toolbar_press_survives_an_unrelated_buffer_and_reads_only_focused_empty_state() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let mut state = snapshot();
    let bounds = state["front_window"]["bounds"].clone();
    state["outline"][1] = json!({"ref":"c2","identity":"a2","parent":"a3",
        "name":"Create Page","role":"AXButton","subrole":"","actions":["AXPress"],
        "operation":"press_button","enabled":true,"bounds":bounds});
    state["outline"][2] = json!({"ref":"c3","identity":"a3","parent":"a1",
        "name":"Actions","role":"AXToolbar","bounds":bounds});
    state["outline"][3] = json!({"ref":"c4","identity":"a4","parent":"a1",
        "role":"AXTextArea","secure":false,"focused":false,"enabled":true,"bounds":bounds,
        "value":null});
    let mut after = state.clone();
    after["outline"][3]["focused"] = json!(true);
    after["outline"][3]["focused_empty"] = json!(true);
    let (_dir, path) = controller(vec![
        health(),
        state.clone(),
        json!({"dispatched":true}),
        after.clone(),
    ]);
    let mut adapter =
        Planned::open(&path, 64, None, false, Arc::new(AtomicBool::new(false))).unwrap();
    let mut press = step();
    press.target.name = "Create Page".into();
    press.expect.kind = "editor_opened".into();
    let end = Instant::now() + Duration::from_secs(2);
    let before = adapter.observe(Some(&press), false, end).unwrap();
    let button = before.controls[0].clone();
    assert_eq!(button.effect, Effect::Button);
    assert!(!before.controls.iter().any(|c| c.role == "editing"));
    assert!(before.controls.iter().any(|c| c.role == "editor_identity"
        && c.id == "editing-a4"
        && !c.enabled
        && c.value.is_empty()
        && c.name.is_empty()
        && c.bounds.is_none()));
    let permit = Permit::fixture(&before, press.clone(), Some(button));
    assert_eq!(adapter.dispatch(permit).unwrap(), Receipt::Acknowledged);
    assert_eq!(
        last_action(&path),
        json!({"kind":"press","operation":"press_button","ref":"c2"})
    );
    let observed = adapter.observe(Some(&press), false, end).unwrap();
    assert!(observed.controls.iter().any(|c| c.role == "editing"
        && c.value == "empty"
        && c.effect == Effect::Read
        && c.name.is_empty()));
    for (key, value) in [
        ("focused", json!(false)),
        ("focused_empty", json!(false)),
        ("enabled", json!(false)),
        ("value", json!("existing draft")),
    ] {
        let mut invalid = after.clone();
        invalid["outline"][3][key] = value;
        assert!(
            !decode(&invalid, 64, None, false)
                .unwrap()
                .1
                .controls
                .iter()
                .any(|c| c.role == "editing")
        );
    }
    state["outline"][2]["role"] = json!("AXGroup");
    assert_eq!(
        decode(&state, 64, None, false).unwrap().1.controls[0].effect,
        Effect::Unknown
    );
}

#[test]
fn native_scroll_and_selection_require_an_attested_ref_and_direction() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let mut state = snapshot();
    let bounds = state["front_window"]["bounds"].clone();
    state["outline"][1] = json!({"ref":"c2","identity":"a2","parent":"a3",
        "role":"AXScrollBar","axis":"vertical","operation":"scroll",
        "state":5000,"enabled":true,"bounds":bounds});
    state["outline"][2] = json!({"ref":"c3","identity":"a3","parent":"a1",
        "role":"AXScrollArea","bounds":bounds});
    state["outline"][3] = json!({"ref":"c4","identity":"a4","parent":"a3","role":"AXTextArea",
        "secure":false,"focused":true,"enabled":true,"bounds":bounds,"value":null,
        "operation":"select_range","selection":"all","selected":false});
    for (op, role, label, expected, value, action) in [
        (
            "scroll",
            "scrollbar",
            "vertical",
            "scrolled",
            Some("down"),
            json!({"kind":"scroll","ref":"c2","direction":"down","from":5000}),
        ),
        (
            "select",
            "selection",
            "all",
            "selected",
            None,
            json!({"kind":"select_range","ref":"c4","selection":"all"}),
        ),
    ] {
        let (_dir, path) = controller(vec![health(), state.clone(), json!({"dispatched":true})]);
        let mut adapter =
            Planned::open(&path, 64, None, false, Arc::new(AtomicBool::new(false))).unwrap();
        let mut command = step();
        command.op = op.into();
        command.target.role = role.into();
        command.target.name = label.into();
        command.value = value.map(String::from);
        command.expect.kind = expected.into();
        assert!(adapter.supports(&command));
        let mut wrong = command.clone();
        wrong.value = Some("left".into());
        assert!(!adapter.supports(&wrong));
        let before = adapter
            .observe(
                Some(&command),
                false,
                Instant::now() + Duration::from_secs(2),
            )
            .unwrap();
        let c = before.controls.iter().find(|c| c.role == role).unwrap();
        assert_eq!(c.name, label);
        let permit = Permit::fixture(&before, command, Some(c.clone()));
        assert_eq!(adapter.dispatch(permit).unwrap(), Receipt::Acknowledged);
        assert_eq!(last_action(&path), action);
    }
}

#[test]
fn controller_blockers_identify_the_failed_boundary_without_reflecting_contents() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    for (code, expected) in [
        ("no_matching_ax_window", "Accessibility frame"),
        ("observer_unavailable", "track changes"),
        ("window_not_resizable", "resize control"),
        ("unknown_subrole", "required Accessibility attribute"),
        ("untrusted document text", "requested operation"),
    ] {
        let (_dir, path) = controller(vec![health(), json!({"ok":false, "code":code})]);
        let mut helper = Controller::planned(&path, Arc::new(AtomicBool::new(false))).unwrap();
        let message = helper
            .request(json!({"cmd":"ax_snapshot"}))
            .unwrap_err()
            .to_string();
        assert!(message.contains(expected));
        assert!(!message.contains(code));
        assert!(!message.contains("permissions"));
    }
}

#[test]
fn named_pointer_receipts_require_new_object_bound_observations() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    for (op, expected, state_key) in [
        ("move", "pointer_at", "pointer_at"),
        ("right_click", "menu_opened", "menu_at"),
        ("double_click", "text_selected", "selection_at"),
        ("drag", "position", "state"),
    ] {
        let mut before = snapshot();
        let bounds = before["front_window"]["bounds"].clone();
        let slider = op == "drag";
        let mut action = step();
        action.op = op.into();
        action.expect.kind = expected.into();
        action.target.role = if slider { "slider" } else { "any" }.into();
        action.target.name = "Sample".into();
        before["outline"][1] = if slider {
            action.value = Some("43".into());
            json!({"identity":"a2","ref":"c2","parent":"a1","role":"AXSlider","enabled":true,
                "operation":"adjust_slider","name":"Sample","state":500000,"bounds":bounds})
        } else {
            json!({"identity":"a2","ref":"c2","parent":"a1","role":"AXTextField","enabled":true,
                "secure":false,"operation":"pointer_text","name":"Sample","value":null,"bounds":bounds})
        };
        if !slider {
            let (_, mut frame, _, _) = decode(&before, 64, None, false).unwrap();
            assert!(pointer::observed(&before, &mut frame, &action).is_err());
            before["outline"][1][state_key] = json!(false);
        }
        let mut after = before.clone();
        after["outline"][1][state_key] = if slider { json!(430000) } else { json!(true) };
        let (_dir, path) = controller(vec![health(), before, json!({"dispatched":true}), after]);
        let mut adapter =
            Planned::open(&path, 64, None, false, Arc::new(AtomicBool::new(false))).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut coordinates = action.clone();
        coordinates.rect = Some([1, 2, 3, 4]);
        assert!(!adapter.supports(&coordinates));
        assert!(adapter.supports(&action));
        let frame = adapter.observe(Some(&action), false, deadline).unwrap();
        let target = frame
            .controls
            .iter()
            .find(|c| c.name == "Sample")
            .unwrap()
            .clone();
        assert!(
            frame.pointer_at.is_none() && frame.menu_at.is_none() && frame.selection_at.is_none()
        );
        assert_eq!(
            adapter
                .dispatch(Permit::fixture(&frame, action.clone(), Some(target)))
                .unwrap(),
            Receipt::Acknowledged
        );
        let sent = last_action(&path);
        assert_eq!(sent["kind"], op);
        assert_eq!(sent["ref"], "c2");
        assert!(sent.get("x").is_none() && sent.get("y").is_none());
        if slider {
            assert_eq!(sent["percent"], 43);
        }
        let checked = adapter.observe(Some(&action), false, deadline).unwrap();
        match op {
            "move" => assert_eq!(checked.pointer_at.as_deref(), Some("a2")),
            "right_click" => assert_eq!(checked.menu_at.as_deref(), Some("a2")),
            "double_click" => assert_eq!(checked.selection_at.as_deref(), Some("a2")),
            _ => assert_eq!(checked.controls[0].counter, Some(430000)),
        }
    }
}

#[test]
fn scoped_switch_inspection_cannot_authorize_any_input_or_change_window() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let mut observed = snapshot();
    observed["switch_inspection"] = json!(true);
    observed["frontmost"] = json!(true);
    observed["after_press"] = json!(false);
    observed["outline"][3]["actions"] = json!([]);
    let mut read = step();
    read.op = "read".into();
    read.expect.kind = "state".into();
    read.target.role = "switch".into();
    read.target.name = "Visible".into();
    let (_dir, path) = controller(vec![health(), observed]);
    let mut adapter =
        Planned::open(&path, 64, Some(19), false, Arc::new(AtomicBool::new(false))).unwrap();
    let frame = adapter
        .observe(Some(&read), false, Instant::now() + Duration::from_secs(2))
        .unwrap();
    assert_eq!(frame.controls.len(), 1);
    assert_eq!(frame.controls[0].value, "off");
    let permit = Permit::fixture(&frame, step(), Some(frame.controls[0].clone()));
    assert_eq!(adapter.dispatch(permit).unwrap(), Receipt::Rejected);
    let a = adapter.anchor.as_ref().unwrap();
    let mut b = Anchor {
        window: a.window.clone(),
        root: a.root.clone(),
        document: None,
    };
    b.window.title = "Another pane".into();
    assert!(a.same_pane_host(&b));
    b.root.push('x');
    assert!(!a.same_pane_host(&b));
    b.root.clone_from(&a.root);
    b.document = Some("changed".into());
    assert!(!a.same_pane_host(&b));
    b.document = None;
    b.window.window_id += 1;
    assert!(!a.same_pane_host(&b));
}

#[test]
fn tab_selection_never_arms_button_inspection() {
    #[cfg(windows)]
    let _slot = crate::process::fixture_slot();
    let mut before = snapshot();
    let bounds = before["front_window"]["bounds"].clone();
    let nodes = before["outline"].as_array_mut().unwrap();
    nodes.push(json!({"ref":"c5","identity":"a5","parent":"a1","name":"","role":"AXTabGroup","bounds":bounds}));
    nodes.push(
        json!({"ref":"c6","identity":"a6","parent":"a5","name":"Layout","role":"AXRadioButton",
                      "actions":["AXPress"],"enabled":true,"selected":false,"bounds":bounds}),
    );
    let (_dir, path) = controller(vec![health(), before, json!({"dispatched":true})]);
    let mut adapter =
        Planned::open(&path, 64, Some(19), false, Arc::new(AtomicBool::new(false))).unwrap();
    let frame = adapter
        .observe(None, false, Instant::now() + Duration::from_secs(2))
        .unwrap();
    let mut tab = step();
    tab.target.name = "Layout".into();
    tab.target.role = "tab".into();
    tab.expect.kind = "appeared".into();
    tab.expect.target = Some(Selector {
        role: "switch".into(),
        name: "Margins".into(),
        within: None,
    });
    let permit = Permit::fixture(
        &frame,
        tab,
        frame.controls.iter().find(|c| c.name == "Layout").cloned(),
    );
    assert_eq!(adapter.dispatch(permit).unwrap(), Receipt::Acknowledged);
    assert_eq!(last_action(&path)["kind"], "select");
    assert!(!adapter.after_press);
}
