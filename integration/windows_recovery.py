"""Stage the Windows integration for Flow's local dictation recovery Lab."""

from pathlib import Path

from native import replace


def stage(dest):
    src = dest / "src"
    lab = "DictationRecovery"
    key = "dictation_recovery"
    title = "Dictation recovery"
    summary = "Retry quiet or empty dictations with Parakeet Unified English. Recovered text may be incomplete."
    for path, before, addition in (
        ("app_settings/labs.rs", "    /// Live text with a shorter lookahead", f"    /// Retry quiet or empty dictations locally.\n    pub {key}: bool,"),
        ("app_settings/labs.rs", "            faster_live_text: false,", f"            {key}: false,"),
        ("control/settings/registry.rs", '    key(\n        "labs.faster_live_text",', f'    key("labs.{key}", Kind::Bool, "{summary}"),'),
        ("labs/feature.rs", "    FasterLiveText =>", f'    {lab} => labs({key}), "dictation-recovery", Dictation, Everyone, WINDOWS, 20270101;'),
        ("labs/card.rs", '            Self::FasterLiveText => "Faster live text",', f'            Self::{lab} => "{title}",'),
        ("labs/card.rs", "            Self::FasterLiveText => {", f'            Self::{lab} => "{summary}",'),
        ("labs/description.rs", "            Self::FasterLiveText => {", f"            Self::{lab} => self.summary(),"),
        ("rune_ui/labs.rs", "    rows.push(row(Feature::FasterLiveText, None));", f"    if caps.os == super::platform::Os::Windows {{\n        rows.push(row(Feature::{lab}, None));\n    }}"),
        ("rune_ui/labs/keys.rs", "        Feature::FasterLiveText =>", f'        Feature::{lab} => "lab-dictation-recovery",'),
    ):
        replace(src / path, before, addition + "\n" + before)
    settings = src / "app_settings/labs.rs"
    with settings.open("a", encoding="utf-8", newline="\n") as tests:
        tests.write("""
#[cfg(test)]
#[test]
fn dictation_recovery_defaults_off_and_round_trips() {
    let mut labs: LabsSettings = serde_json::from_str(r#"{"live_text":true}"#).unwrap();
    assert!(!labs.dictation_recovery);
    labs.dictation_recovery = true;
    let saved = serde_json::to_string(&labs).unwrap();
    let restored: LabsSettings = serde_json::from_str(&saved).unwrap();
    assert!(restored.dictation_recovery);
    assert!(restored.live_text);
}
""")
    gates = src / "labs/gates.rs"
    replace(
        gates,
        "/// A shorter lookahead for live text",
        f"/// Retry quiet or empty ordinary dictations locally.\n"
        f"pub fn {key}() -> bool {{\n    feature_on(Feature::{lab})\n}}\n\n"
        "/// A shorter lookahead for live text",
    )

    recovery = Path(__file__).with_name("flow_recovery.rs").read_text(encoding="utf-8")
    recovery = recovery.replace("ordinary: bool)", "eligible: bool)")
    recovery = recovery.replace("if !ordinary", "if !eligible")
    recovery = recovery.replace("            || self.continuous.is_some()\n", "")
    recovery = recovery.replace(
        "            || crate::app_settings::transcription_selection().1.model\n"
        "                != TranscriptionModelId::ParakeetUnifiedEnglish\n",
        "",
    )
    recovery = recovery.replace(
        "model.model_id() != Some(TranscriptionModelId::ParakeetUnifiedEnglish)",
        "model.model_id() != TranscriptionModelId::ParakeetUnifiedEnglish",
    ).replace(
        "                let transcriber = model.active()?;\n"
        "                retry_blank(audio, |s| transcriber.transcribe_with_language(s))",
        "                retry_blank(audio, |s| model.transcribe_with_language(&s))",
    )
    recovery = recovery.replace(
        "impl Recovery {",
        "impl Recovery {\n    pub(crate) fn requires_quiet_decode(&self) -> bool {\n"
        "        matches!(self.mode, Mode::Quiet(_))\n    }\n",
    )
    (src / "dictation/flow_recovery.rs").write_text(recovery, encoding="utf-8", newline="\n")
    dictation = src / "dictation.rs"
    for old, new in (
        ("pub(crate) mod config;", 'pub(crate) mod config;\n#[cfg(windows)]\npub(crate) mod flow_recovery;'),
        ("pub struct DictationClip {", "pub struct DictationClip {\n    #[cfg(windows)]\n    pub(crate) recovery: Option<flow_recovery::Recovery>,"),
        ("fn from_pcm(samples: Vec<f32>) -> Self {\n        Self {", "fn from_pcm(samples: Vec<f32>) -> Self {\n        Self {\n            #[cfg(windows)]\n            recovery: None,"),
        ("Finish::Transcribe(DictationClip {", "Finish::Transcribe(DictationClip {\n            #[cfg(windows)]\n            recovery: None,"),
    ):
        replace(dictation, old, new)

    finish = src / "windows/dictation/finish.rs"
    replace(finish, "engine: &TranscriptionEngine,", "engine: &Arc<TranscriptionEngine>,")
    replace(finish, "    match capture.finish_with_tail(ended_at, tail) {", """    let eligible = print.is_none()
        && engine.held_selection()
            .unwrap_or_else(|| crate::app_settings::transcription_selection().1).model
            == crate::transcription::models::TranscriptionModelId::ParakeetUnifiedEnglish;
    let mut finish = capture.finish_with_tail(ended_at, tail);
    let admitted = match &mut finish {
        Finish::Transcribe(clip) => clip.admit_dictation(eligible),
        Finish::Discard => false,
    };
    match finish {""")
    replace(finish, "Finish::Transcribe(clip) if clip.is_near_silent()", "Finish::Transcribe(clip) if !admitted")
    replace(finish, "    let audio_ms = clip.duration_ms();", "    let recovery = clip.recovery.take();\n    let allow_yolo = recovery.is_none() && job.by_shortcut;\n    let audio_ms = clip.duration_ms();")
    replace(finish, "    let recording = crate::history::Recording::keep(&samples);", """    let blank_retry = recovery.as_ref().and_then(|plan| plan.blank_retry(engine, &samples));
    let recording = crate::history::Recording::keep(&samples);
    let transcript = match recovery.filter(|plan| plan.requires_quiet_decode()) {
        Some(plan) => engine.finish_with_recovery(stream, pause_chunks, samples, job.ocr, plan)?,
        None => engine.finish_with_ocr(stream, pause_chunks, samples, job.ocr)?,
    };""")
    replace(finish, "        transcript: engine.finish_with_ocr(stream, pause_chunks, samples, job.ocr)?,", "        transcript,\n        blank_retry,")
    replace(finish, "        by_shortcut: job.by_shortcut,", "        allow_yolo,")

    host = src / "windows/dictation.rs"
    replace(host, "struct Job {", "struct Job {\n    blank_retry: Option<crate::dictation::flow_recovery::BlankRetry>,")
    replace(host, "    by_shortcut: bool,", "    allow_yolo: bool,")
    output = src / "windows/dictation/output.rs"
    replace(output, "        transcribed.text", """        match job.blank_retry.take() {
            Some(retry) => retry.finish(transcribed.text),
            None => transcribed.text,
        }""")
    replace(output, "allow_yolo: job.by_shortcut,", "allow_yolo: job.allow_yolo,")

    ocr = src / "transcription/engine/ocr.rs"
    with ocr.open("a", encoding="utf-8", newline="\n") as output:
        output.write(Path(__file__).with_name("windows_recovery_ocr.rs").read_text(encoding="utf-8"))
