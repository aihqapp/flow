#!/bin/bash
# Run the affected engine tests with the same staged patches and Swift bridge
# as the signed Mac desktop. No running app, provider or microphone is needed.
set -euo pipefail
cd "$(dirname "$0")/.."
umask 077
work=$(mktemp -d "${TMPDIR:-/tmp}/flow-staged-tests.XXXXXXXX")
trap 'rm -r "$work"' EXIT
out=${CARGO_TARGET_DIR:-target}/engine
mkdir -p "$out" "$work"/{home,engine,data,tmp}
out=$(cd "$out" && pwd -P)
integration/stage.sh "$work/source" >&2
bin=$(integration/build.sh "$work/source" "$out" --test)
cd "$work/source"
unset HEX_UPDATE_GOLDENS HEX_UPDATE_LABS_JSON HEX_CAPSULE_UNDO_S
export HOME="$work/home" CFFIXED_USER_HOME="$work/home" TMPDIR="$work/tmp/"
export FLOW_ENGINE_DIR="$work/engine" FLOW_DATA_DIR="$work/data"
"$bin" dictation::voice_chat:: speech_detector::flow_vad:: dictation::continuous:: dictation::flow_recovery:: dictation_recovery_ continuous_dictation_ \
    flow_header flow_cli_routes flow_grill_me flow_hands_free the_progress_line_names_the_writer_the_generator_picks flow_home flow_accuracy flow_metrics flow_sidebar_ flow_pin_ macos_hover_lock_ classic_indicator_lab_gates_ pin_hint dictation::modes::output::tests screenshots::save:: \
    modes_add_select_and_delete mode_applications_refuse mode_transformations_add mode_corrections_and_names \
    flow_writing_styles flow_panes flow_prompts rune_ui::output::tests output_fixes_show output_keeps_ output_shows_the_style_row the_style_menu_shows \
    output_agent_card hungarian_output a_static_output_example the_trust_prompt \
    paste::return_to_app::tests return_to_app_lab_switches_on_and_off \
    labs::tests::every_feature_is_off_by_default_and_round_trips labs::web::tests:: \
    every_lab_card_string_has_every_language every_labs_feature_has_a_matching_bool_cli_key \
    the_sidebar_says_which_pane_shows_and_switches_through_accessibility \
    every_settings_row_can_be_found_by_its_title_and_section indexed_settings_focus_their_own_control_without_saving \
    the_sidebar_field_takes_command_f_and_its_results_replace_the_navigation \
    meeting_hold_preview_yields_to_navigation_and_returns_on_resize \
    the_footer_refresh_button_is_named \
    screenshot_thumbnail::editor:: capture_capsule:: --test-threads=1
if [[ ${FLOW_TEST_VAD:-} == 1 ]]; then
    : "${HEX_VAD_MODEL:?Set HEX_VAD_MODEL to the installed Silero GGUF}"
    mkdir -p "$FLOW_ENGINE_DIR/models"
    cp "$HEX_VAD_MODEL" "$FLOW_ENGINE_DIR/models/silero-vad-v6.2-F32.gguf"
    "$bin" speech_detector::flow_vad:: --ignored --test-threads=1
fi
if [[ ${FLOW_TEST_CONTINUOUS:-} == 1 ]]; then
    : "${HEX_STREAM_MODEL:?Set HEX_STREAM_MODEL to the local Unified English GGUF}"
    : "${HEX_STREAM_WAV:?Set HEX_STREAM_WAV to a synthetic 16 kHz mono PCM16 speech fixture}"
    "$bin" two_real_pauses_insert_before_stop --ignored --test-threads=1
fi
