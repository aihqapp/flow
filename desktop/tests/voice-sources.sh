# Source after creating the test's isolated work directory.
desktop/kanti/build.sh "$work"
kanti_flags=(-import-objc-header desktop/kanti/engine/kt.h "$work/libkanti.a")
voice_sources=(
    "${kanti_flags[@]}"
    desktop/tests/PlanFixture.swift
    desktop/{Bridge,AIProvider,Targets,FlowTask,TaskPlan,Design,AskMarkdown,AskSpeaker,Grill}.swift
    desktop/{ComputerSpeech,ContinuousListener}.swift
    desktop/{VoiceReply,ConversationMic,VoiceModel,SettingsSheet,ReplyVoice,ReplySpeechOutput,KantiSpeech}.swift
)
