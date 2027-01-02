import Foundation

// Each installation only writes its own Drive file. A revision records which
// edits it has seen for this key. An absent value is an intentional deletion.
struct PreferenceChange: Codable, Equatable {
  var value: Preference?
  var seen: [String: Int]

  func includes(_ other: Self) -> Bool {
    other.seen.allSatisfy { seen[$0, default: 0] >= $1 }
  }

  static func clocks(_ versions: [Self]) -> [String: Int] {
    var result: [String: Int] = [:]
    for version in versions { result.merge(version.seen, uniquingKeysWith: max) }
    return result
  }
}

typealias Preferences = [String: Preference]
typealias Revisions = [String: PreferenceChange]

// Only aggregate measurements cross the account boundary. A source is stable
// across checkpoint recovery so the same installation is never summed twice.
struct UsageTotals: Codable, Equatable {
  var words: UInt64 = 0
  var dictations: UInt64 = 0
  var audioMs: UInt64 = 0
}

// One immutable snapshot per linked account. Every replica can carry the
// same snapshot for recovery, independently of its own usage source.
struct OldFlowTotals: Codable, Equatable {
  let words: UInt64
  let audioMs: UInt64

  func validate() throws {
    guard (1...1_000_000_000_000).contains(words),
      (1...100_000_000_000_000).contains(audioMs)
    else { throw TransferError.invalid }
  }
}

struct AccuracyResult: Codable, Equatable {
  let percent: Int
  let measuredAt: UInt64  // milliseconds since the Unix epoch
}

struct UsageReplica: Codable, Equatable {
  var source = UUID().uuidString
  var total = UsageTotals()
  var day: Int64 = 0  // local calendar day since the Unix epoch
  var today = UsageTotals()
  var accuracy: AccuracyResult? = nil

  func validate() throws {
    // Leave room to sum all 64 Drive records and convert words to typing time.
    guard UUID(uuidString: source)?.uuidString == source,
      total.words <= 1_000_000_000_000, total.dictations <= 1_000_000_000_000,
      total.audioMs <= 100_000_000_000_000, (0...2_932_896).contains(day),
      today.words <= total.words, today.dictations <= total.dictations,
      today.audioMs <= total.audioMs
    else { throw TransferError.invalid }
    if let accuracy {
      guard (0...100).contains(accuracy.percent),
        (1...253_402_300_799_999).contains(accuracy.measuredAt)
      else { throw TransferError.invalid }
    }
  }
}

struct SyncReplica: Codable, Equatable {
  var format = 2
  let device: String
  var edits: Revisions = [:]
  var deviceLabs: [String]? = nil
  var usage: UsageReplica? = nil
  var oldFlowV1: OldFlowTotals? = nil

  func validate() throws {
    try oldFlowV1?.validate()
    try usage?.validate()
    guard format == 2, UUID(uuidString: device) != nil, edits.count <= 4096 else {
      throw TransferError.invalid
    }
    guard (deviceLabs ?? []).count <= 256,
      (deviceLabs ?? []).allSatisfy({
        $0.range(of: "^labs[.][a-z_0-9]{1,80}$", options: .regularExpression) != nil
      })
    else { throw TransferError.invalid }
    for (key, edit) in edits {
      guard edit.seen[device] != nil, edit.seen.count <= 128,
        edit.seen.allSatisfy({ UUID(uuidString: $0) != nil && (1...1_000_000_000).contains($1) }),
        edit.value?.valid(key) ?? PortableProfile.removable(key)
      else { throw TransferError.invalid }
    }
  }
}

struct SyncPlan {
  enum Resolution { case local, cloud }
  var values: Preferences = [:]
  var baseline: Revisions = [:]
  var outgoing: SyncReplica
  var conflicts: [String] = []
  var publish = false

