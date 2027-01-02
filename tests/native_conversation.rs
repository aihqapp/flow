//! Drive the real personal desktop protocol against disposable accessibility
//! observations. No app, remote planner, microphone or OS input is involved.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::{
        fd::OwnedFd,
        unix::{fs::PermissionsExt, net::UnixStream},
    },
    path::Path,
    process::{Command, Stdio},
};

const CONTROLLER: &str = r#"#!/bin/sh
set -eu
n=0
while IFS= read -r line; do
 n=$((n+1))
 case "$line" in
 *'"cmd":"health"'*) body='"ax_trusted":true,"protocol":2,"interrupt":true' ;;
 *'"cmd":"ax_snapshot"'*)
   frame=0
   if test -f "$HOME/actions"; then frame=$(($(wc -l < "$HOME/actions"))); fi
   printf '%s\n' "$frame" >> "$HOME/observations"
   body=$(cat "$HOME/$frame")
   ;;
 *'"cmd":"act"'*)
   printf '%s\n' "$line" >> "$HOME/actions"
   body='"dispatched":true'
   ;;
 *) exit 1 ;;
 esac
 printf '{"id":%s,"ok":true,%s}\n' "$n" "$body"
done
"#;

fn exchange(dir: &Path, request: Value, decision: Option<&str>) -> Value {
    let (_interrupt, peer) = UnixStream::pair().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_flow"))
        .arg("desktop")
        .args((request["op"] == "start").then_some("--plans-only"))
        .env_clear()
        .env("HOME", dir)
        .env("FLOW_ENGINE_DIR", dir)
        .env("FLOW_DATA_DIR", dir.join("data"))
        .env("PATH", "/usr/bin:/bin")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(OwnedFd::from(peer))
        .spawn()
        .unwrap();
    let input = child.stdin.as_mut().unwrap();
    writeln!(input, "{request}").unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut reviews = 0;
    let result = loop {
        let event: Value = serde_json::from_str(&output.next().unwrap().unwrap()).unwrap();
        if event["event"] == "progress" {
            continue;
        }
        if event["event"] == "review"
            && let Some(decision) = decision
            && reviews < 32
        {
            reviews += 1;
            assert_eq!(event["kind"], "action", "{event}");
            let row = &event["rows"][0];
            assert_eq!(row["classification"], "routine");
            assert_eq!(row["routine_eligible"], true);
            assert!(row["identity"].is_string() && row["role"].is_string());
            assert_eq!(row["ordinal"], reviews);
            if request["text"] == "Click Details" {
                let cursor = &row["cursor"];
                assert_eq!(cursor["pid"], 42);
                assert_eq!(cursor["window_id"], 10);
                assert_eq!(cursor["operation"], "activate");
                assert_eq!(cursor["identity"], row["identity"]);
                assert_eq!(cursor["bounds"], row["bounds"]);
            }
            if row["operation"] == "set_text" {
                assert!(row.get("cursor").is_none());
            }
            let changed = dir.join("changed");
            if changed.is_file() {
                fs::rename(changed, dir.join("0")).unwrap();
            }
            let reply = json!({"op":"decide","decision":decision,"session":event["session"],
                "revision":event["revision"],"prompt":event["prompt"],"token":event["token"]});
            writeln!(input, "{reply}").unwrap();
            continue;
        }
        break event;
    };
    let _ = child.kill();
    child.wait().unwrap();
    if decision.is_some() && result["event"] == "result" {
        assert_eq!(
            fs::read_to_string(dir.join("actions"))
                .unwrap_or_default()
                .lines()
                .count(),
            reviews,
            "Effect ran without a dispatch token: {result}"
        );
    }
    result
}

fn run(text: &str, before: Value, after: Value, decision: Option<&str>) -> (Value, Vec<Value>) {
    sequence(text, [before, after], decision)
}

fn sequence(
    text: &str,
    frames: impl IntoIterator<Item = Value>,
    decision: Option<&str>,
) -> (Value, Vec<Value>) {
    let (result, actions, _) = traced(text, frames, decision, None);
    (result, actions)
}

