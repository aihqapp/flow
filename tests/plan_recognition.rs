//! Real local recognition over synthetic UI. No windows or model service.
#![cfg(all(feature = "computer-plans", target_os = "macos"))]

#[path = "../src/visual.rs"]
mod visual;

use std::{
    process::Command,
    time::{Duration, Instant},
};

#[test]
fn on_device_labels_and_coordinate_mapping() {
    let work = tempfile::tempdir().unwrap();
    let generator = work.path().join("labels");
    assert!(
        Command::new("/usr/bin/swiftc")
            .args([
                "-swift-version",
                "5",
                "desktop/tests/LabelCrops.swift",
                "-o"
            ])
            .arg(&generator)
            .status()
            .unwrap()
            .success()
    );
    let mut samples = Vec::new();
    let mut cold = Duration::ZERO;
    let mut correct = 0;
    let mut abstentions = 0;
    let mut wrong = 0;
    let mut crops = Vec::new();
    // Measure OCR and coordinate mapping independently of the executor.
    // A correct but late label does not qualify for an action.
    let scenes = [
        ("Settings", 1, 16, 38),
        ("Notifications", 2, 132, 84),
        ("Appearance", 1, 192, 74),
        ("Storage", 2, 34, 54),
        ("Updates", 1, 116, 42),
        ("Privacy", 2, 61, 95),
    ];
    for (index, (text, scale, x, y)) in scenes.into_iter().enumerate() {
        let crop = Command::new(&generator)
            .args([text, &scale.to_string(), &x.to_string(), &y.to_string()])
            .output()
            .unwrap();
        assert!(crop.status.success());
        assert!(visual::labels(&crop.stdout, Instant::now()).is_err());
        let start = Instant::now();
        // Report cold model initialization separately. This exercises the
        // recognizer on its own, without any input or dispatch authority.
        let detected = visual::labels(&crop.stdout, start + Duration::from_secs(45));
        let latency = start.elapsed();
        crops.push((text, crop.stdout));
        if index == 0 {
            cold = latency;
        } else {
            samples.push(latency);
        }
        let Ok(labels) = detected else {
            abstentions += 1;
            continue;
        };
        if labels.is_empty() {
            abstentions += 1;
            continue;
        }
        let [left, top, width, height] = labels[0].bounds;
        let [cx, cy]: [f64; 2] = serde_json::from_slice(&crop.stderr).unwrap();
        let inside = (left..left + width).contains(&cx) && (top..top + height).contains(&cy);
        if labels.len() == 1 && labels[0].text == text && inside {
            correct += 1;
        } else {
            wrong += 1;
        }
    }
    samples.sort_unstable();
    let over_budget = std::iter::once(cold)
        .chain(samples.iter().copied())
        .filter(|d| *d > Duration::from_millis(150))
        .count();
    println!(
        "Synthetic Vision OCR: {correct} correct, {abstentions} abstentions, {wrong} wrong, {over_budget} over 150 ms, cold {cold:?}, warm median {:?}, warm max {:?}",
        samples[2], samples[4]
    );
    assert_eq!(correct, scenes.len());
    // Keep the independent cold measurement above. Also exercise the
    // production synthetic calibration and its chosen mode on new requests.
    assert!(visual::prepare(Instant::now(), || Ok(())).is_err());
    let mut checks = 0;
    visual::prepare(Instant::now() + visual::PREPARATION, || {
        checks += 1;
        Ok(())
    })
    .unwrap();
    assert!(checks > 0);
    visual::prepare(Instant::now() + visual::PREPARATION, || {
        panic!("prepared twice")
    })
    .unwrap();
    assert!(visual::prepare(Instant::now(), || Ok(())).is_err());
    for (expected, pixels) in crops {
        let labels = visual::labels(&pixels, Instant::now() + Duration::from_secs(3)).unwrap();
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].text, expected);
    }
    for (case, expected) in [
        ("outline", 1),
        ("pair", 2),
        ("solid", 0),
        ("ellipse", 0),
        ("gap", 0),
    ] {
        let image = Command::new(&generator)
            .args([&format!("symbol-{case}"), "1", "65", "52"])
            .output()
            .unwrap();
        assert!(image.status.success());
        let detected =
            visual::toolbar_fixture(&image.stdout, Instant::now() + Duration::from_secs(3))
                .unwrap();
        let outlines = detected
            .iter()
            .filter(|label| label.icon && label.text == "Rectangle")
            .count();
        assert_eq!(outlines, expected, "{case} candidates");
    }
}