  static func build(
    device: String, local: Preferences, base: Revisions, replicas: [SyncReplica],
    resolve: Resolution? = nil
  ) throws -> SyncPlan {
    guard Set(replicas.map(\.device)).count == replicas.count else { throw TransferError.conflict }
    var versions: [String: [PreferenceChange]] = [:]
    for copy in replicas.sorted(by: { $0.device < $1.device }) {
      try copy.validate()
      for (key, edit) in copy.edits { versions[key, default: []].append(edit) }
    }
    let mine = replicas.first { $0.device == device } ?? SyncReplica(device: device)
    var plan = SyncPlan(outgoing: mine)
    // Resolve individual modes before ordering the survivors.
    var keys = Set(local.keys).union(versions.keys).union(base.keys)
    keys.remove("modeOrder")
    for key in keys.sorted() + ["modeOrder"] {
      let prior = base[key]
      let here = local[key]
      // Unavailable, managed and unsupported fields must never propagate as deletions.
      if (key.hasPrefix("mode/") && local["modeOrder"] == nil)
        || (here == nil && !PortableProfile.removable(key))
      {
        plan.baseline[key] = prior
        continue
      }
      let all = versions[key] ?? []
      let latest = all.filter { candidate in
        !all.contains { $0.includes(candidate) && !candidate.includes($0) }
      }
      if latest.isEmpty && prior != nil { throw TransferError.conflict }
      let cloud = latest.first?.value
      let divergent = latest.contains { $0.value != cloud }
      // On a linked Mac a new named item is an edit, even if another Mac
      // has already published an item with that name since our last sync.
      let created = here != nil && !base.isEmpty && PortableProfile.removable(key)
      let localEdit = prior.map { $0.value != here } ?? (created || (latest.isEmpty && here != nil))
      let remoteEdit =
        prior.map { previous in latest.contains { !previous.includes($0) } } ?? !latest.isEmpty
      let conflicting = divergent || (localEdit && remoteEdit && here != cloud)
      var value = cloud
      var write = false
      if conflicting {
        guard let resolve else {
          plan.conflicts.append(key)
          continue
        }
        if resolve == .local {
          value = here
        } else {
          // Select the other revision before reading its optional value. A
          // deliberate deletion must not fall back to the local contents.
          let other = latest.first { $0 != mine.edits[key] && $0.value != here }
          value = (other ?? latest.first)?.value
        }
        write = true
      } else if localEdit && (latest.isEmpty || cloud != here) {
        value = here
        write = true
      }
      if key == "modeOrder", plan.conflicts.isEmpty,
        case .list(let selected) = value, case .list(let localOrder) = here
      {
        guard Set(selected).count == selected.count else { throw TransferError.invalid }
        var remaining = Set(plan.values.compactMap { key, preference -> String? in
          guard key.hasPrefix("mode/"), case .mode(let mode) = preference else { return nil }
          return mode.name
        })
        // Keep local-only rules in priority order after the chosen list.
        // Only older replicas with no ordering information need a sorted fallback.
        let ordered = (selected + localOrder).filter { remaining.remove($0) != nil }
        let merged = ordered + remaining.sorted()
        if merged != selected {
          value = .list(merged)
          write = true
        }
      }
      var seen = PreferenceChange.clocks(latest)
      if write {
        seen[device, default: 0] += 1
        plan.outgoing.edits[key] = PreferenceChange(value: value, seen: seen)
        plan.publish = true
      }
      plan.baseline[key] = PreferenceChange(value: value, seen: seen)
      plan.values[key] = value
    }
    try plan.outgoing.validate()
    return plan
  }
}

enum Preference: Codable, Equatable {
  case flag(Bool)
  case choice(String)
  case number(Double)
  case list([String])
  case mode(PortableMode)
  case unset
  func valid(_ key: String) -> Bool {
    if key.hasPrefix("prompt/") {
      let name = String(key.dropFirst(7))
      guard case .choice(let body) = self else { return false }
      return !name.isEmpty && name.count <= 48
        && !name.contains(where: { $0.isNewline || $0.asciiValue == 0 })
        && !body.isEmpty && body.utf8.count <= 8192
    }
    switch self {
    case .flag: return PortableProfile.flags.contains(key)
    case .choice(let text):
      return PortableProfile.text.contains(key) && text.utf8.count <= 8192 && !text.utf8.contains(0)
    case .number(let number):
      return PortableProfile.numbers.contains(key) && number.isFinite
        && (0...1_000_000).contains(number)
    case .list(let names):
      return ["modeOrder", "labs.auto_languages", "labs.meeting_radar_terms"].contains(key)
        && names.count <= 1024 && names.allSatisfy { $0.utf8.count <= 1024 }
    case .mode(let mode): return (key == "global" || key == "mode/" + mode.name) && mode.valid
    case .unset: return PortableProfile.optional.contains(key)
    }
  }
  var raw: Any {
    switch self {
    case .flag(let x): return x
    case .choice(let x): return x
    case .number(let x): return x
    case .list(let x): return x
    default: return NSNull()
    }
  }
}