fn traced(
    text: &str,
    frames: impl IntoIterator<Item = Value>,
    decision: Option<&str>,
    changed: Option<Value>,
) -> (Value, Vec<Value>, Vec<usize>) {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let controller = dir.join("controller");
    fs::write(&controller, CONTROLLER).unwrap();
    fs::set_permissions(&controller, fs::Permissions::from_mode(0o700)).unwrap();
    let bounds = json!({"x":0,"y":0,"width":500,"height":500});
    let frames = frames
        .into_iter()
        .enumerate()
        .map(|(index, nodes)| (index.to_string(), nodes));
    for (file, nodes) in frames.chain(changed.map(|nodes| ("changed".into(), nodes))) {
        let mut frame = json!({"continuous":true,"truncated":false,"generation":1,"document_id":"document-1",
            "front_window":{"app_name":"Example","title":"Sample","pid":42,"window_id":10,
                "launched":4,"bundle_id":"fixture","bounds":bounds},
            "outline":[{"role":"AXWindow","subrole":"AXStandardWindow","name":"Sample",
                "identity":"a1","ref":"c1","bounds":bounds}]});
        frame["outline"]
            .as_array_mut()
            .unwrap()
            .extend(nodes.as_array().unwrap().iter().cloned());
        let message = frame.to_string();
        fs::write(dir.join(file), &message[1..message.len() - 1]).unwrap();
    }
    let ready = exchange(
        dir,
        json!({"op":"controller","controller":controller}),
        None,
    );
    assert_eq!(ready["event"], "ready", "{ready}");
    let request = json!({"op":"start","pid":42,"window_id":10,"text":text,"protocol":2,
        "review_mode":"action","conversation":true,"allow_switch":false,"vision":false,"provider":"offline",
        "controller":controller,"identity":ready["identity"]});
    let result = exchange(dir, request, decision);
    let actions = fs::read_to_string(dir.join("actions"))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap()["action"].clone())
        .collect();
    let observations = fs::read_to_string(dir.join("observations"))
        .unwrap_or_default()
        .lines()
        .map(|value| value.parse().unwrap())
        .collect();
    (result, actions, observations)
}

fn keypad(value: &str) -> Value {
    let mut nodes = vec![json!({
        "role":"AXStaticText","name":"Display","identity":"a2","ref":"c2","parent":"a1",
        "value":value,"bounds":{"x":20,"y":10,"width":215,"height":40}
    })];
    for (index, name) in std::iter::once("Clear".to_owned())
        .chain((0..10).map(|n| n.to_string()))
        .enumerate()
    {
        let id = index + 3;
        nodes.push(json!({
            "role":"AXButton","subrole":"","enabled":true,"name":name,"parent":"a1",
            "identity":format!("a{id}"),"ref":format!("c{id}"),
            "actions":["AXPress"],"operation":"press_button",
            "bounds":{"x":20 + 90 * (index % 4),"y":70 + 60 * (index / 4),"width":80,"height":50}
        }));
    }
    Value::Array(nodes)
}

fn editor(status: &str) -> Value {
    json!([{"role":"AXScrollArea","identity":"a3","ref":"c2","parent":"a1",
        "bounds":{"x":10,"y":20,"width":430,"height":430}},
        {"role":"AXTextArea","subrole":"","enabled":true,"focused":true,"name":"","secure":false,
        "value":null,"identity":"a2","ref":"c3","parent":"a3","editor_status":status,
        "operation":"fill_editor","bounds":{"x":20,"y":30,"width":400,"height":400}}])
}

