
#[cfg(windows)]
impl TranscriptionEngine {
    pub(crate) fn finish_with_recovery(
        &self,
        stream: Option<LiveStream>,
        pause_chunks: Option<PauseChunks>,
        clip: Vec<f32>,
        mut ocr: crate::dictation::ocr_capture::OcrCapture,
        recovery: crate::dictation::flow_recovery::Recovery,
    ) -> Result<PendingTranscript> {
        self.finish_with_chunks(
            stream,
            pause_chunks,
            clip,
            Box::new(move |model, clip| {
                crate::dictation::ocr_capture::with_ocr_prompt(Some(&mut ocr), |prompt| {
                    if model.model_id()
                        != crate::transcription::models::TranscriptionModelId::ParakeetUnifiedEnglish
                    {
                        return Err("dictation model changed during recovery".into());
                    }
                    recovery
                        .decode(clip, |audio| model.transcribe_with_language(&audio))
                        .map_err(|error| format!("{error:#}"))
                        .map(|mut heard| {
                            heard.ocr_prompt = prompt.map(str::to_owned);
                            heard
                        })
                })
            }),
        )
    }
}