// Only typed writing data crosses the account boundary. Never transfer a
// command, provider configuration, speech model, executable path or permission.
struct PortableMode: Codable, Equatable {
  struct Rule: Codable, Equatable {
    let matched_phrase: String
    let output: String
  }
  struct Word: Codable, Equatable {
    let term: String
    let sounds_like: [String]
  }
  static let builtins: Set<String> = ["lowercase", "spongebob-case", "no-trailing-punctuation"]
  let name: String
  let applications: [String]
  let hosts: [String]
  let corrections: [Rule]
  let vocabulary: [Word]
  let transformations: [String]
  let style: String?
  let neutral: Bool
  let promptRewrite: Bool
  let instructions: String
  var valid: Bool {
    !name.isEmpty && name.utf8.count <= 512 && transformations.allSatisfy(Self.builtins.contains)
      && (style == nil || ["polished", "notes", "verbatim", "casual"].contains(style))
      && instructions.utf8.count <= 65536 && corrections.count <= 4096 && vocabulary.count <= 4096
  }

  init(_ source: [String: Any]) throws {
    guard let title = source["name"] as? String else { throw TransferError.invalid }
    name = title
    applications = source["applications"] as? [String] ?? []
    hosts = source["browser_hosts"] as? [String] ?? []
    corrections = try (source["replacements"] as? [[String: Any]] ?? []).map {
      guard let from = $0["matched_phrase"] as? String, let to = $0["output"] as? String else {
        throw TransferError.invalid
      }
      return Rule(matched_phrase: from, output: to)
    }
    vocabulary = try (source["vocabulary"] as? [Any] ?? []).map {
      if let term = $0 as? String { return Word(term: term, sounds_like: []) }
      guard let word = $0 as? [String: Any], let term = word["term"] as? String else {
        throw TransferError.invalid
      }
      return Word(term: term, sounds_like: word["sounds_like"] as? [String] ?? [])
    }
    transformations = (source["transformations"] as? [String] ?? []).filter(Self.builtins.contains)
    style = source["flow_style"] as? String
    neutral = source["neutral_voice"] as? Bool ?? false
    promptRewrite = source["prompt_rewrite"] as? Bool ?? false
    instructions = (source["post_processing"] as? [String: Any])?["prompt"] as? String ?? ""
    guard valid else { throw TransferError.invalid }
  }
  func applying(to source: [String: Any]) -> [String: Any] {
    var result = source
    result["name"] = name
    result["applications"] = applications
    result["browser_hosts"] = hosts
    result["replacements"] = corrections.map {
      ["matched_phrase": $0.matched_phrase, "output": $0.output]
    }
    result["vocabulary"] = vocabulary.map {
      ["term": $0.term, "sounds_like": $0.sounds_like] as [String: Any]
    }
    let previous = source["transformations"] as? [String] ?? []
    if previous.filter(Self.builtins.contains) != transformations {
      result["transformations"] = transformations + previous.filter { !Self.builtins.contains($0) }
    }
    result["flow_style"] = style
    result["neutral_voice"] = neutral
    result["prompt_rewrite"] = promptRewrite
    var post = source["post_processing"] as? [String: Any] ?? [:]
    if (post["prompt"] as? String ?? "") != instructions {
      post["prompt"] = instructions
      post["enabled"] = false
      result["post_processing"] = post
    }
    return result
  }
}