#[test]
fn direct_native_press_uses_a_single_binding_read_then_preflight_and_readback() {
    let mut before = keypad("0");
    before[9]["name"] = json!("Details");
    let (result, actions, observations) = traced("Point to Details", [before.clone()], None, None);
    assert_eq!(result["guidance"]["label"], "Details", "{result}");
    assert!(actions.is_empty());
    assert_eq!(observations, [0]);

    let (result, actions, observations) = traced(
        "Click Details",
        [before.clone(), before.clone()],
        Some("routine"),
        None,
    );
    assert_eq!(result["outcome"], "sent", "{result}");
    assert_eq!(actions.len(), 1);
    assert_eq!(observations, [0, 0, 1]);

    // A lazy AX provider can materialize empty, disabled layout objects
    // after the initial inspection. They are not addressable targets.
    let mut expanded = before.clone();
    expanded
        .as_array_mut()
        .unwrap()
        .push(json!({"role":"AXGroup","subrole":"","enabled":false,
        "identity":"a14","ref":"c14","name":"","parent":"a1","actions":[],
        "bounds":{"x":10,"y":300,"width":20,"height":20}}));
    let (result, actions, _) = traced(
        "Click Details",
        [before.clone(), expanded.clone()],
        Some("routine"),
        Some(expanded.clone()),
    );
    assert_eq!(result["outcome"], "sent", "{result}");
    assert_eq!(actions.len(), 1);
    let mut nested = expanded.clone();
    nested.as_array_mut().unwrap().push(json!({
        "role":"AXGroup","subrole":"","enabled":false,
        "identity":"a15","ref":"c15","name":"","parent":"a14","actions":[],
        "bounds":{"x":10,"y":300,"width":20,"height":20}
    }));
    let (result, actions, _) = traced(
        "Click Details",
        [expanded.clone(), nested.clone()],
        Some("routine"),
        Some(nested.clone()),
    );
    assert_eq!(result["outcome"], "sent", "{result}");
    assert_eq!(actions.len(), 1);
    nested.as_array_mut().unwrap().last_mut().unwrap()["name"] = json!("Changed context");
    let (_, actions, _) = traced(
        "Click Details",
        [expanded.clone(), expanded.clone()],
        Some("routine"),
        Some(nested),
    );
    assert!(actions.is_empty());
    expanded.as_array_mut().unwrap().last_mut().unwrap()["name"] = json!("Changed context");
    let (_, actions, _) = traced(
        "Click Details",
        [before.clone(), before.clone()],
        Some("routine"),
        Some(expanded),
    );
    assert!(actions.is_empty());

    let mut changed = before.clone();
    changed[9]["identity"] = json!("replacement");
    let (result, actions, observations) = traced(
        "Click Details",
        [before.clone(), before],
        Some("routine"),
        Some(changed),
    );
    assert_eq!(result["outcome"], "blocked", "{result}");
    assert!(actions.is_empty());
    assert_eq!(observations, [0, 0]);
}

#[test]
fn named_pointer_move_binds_the_initial_observation_and_verifies_a_real_transition() {
    let mut before = keypad("0");
    before[1]["name"] = json!("Details");
    before[1]["pointer_at"] = json!(false);
    let mut after = before.clone();
    after[1]["pointer_at"] = json!(true);
    let (result, actions, observations) = traced(
        "Move the pointer to Details",
        [before, after],
        Some("routine"),
        None,
    );
    assert_eq!(result["outcome"], "verified", "{result}");
    assert_eq!(actions, [json!({"kind":"move","ref":"c3"})]);
    assert_eq!(observations, [0, 0, 1]);
}

#[test]
fn visible_setting_is_answered_from_one_native_observation_without_a_press() {
    let mut controls = keypad("0");
    controls[1] = json!({"identity":"a3","ref":"c3","parent":"a1",
        "role":"AXCheckBox","name":"Show margins","state":1,
        "enabled":true,"actions":["AXPress"],
        "bounds":{"x":20,"y":70,"width":80,"height":50}});
    let (result, actions, observations) =
        traced("Check whether Show margins is on", [controls], None, None);
    assert_eq!(result["switch_state"], "on", "{result}");
    assert!(actions.is_empty());
    assert_eq!(observations, [0]);
}

#[test]
fn named_press_is_delivered_once_without_claiming_a_nearby_readout() {
    let mut before = keypad("0");
    before[9]["name"] = json!("Details");
    let (result, actions) = run("Tap Details", before, keypad("7"), Some("routine"));
    assert_eq!(result["outcome"], "sent", "{result}");
    assert_eq!(result["receipts"][0]["outcome"], "sent");
    assert_eq!(
        actions,
        [json!({"kind":"press","operation":"press_button","ref":"c11"})]
    );
}

