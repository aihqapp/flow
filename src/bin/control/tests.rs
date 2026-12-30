use super::*;

#[test]
fn invalid_targets_never_default_to_frontmost() {
    for n in [
        json!(0),
        json!(-1),
        json!("1"),
        json!(null),
        json!(4294967296u64),
    ] {
        assert!(pid(&json!({"pid":n})).is_err());
        assert!(window_id(&json!({"window_id":n})).is_err());
    }
    assert!(pid(&json!({})).is_err());
    assert!(window_id(&json!({})).is_err());
    assert!(pid(&json!({"pid":2147483648u32})).is_err());
}

#[test]
fn checked_cf_strings_preserve_unicode_and_refuse_wrong_types() {
    let v = cf::Object::string("hello 🎵");
    assert_eq!(v.text().as_deref(), Some("hello 🎵"));
    assert!(v.integer().is_none());
    assert!(v.entries().is_none());
    assert!(cf::Object::string(&"x".repeat(1025)).text().is_none());
}

#[test]
fn identities_follow_equal_objects_across_reordering_but_not_replacement() {
    let mut ids = Identities::default();
    let outline = |names: [&str; 3]| names.map(cf::Object::string);
    let before = ids.update(&outline(["first", "second", "field"]));
    let after = ids.update(&outline(["second", "first", "replacement"]));
    assert_eq!(before[0], after[1]);
    assert_eq!(before[1], after[0]);
    assert_ne!(before[2], after[2]);
    // After disappearance, even an equal object requires a new review.
    let again = ids.update(&outline(["first", "second", "field"]));
    assert_ne!(before[2], again[2]);
}

use std::{
    process::{Child, Command, Stdio},
    time::Duration,
};

struct Practice(Child);
impl Drop for Practice {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

// Never use the frontmost application or another process's Practice instance.
fn practice(secure: bool, test: impl FnOnce(&mut Session, i32, u32, Value)) {
    let mut session = Session::default();
    assert!(ax::trusted());
    assert!(!windows::unavailable(), "Unlock your Mac to run live tests");
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("Practice.swift");
    let binary = folder.path().join("Practice");
    let mut code = include_str!("../../../desktop/Practice/Practice.swift").to_owned();
    if secure {
        code = code.replace("let note = NSTextField()", "let note = NSSecureTextField()")
    }
    std::fs::write(&source, code).unwrap();
    assert!(
        Command::new("/usr/bin/swiftc")
            .arg("-parse-as-library")
            .arg(source)
            .arg("-o")
            .arg(&binary)
            .status()
            .unwrap()
            .success()
    );
    let mut fixture = Practice(Command::new(binary).stdin(Stdio::piped()).spawn().unwrap());
    let pid = fixture.0.id() as i32;
    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(50));
        assert!(fixture.0.try_wait().unwrap().is_none());
        if let Ok(view) = session.request(&json!({"cmd":"ax_snapshot","pid":pid})) {
            let id = window_id(&view["front_window"]).unwrap();
            test(&mut session, pid, id, view);
            return;
        }
    }
    panic!("Practice did not become available")
}

#[test]
#[ignore = "requires macOS Accessibility and Swift, launches a disposable Practice fixture"]
fn protected_field_is_redacted_and_blocks_capture_and_edit() {
    practice(true, |session, pid, id, view| {
        let secure = view["outline"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["secure"] == true)
            .unwrap();
        assert_eq!(secure["name"], "");
        assert_eq!(secure["value"], "");
        assert_eq!(secure["enabled"], false);
        assert_eq!(
            session.request(&json!({"cmd":"capture","pid":pid,"window_id":id})),
            Err("unsafe_capture")
        );
        session
            .request(&json!({"cmd":"ax_snapshot","pid":pid}))
            .unwrap();
        assert_eq!(session.request(&json!({"cmd":"act","pid":pid,"window_id":id,"action":{"kind":"set_value","ref":secure["ref"],"text":"test"}})),Err("secure_field"));
    })
}

#[test]
#[ignore = "requires macOS Accessibility, Screen Recording and Swift, captures only disposable Practice"]
fn capture_and_one_shot_references_stay_with_practice() {
    practice(false, |session, pid, id, view| {
        let snapshot = json!({"cmd":"ax_snapshot","pid":pid,"window_id":id});
        let capture = json!({"cmd":"capture","pid":pid,"window_id":id});
        let mut input = json!(crate::takeover::InputStamp::now());
        input[0] = json!((input[0].as_u64().unwrap() as u32).wrapping_sub(1));
        assert_eq!(
            session.request(&json!({"cmd":"act","input":input,"pid":pid,"window_id":id,"action":{"kind":"focus"}})),
            Err("manual_takeover")
        );
        session.request(&snapshot).unwrap();
        let image = session.request(&capture).unwrap();
        assert!(image["png"].as_str().unwrap().starts_with("iVBORw0KGgo"));
        assert_eq!(
            image["width"].as_u64().unwrap() as f64,
            view["front_window"]["bounds"]["width"].as_f64().unwrap()
        );
        let mut short = snapshot.clone();
        short["max_nodes"] = json!(1);
        assert_eq!(session.request(&short).unwrap()["truncated"], true);
        assert_eq!(session.request(&capture), Err("unsafe_capture"));
        session.request(&short).unwrap();
        assert_eq!(
            session
                .request(&json!({"cmd":"act","pid":pid,"window_id":id,"action":{"kind":"focus"}})),
            Err("incomplete_outline")
        );
        let view = session.request(&snapshot).unwrap();
        let blue = view["outline"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["name"] == "Blue")
            .unwrap();
        let mut press = json!({"cmd":"ax_press","pid":pid,"window_id":id+1,"ref":blue["ref"]});
        assert_eq!(session.request(&press), Err("wrong_target"));
        press["window_id"] = json!(id);
        assert_eq!(session.request(&press), Err("snapshot_required"));
        session.request(&snapshot).unwrap();
        assert_eq!(session.request(&press).unwrap()["dispatched"], true);
        assert_eq!(session.request(&press), Err("snapshot_required"));
        std::thread::sleep(Duration::from_millis(300));
        let view = session.request(&snapshot).unwrap();
        assert!(
            view["outline"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n["name"] == "Button presses" && n["value"] == "1")
        );
    })
}