struct PortableProfile {
  static func words(_ string: String) -> Set<String> {
    Set(string.split(whereSeparator: { $0.isWhitespace }).map(String.init))
  }
  static let flags = words(
    """
    sound_effects pause_browser_media double_tap_lock double_tap_only translate_speak show_dock_icon
    cjk_spacing clean_up_what_i_say paste_with_shift release_microphone_while_idle avoid_bluetooth_microphone
    meetings.enabled meetings.show_recording_indicator meetings.live_chapters meetings.stop_when_call_ends
    meetings.export.descriptive_filenames meetings.export.notes_file meetings.calendar.remind
    screenshots.scale_to_1x screenshots.freeze_screen screenshots.window_wallpaper screenshots.window_shadow
    screenshots.copy_only screenshots.image_1x screenshots.hide_desktop_icons screenshots.save_file
    screenshots.copy_file screenshots.quick_access screenshots.confirm_delete screenshots.record_save_file
    screenshots.record_quick_access screenshots.record_copy_file screenshots.record_open_editor
    capture.show_overlays_in_recordings
    """
  ).union(
    words(
      """
      app_model_switching live_text faster_live_text meeting_api_status stop_any_call_recording
      vocabulary_files vocabulary_spellings sound_alike_vocabulary new_settings_window only_my_languages
      vocabulary_menu mouse_shortcuts unload_idle airpods_stereo dictation_mic copy_only return_to_app
      horizon_typing spoken_formatting spoken_symbols filler_words tech_words italian_cleanup
      clean_up_with_apple_intelligence neutral_voice prompt_rewrite skip_short_rewrites second_dictation_shortcut
      model_switch_shortcut more_dictation_shortcuts shortcut_picks_mode history_actions smart_spacing
      picker_sort_filter sided_modifier_chords tap_or_hold toggle_stop_immediately double_tap_modifiers
      hold_through_keys modes_editor benchmark_details parakeet_ultra section_key_alone microphone_key
      history_stats history_stats_strip recent_dictations hide_menu_bar_icon start_in_menu_bar
      caps_lock_dictation middle_mouse_dictation cancel_any_mode appearance notch_indicator hud_height
      indicator_follows_mouse liquid_glass_hud classic_indicator rise_and_fall_sounds voice_isolation
      screenshots screen_recording annotate_arrow_suggestions screenshot_auto_close unified_capture
      meeting_exclude_dictation meeting_microphone_mute meeting_pause hide_meeting_menu_bar_timer
      output_fixes model_in_place k_quant_models picker_downloaded drop_transcribe api_processing
      api_timestamps speakers_only calendar_menu hide_unanswered_invites pause_menu dictation_menu
      voice_prompt stop_phrase signature signature_same_line clipboard_phrase dictation_style
      meeting_shortcut meeting_import_cli meeting_retranscribe meeting_lifecycle_events meeting_tags
      speaker_diarization translate keyboard_shortcuts
      """
    ).map { "labs." + $0 })
  static let shortcuts = words(
    """
    dictation_hotkey paste_last_hotkey cancel_hotkey raw_dictation_hotkey second_dictation_hotkey
    model_switch_hotkey translate_hotkey terminal_paste_hotkey meetings.hotkey capture.hotkey
    capture.replay_hotkey screenshots.hotkey screenshots.record_hotkey screenshots.text_hotkey
    screenshots.area_hotkey screenshots.window_hotkey screenshots.screen_hotkey screenshots.history_hotkey
    """)
  static let optional = shortcuts.union(["ui_language"])
  static let text = shortcuts.union(
    words(
      """
      sound_theme recording_audio_behavior shortcut_mode translate_target chinese_script vocabulary_boost
      labs.new_settings_window_icons labs.unload_idle_minutes labs.caps_lock_light labs.appearance_theme
      labs.voice_prompt_phrase labs.stop_phrase_text labs.signature_text labs.clipboard_phrase_text
      labs.dictation_style_choice meetings.recording_indicator_corner meetings.calendar.lead_minutes
      ui_language indicator_position capture.transcriber screenshots.max_resolution screenshots.frame_rate
      screenshots.quality screenshots.record_codec screenshots.export_size screenshots.record_kind
      screenshots.format screenshots.timer_seconds screenshots.toolbar_position screenshots.stack_corner
      screenshots.destination
      """))
  static let numbers = words(
    """
    sound_effect_volume recording_duck_volume typing_wpm labs.hud_bottom_gap screenshots.jpeg_quality
    screenshots.window_padding
    """)
  static let modes = "dictation_processing.modes", global = "dictation_processing.default_mode"
  static func removable(_ key: String) -> Bool {
    key.hasPrefix("prompt/") || key.hasPrefix("mode/")
  }