#[test]
fn direct_digit_press_proves_the_original_display_changed() {
    for (value, expected) in [("7", "verified"), ("9", "uncertain")] {
        let (result, actions) = run("Click 7", keypad("0"), keypad(value), Some("routine"));
        assert_eq!(result["outcome"], expected, "{result}");
        assert_eq!(actions.len(), 1);
    }
}

#[test]
fn split_outline_navigation_is_separate_from_a_search_field() {
    let mut before = keypad("0");
    before[9]["name"] = json!("Margins");
    before[9]["parent"] = json!("a17");
    for (i, (role, parent)) in [
        ("AXSplitGroup", "a1"),
        ("AXOutline", "a14"),
        ("AXRow", "a15"),
        ("AXCell", "a16"),
        ("AXTextField", "a1"),
    ]
    .iter()
    .enumerate()
    {
        let id = i + 14;
        before.as_array_mut().unwrap().push(json!({
            "role":role,"name":"","parent":parent, "identity":format!("a{id}"),
            "ref":format!("c{id}"),"actions":[],
            "bounds":{"x":10,"y":10,"width":160,"height":100}
        }));
    }
    let mut after = before.clone();
    after.as_array_mut().unwrap().push(json!({
        "identity":"a19","ref":"c19","parent":"a14","role":"AXSwitch","name":"Margins",
        "enabled":true,"state":0,"actions":["AXPress"],
        "bounds":{"x":170,"y":110,"width":60,"height":25}
    }));
    let request = "Click Margins then check Margins";
    let (result, actions) = run(request, before.clone(), after.clone(), Some("routine"));
    assert_eq!(result["switch_state"], "off", "{result}");
    assert_eq!(
        actions,
        [json!({"kind":"press","operation":"press_button","ref":"c11"})]
    );
    for parent in ["a18", "a1"] {
        let mut embedded = before.clone();
        embedded[9]["parent"] = json!(parent);
        let (_, actions) = run(request, embedded, after.clone(), Some("routine"));
        assert!(actions.is_empty());
    }
    let mut consequential = before.clone();
    consequential[9]["name"] = json!("Apply");
    consequential[15]["name"] = json!("Actions");
    consequential[14]["name"] = json!("Erase all data");
    let (_, actions) = run("Click Apply", consequential, after.clone(), Some("routine"));
    assert!(actions.is_empty());
    // A controller can resolve an existing switch's linked label only
    // during inspection. Its identity must actually be new to prove arrival.
    let mut existing = after.clone();
    existing.as_array_mut().unwrap().last_mut().unwrap()["name"] = json!("");
    let (result, actions) = run(request, existing, after.clone(), Some("routine"));
    assert_ne!(result["outcome"], "verified", "{result}");
    assert!(result["switch_state"].is_null());
    assert!(actions.len() <= 1);
    before[12]["parent"] = json!("a18");
    let (_, actions) = run(request, before, after, Some("routine"));
    assert!(actions.is_empty());
}

#[test]
fn explicit_followup_must_appear_before_reading() {
    let mut before = keypad("0");
    before[9]["name"] = json!("Details");
    let mut after = before.clone();
    after[0]["name"] = json!("Width");
    after[0]["value"] = json!("86");
    let request = "Click Details then read Width";
    let (result, actions) = run(request, before.clone(), after.clone(), Some("routine"));
    assert_eq!(result["text"], "Width · 86", "{result}");
    assert_eq!(actions.len(), 1);
    let (result, actions) = run(request, after, before, Some("routine"));
    assert!(actions.is_empty());
    assert_eq!(result["outcome"], "blocked");
}

#[test]
fn clear_requires_a_transition_on_the_original_readout() {
    let (result, actions) = run("Clear value", keypad("27"), keypad("0"), Some("routine"));
    assert_eq!(result["outcome"], "verified", "{result}");
    assert_eq!(
        actions,
        [json!({"kind":"press","operation":"press_button","ref":"c3"})]
    );
    let mut replacement = keypad("0");
    replacement[0]["identity"] = json!("new-display");
    let (result, actions) = run("Clear value", keypad("27"), replacement, Some("routine"));
    assert_eq!(result["outcome"], "uncertain", "{result}");
    assert_eq!(actions.len(), 1);
}