#[test]
#[ignore = "requires macOS Accessibility and Swift, edits only a disposable Practice fixture"]
fn field_identity_survives_an_edit_and_sensitive_text_blocks_capture() {
    practice(false, |session, pid, id, view| {
        let note = view["outline"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["name"] == "Note")
            .unwrap();
        assert!(!note["identity"].as_str().unwrap().is_empty());
        let edit = json!({"cmd":"act","pid":pid,"window_id":id,"action":{"kind":"set_value","ref":note["ref"],"text":"password:"}});
        assert_eq!(session.request(&edit).unwrap()["dispatched"], true);
        assert_eq!(session.request(&edit), Err("snapshot_required"));
        let after = session
            .request(&json!({"cmd":"ax_snapshot","pid":pid,"window_id":id}))
            .unwrap();
        assert!(
            after["outline"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n["identity"] == note["identity"] && n["value"] == "password:")
        );
        let capture = json!({"cmd":"capture","pid":pid,"window_id":id});
        assert_eq!(session.request(&capture), Err("unsafe_capture"));
    });
}

#[cfg(feature = "computer-plans")]
#[test]
fn temporary_cell_children_are_read_early_but_keep_their_original_breadth_first_slots() {
    for limit in [1, 3, 4, 6, 7] {
        let mut reads = Vec::new();
        let mut out = Vec::new();
        let truncated = walk_outline(
            0,
            limit,
            |&id, index, _| {
                assert_eq!(id, index);
                if id == 3 {
                    assert!(
                        !reads.contains(&2),
                        "the next cell invalidates the previous child"
                    );
                }
                reads.push(id);
                let children = match id {
                    0 => vec![1, 2],
                    1 => vec![3],
                    2 => vec![4],
                    3 => vec![5],
                    _ => vec![],
                };
                Ok((id == 1 || id == 2, id, children))
            },
            |id, parent, value| out.push((id, parent, value)),
        )
        .unwrap();
        assert_eq!(
            out,
            [
                (0, None, 0),
                (1, Some(0), 1),
                (2, Some(0), 2),
                (3, Some(1), 3),
                (4, Some(2), 4),
                (5, Some(3), 5)
            ][..limit.min(6)]
        );
        assert_eq!(truncated, limit < 6);
        assert_eq!(reads.len(), limit.min(6));
    }
}

#[test]
fn inspection_counts_foreign_children_and_never_ignores_unreadable_owners() {
    let owner = |pid: &i32| {
        if *pid > 0 {
            Ok(*pid)
        } else {
            Err("target_changed")
        }
    };
    let mut remaining = 3;
    assert_eq!(
        local_children(vec![42, 7, 42], &mut remaining, 42, owner),
        Ok(vec![42, 42])
    );
    assert_eq!(remaining, 0);
    assert!(local_children(vec![7], &mut remaining, 42, owner).is_err());
    let mut budget = 3;
    assert!(local_children(vec![42, -1], &mut budget, 42, owner).is_err());
}

#[cfg(feature = "computer-plans")]
#[test]
fn switch_labels_require_exactly_one_safe_linked_static_text() {
    let node = || Node {
        reference: "c1".into(),
        role: "AXStaticText".into(),
        subrole: String::new(),
        name: "Audio".into(),
        value: "Audio".into(),
        enabled: true,
        focused: false,
        hidden: false,
        secure: false,
        identifier: String::new(),
        incomplete_text: false,
        bounds: None,
    };
    assert_eq!(linked_switch_title(&[node()], &[1], &1), Some("Audio"));
    assert_eq!(linked_switch_title(&[node()], &[1], &2), None);
    assert_eq!(linked_switch_title(&[node(), node()], &[1, 1], &1), None);
    for invalid in [
        Node {
            role: "AXTextField".into(),
            ..node()
        },
        Node {
            secure: true,
            ..node()
        },
        Node {
            incomplete_text: true,
            ..node()
        },
        Node {
            hidden: true,
            ..node()
        },
        Node {
            value: "Unrelated".into(),
            ..node()
        },
    ] {
        assert_eq!(linked_switch_title(&[invalid], &[1], &1), None);
    }
}