  private var originalModes: [[String: Any]]?
  private var originalGlobal: [String: Any]?
  private var choices: [String: [String]] = [:]
  var values: Preferences = [:]
  var localLabs: [String] = []
  var prompts: [String: String]
  init(data: Data, prompts: [String: String]) throws {
    self.prompts = prompts
    guard let report = try JSONSerialization.jsonObject(with: data) as? [String: Any],
      let fields = report["settings"] as? [[String: Any]], !fields.isEmpty
    else { throw TransferError.settings }
    for field in fields {
      guard let key = field["key"] as? String, let raw = field["value"] else { continue }
      // Device-only choices stay out of both settings and the other Macs' Lab reminders.
      if ["labs.compact_sidebar", "labs.voice_accuracy", "labs.flow_cli_routes",
          "labs.continuous_dictation", "labs.dictation_recovery", "labs.grill_me",
          "labs.hands_free_conversation"].contains(key) { continue }
      guard field["available"] as? Bool == true && field["writable"] as? Bool == true else {
        continue
      }
      if key == Self.modes, let list = raw as? [[String: Any]] {
        originalModes = list
        var names: [String] = []
        for item in list {
          let mode = try PortableMode(item)
          guard !names.contains(mode.name) else { throw TransferError.invalid }
          names.append(mode.name)
          values["mode/" + mode.name] = .mode(mode)
        }
        values["modeOrder"] = .list(names)
      } else if key == Self.global, let global = raw as? [String: Any] {
        originalGlobal = global
        values["global"] = .mode(try PortableMode(global))
      } else if Self.flags.contains(key), let number = raw as? NSNumber,
        CFGetTypeID(number) == CFBooleanGetTypeID()
      {
        values[key] = .flag(number.boolValue)
      } else if Self.text.contains(key), let string = raw as? String {
        choices[key] = field["choices"] as? [String]
        values[key] = .choice(string)
      } else if Self.optional.contains(key), raw is NSNull {
        choices[key] = field["choices"] as? [String]
        values[key] = .unset
      } else if Self.numbers.contains(key), let number = raw as? NSNumber {
        values[key] = .number(number.doubleValue)
      } else if ["labs.auto_languages", "labs.meeting_radar_terms"].contains(key),
        let list = raw as? [String]
      {
        values[key] = .list(list)
      } else if key.hasPrefix("labs."), field["kind"] as? String == "bool", raw as? Bool == true {
        localLabs.append(key)
      }
    }
    for (name, body) in prompts { values["prompt/" + name] = .choice(body) }
    guard values.allSatisfy({ $1.valid($0) }) else { throw TransferError.invalid }
  }

  static func promptList(_ values: Preferences) -> [String: String] {
    var result: [String: String] = [:]
    for (key, value) in values where key.hasPrefix("prompt/") {
      if case .choice(let text) = value { result[String(key.dropFirst(7))] = text }
    }
    return result
  }

  func patch(_ target: Preferences) throws -> [String: Any] {
    var changes: [String: Any] = [:]
    for (key, new) in target where new != values[key] {
      guard new.valid(key) else { throw TransferError.invalid }
      guard values[key] != nil, !Self.removable(key), key != "modeOrder" else { continue }
      if case .mode(let mode) = new, key == "global", let originalGlobal {
        changes[Self.global] = mode.applying(to: originalGlobal)
      } else {
        if let allowed = choices[key], case .choice(let value) = new, !allowed.contains(value) {
          throw TransferError.invalid
        }
        changes[key] = new.raw
      }
    }
    if let originalModes {
      guard case .list(let names) = target["modeOrder"], Set(names).count == names.count,
        names.count == target.keys.filter({ $0.hasPrefix("mode/") }).count
      else { throw TransferError.invalid }
      let updated = try names.map { name -> [String: Any] in
        guard case .mode(let mode) = target["mode/" + name] else { throw TransferError.invalid }
        return mode.applying(to: originalModes.first { $0["name"] as? String == name } ?? [:])
      }
      if try updated.map(PortableMode.init) != originalModes.map(PortableMode.init) {
        changes[Self.modes] = updated
      }
    }
    return changes
  }
}