#[test]
fn a_button_with_an_unknown_effect_cannot_run_as_routine_or_continue_a_chain() {
    for (text, decision) in [
        ("Click 7, then click 7", "routine"),
        ("Click 7, then click 7", "approve"),
    ] {
        let (result, actions) = run(text, keypad("0"), keypad("0"), Some(decision));
        assert_eq!(result["outcome"], "blocked", "{result}");
        assert!(actions.is_empty());
    }
    // Standard AXPress cannot express the destination, content or scope
    // of consequential operations, even with a nominal confirmation.
    for name in [
        "Delete all",
        "Send",
        "Approve payment",
        "OK",
        "Allow",
        "Call",
    ] {
        let mut controls = keypad("0");
        controls[1]["name"] = json!(name);
        let (result, actions) = run(
            &format!("Click {name}"),
            controls,
            keypad("0"),
            Some("routine"),
        );
        assert_eq!(result["outcome"], "blocked", "{result}");
        assert!(actions.is_empty());
    }
}

#[test]
fn ordinary_local_draft_uses_only_routine_token_and_independent_readback() {
    let (result, actions) = run(
        "Type Sample paragraph",
        editor("empty"),
        editor("matched"),
        Some("routine"),
    );
    assert_eq!(result["outcome"], "verified", "{result}");
    assert_eq!(
        actions,
        [json!({"kind":"fill_editor","ref":"c3","value":"Sample paragraph"})]
    );
    let mut stale = editor("matched");
    stale[1]["identity"] = json!("a9");
    let (result, actions) = run(
        "Type Sample paragraph",
        editor("empty"),
        stale,
        Some("routine"),
    );
    assert_eq!(result["outcome"], "uncertain", "{result}");
    assert_eq!(actions.len(), 1);
}

#[test]
fn routine_token_cannot_authorize_a_protected_field_or_overwrite() {
    for (key, value, decision) in [
        ("secure", json!(true), "approve"),
        ("role", json!("AXTextField"), "approve"),
        ("focused", json!(false), "approve"),
        ("editor_status", json!("occupied"), "approve"),
        ("editor_status", json!("occupied"), "routine"),
    ] {
        let mut before = editor("empty");
        before[1][key] = value;
        let (result, actions) = run(
            "Type Sample paragraph",
            before,
            editor("matched"),
            Some(decision),
        );
        assert!(actions.is_empty(), "{key}: {result}");
        assert_eq!(result["outcome"], "blocked", "{key}: {result}");
    }
}

#[test]
fn fresh_expression_requires_all_prefixes_and_rejects_an_unrelated_history() {
    fn surface(value: &str) -> Value {
        let mut nodes = keypad(value);
        nodes[1]["name"] = json!("All Clear");
        for (i, label) in ["Multiply", "Equals"].into_iter().enumerate() {
            let mut key = nodes[1].clone();
            key["identity"] = json!(format!("op{i}"));
            key["ref"] = json!(format!("c{}", 14 + i));
            key["name"] = json!(label);
            key["bounds"]["x"] = json!(20 + 90 * i);
            key["bounds"]["y"] = json!(270);
            nodes.as_array_mut().unwrap().push(key);
        }
        let mut history = nodes[0].clone();
        history["identity"] = json!("previous");
        history["ref"] = json!("c16");
        history["name"] = json!("History");
        history["value"] = json!("6 + 7");
        history["bounds"]["x"] = json!(265);
        nodes.as_array_mut().unwrap().push(history);
        nodes
    }
    let request = "Calculate forty times thirty";
    let values = ["13", "0", "4", "40", "40 ×", "40 × 3", "40 × 30", "1,200"];
    let (result, actions) = sequence(request, values.map(surface), Some("routine"));
    assert_eq!(result["text"], "Result is 1200.", "{result}");
    assert_eq!(result["outcome"], "verified");
    assert_eq!(actions.len(), 7);
    let (failed, actions) = sequence(
        request,
        ["13", "0", "4", "45"].map(surface),
        Some("routine"),
    );
    assert_eq!(failed["outcome"], "uncertain", "{failed}");
    assert_eq!(actions.len(), 3);
}
