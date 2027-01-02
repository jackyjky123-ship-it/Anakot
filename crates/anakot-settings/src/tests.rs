use super::*;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::fs;
use std::path::Path;

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn write(path: &Path, contents: &str) {
    fs::write(path, contents).unwrap();
}

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

#[test]
fn registry_order_matches_ids_and_keys_are_unique() {
    assert_eq!(PreferenceId::COUNT, REGISTRY.len());
    let mut keys = std::collections::HashSet::new();
    for (i, meta) in REGISTRY.iter().enumerate() {
        assert_eq!(meta.id.index(), i, "{} out of order", meta.key);
        assert!(keys.insert(meta.key), "duplicate key {}", meta.key);
        assert_eq!(PreferenceId::from_key(meta.key), Some(meta.id));
        assert_eq!(meta.id.key(), meta.key);
        assert!(!meta.label.is_empty() && !meta.description.is_empty());
        assert!(
            !meta.keywords.is_empty(),
            "{} needs search keywords",
            meta.key
        );
    }
    assert_eq!(PreferenceId::from_key("nope"), None);
}

#[test]
fn every_default_is_valid_and_already_normalized() {
    for meta in &REGISTRY {
        let default = meta.default_value();
        let normalized = meta
            .validate(&default)
            .unwrap_or_else(|e| panic!("default for {} invalid: {e}", meta.key));
        assert_eq!(
            normalized.value, default,
            "{} default not canonical",
            meta.key
        );
        assert!(!normalized.clamped);
    }
}

#[test]
fn defaults_match_spec() {
    let d = SettingsSnapshot::defaults();
    assert_eq!(
        d.choice::<WindowStyle>(PreferenceId::WindowStyle),
        WindowStyle::Studio
    );
    assert_eq!(
        d.choice::<ColorScheme>(PreferenceId::ColorScheme),
        ColorScheme::Dark
    );
    assert_eq!(d.text(PreferenceId::ThemeColor), "#cba6f7");
    assert_eq!(
        d.color_rgba(PreferenceId::ThemeColor),
        [0xcb, 0xa6, 0xf7, 0xff]
    );
    assert!(d.bool(PreferenceId::AutoCheckUpdates));
    assert!(!d.bool(PreferenceId::ShowGuides));
    assert!(!d.bool(PreferenceId::ShowRuler));
    assert!(d.bool(PreferenceId::MagnetSnap));
    assert!(d.bool(PreferenceId::FollowAi));
    assert!(d.bool(PreferenceId::McpEnabled));
    assert_eq!(d.int(PreferenceId::CaptionFontSize), 48);
    assert_eq!(d.text(PreferenceId::CaptionBackgroundColor), "#11111bcc");
    assert_eq!(d.text(PreferenceId::TextFontFamily), "Sans-Serif");
    assert_eq!(
        d.choice::<CodeTheme>(PreferenceId::CodeTheme),
        CodeTheme::CatppuccinMocha
    );
    assert_eq!(d.float(PreferenceId::DefaultVisualDurationSec), 5.0);
    assert_eq!(d.int(PreferenceId::TimelineSnapRadiusPx), 10);
    assert!(!d.bool(PreferenceId::TimelineSelectionFollowsPlayhead));
    assert!(d.bool(PreferenceId::TimelineScrubStopsPlayback));
    assert_eq!(
        d.choice::<PlayheadFollowMode>(PreferenceId::TimelinePlayheadFollow),
        PlayheadFollowMode::Edge
    );
    assert_eq!(d.int(PreferenceId::TimelineScrollSpeedPct), 100);
    assert_eq!(d.float(PreferenceId::DefaultAudioCrossfadeSec), 0.5);
    assert!(d.bool(PreferenceId::PreviewControlsVisible));
    assert_eq!(d.text(PreferenceId::TextSelectionColor), "#cba6f759");
    assert_eq!(d.int(PreferenceId::PreviewPaddingPx), 16);
    assert_eq!(d.int(PreferenceId::PreviewShadowSizePx), 14);
    assert_eq!(
        d.choice::<GpuPowerPreference>(PreferenceId::GpuPowerPreference),
        GpuPowerPreference::HighPerformance
    );
    assert!(PreferenceId::GpuPowerPreference.meta().requires_restart);
    assert_eq!(d.text(PreferenceId::FfmpegBinaryPath), "");
    assert!(!d.bool(PreferenceId::RequireProjectTrust));
}

#[test]
fn capability_gating_hides_unimplemented_preferences() {
    for id in LEGACY_V1_KEYS {
        assert!(id.meta().implemented, "{id} has a live runtime hook");
    }
    for id in [
        PreferenceId::WindowStyle,
        PreferenceId::ColorScheme,
        PreferenceId::ThemeColor,
    ] {
        assert!(id.meta().implemented, "{id} has a live runtime hook (Phase 4)");
    }
    let visible: Vec<_> = PreferenceCategory::ALL
        .into_iter()
        .flat_map(visible_in_category)
        .collect();
    assert!(visible.iter().all(|m| m.implemented));
    assert_eq!(visible.len(), PreferenceId::COUNT);
    assert!(PreferenceId::FfmpegBinaryPath.meta().implemented);
    let ffmpeg_hits: Vec<_> = search("ffmpeg").map(|m| m.id).collect();
    assert_eq!(ffmpeg_hits, vec![PreferenceId::FfmpegBinaryPath]);
}

#[test]
fn search_is_tokenized_and_case_insensitive() {
    assert!(matches_words("", &["anything"]));
    assert!(matches_words("SAFE guides", &["Safe-Area Guides"]));
    assert!(!matches_words("safe ruler", &["Safe-Area Guides"]));
    let hits: Vec<_> = search("Magnet").map(|m| m.id).collect();
    assert_eq!(
        hits,
        vec![PreferenceId::TimelineSnapRadiusPx, PreferenceId::MagnetSnap]
    );
    let hits: Vec<_> = search("general update").map(|m| m.id).collect();
    assert_eq!(hits, vec![PreferenceId::AutoCheckUpdates]);
    // Group label + choice labels + keywords participate.
    assert!(PreferenceId::McpEnabled
        .meta()
        .matches_query("external ai bridge"));
    assert!(PreferenceId::GpuPowerPreference
        .meta()
        .matches_query("power saving"));
    assert!(PreferenceId::ThemeColor.meta().matches_query("accent"));
}

#[test]
fn choice_enums_roundtrip_keys() {
    for &style in WindowStyle::ALL {
        assert_eq!(WindowStyle::from_key(style.key()), Some(style));
    }
    for &mode in PlayheadFollowMode::ALL {
        assert_eq!(PlayheadFollowMode::from_key(mode.key()), Some(mode));
    }
    assert_eq!(
        GpuPowerPreference::from_key("Low-Power"),
        Some(GpuPowerPreference::LowPower)
    );
    assert_eq!(ColorScheme::from_key("SYSTEM"), Some(ColorScheme::System));
    assert_eq!(ColorScheme::from_key("sepia"), None);
    assert_eq!(
        GpuPowerPreference::default(),
        GpuPowerPreference::HighPerformance
    );
    assert_eq!(
        PreferenceCategory::from_key("Integrations"),
        Some(PreferenceCategory::Integrations)
    );
}

// ---------------------------------------------------------------------------
// Validation per control type
// ---------------------------------------------------------------------------

fn check(
    id: PreferenceId,
    input: impl Into<PreferenceValue>,
) -> Result<Normalized, ValidationError> {
    id.meta().validate(&input.into())
}

#[test]
fn toggle_validation() {
    assert_eq!(
        check(PreferenceId::ShowGuides, true).unwrap().value,
        PreferenceValue::Bool(true)
    );
    assert!(matches!(
        check(PreferenceId::ShowGuides, 1),
        Err(ValidationError::WrongType { .. })
    ));
    let meta = PreferenceId::ShowGuides.meta();
    assert_eq!(
        meta.parse_input(" On ").unwrap().value,
        PreferenceValue::Bool(true)
    );
    assert_eq!(
        meta.parse_input("no").unwrap().value,
        PreferenceValue::Bool(false)
    );
    assert!(meta.parse_input("maybe").is_err());
    assert!(meta.validate_json(&json!(null)).is_err());
}

#[test]
fn integer_validation_clamps_and_rounds() {
    let id = PreferenceId::CaptionFontSize;
    assert_eq!(
        check(id, 72).unwrap(),
        Normalized {
            value: PreferenceValue::Int(72),
            clamped: false
        }
    );
    assert_eq!(
        check(id, 1).unwrap(),
        Normalized {
            value: PreferenceValue::Int(8),
            clamped: true
        }
    );
    assert_eq!(check(id, 9_999).unwrap().value, PreferenceValue::Int(240));
    assert_eq!(check(id, 47.6).unwrap().value, PreferenceValue::Int(48));
    assert_eq!(
        check(id, f64::NAN),
        Err(ValidationError::NotFinite {
            key: "caption_font_size"
        })
    );
    assert!(matches!(
        check(id, "big"),
        Err(ValidationError::WrongType { .. })
    ));
    let meta = id.meta();
    assert_eq!(
        meta.parse_input("24px").unwrap().value,
        PreferenceValue::Int(24)
    );
    assert_eq!(
        meta.parse_input(" 30.4 ").unwrap().value,
        PreferenceValue::Int(30)
    );
    assert!(matches!(
        meta.parse_input("abc"),
        Err(ValidationError::ParseNumber { .. })
    ));
    assert_eq!(
        PreferenceId::TimelineScrollSpeedPct
            .meta()
            .parse_input("150%")
            .unwrap()
            .value,
        PreferenceValue::Int(150)
    );
    // u64 values beyond i64 saturate, then clamp.
    assert_eq!(
        meta.validate_json(&json!(u64::MAX)).unwrap().value,
        PreferenceValue::Int(240)
    );
}

#[test]
fn decimal_validation_clamps_and_rejects_non_finite() {
    let id = PreferenceId::DefaultVisualDurationSec;
    assert_eq!(check(id, 2.5).unwrap().value, PreferenceValue::Float(2.5));
    assert_eq!(check(id, 3).unwrap().value, PreferenceValue::Float(3.0));
    assert_eq!(
        check(id, 0.0).unwrap(),
        Normalized {
            value: PreferenceValue::Float(0.1),
            clamped: true
        }
    );
    assert_eq!(check(id, 1e9).unwrap().value, PreferenceValue::Float(60.0));
    assert!(check(id, f64::INFINITY).is_err());
    assert!(check(id, true).is_err());
    assert_eq!(
        id.meta().parse_input("7.5s").unwrap().value,
        PreferenceValue::Float(7.5)
    );
    assert_eq!(
        PreferenceId::DefaultAudioCrossfadeSec
            .meta()
            .parse_input("-1")
            .unwrap()
            .value,
        PreferenceValue::Float(0.0)
    );
}

#[test]
fn color_validation_normalizes_hex() {
    let accent = PreferenceId::ThemeColor;
    assert_eq!(
        check(accent, "#B4BEFE").unwrap().value,
        PreferenceValue::from("#b4befe")
    );
    assert_eq!(
        check(accent, " abc ").unwrap().value,
        PreferenceValue::from("#aabbcc")
    );
    assert!(matches!(
        check(accent, "#cba6f7ff"),
        Err(ValidationError::InvalidColor { .. })
    ));
    assert!(check(accent, "#ggg").is_err());
    assert!(check(accent, "#12345").is_err());
    assert!(check(accent, 0xffffff).is_err());

    let fill = PreferenceId::CaptionBackgroundColor;
    assert_eq!(
        check(fill, "#11111B").unwrap().value,
        PreferenceValue::from("#11111bff")
    );
    assert_eq!(
        check(fill, "#0008").unwrap().value,
        PreferenceValue::from("#00000088")
    );
    assert_eq!(
        check(fill, "#11111BCC").unwrap().value,
        PreferenceValue::from("#11111bcc")
    );
    assert_eq!(parse_hex_color("#f00"), Some([255, 0, 0, 255]));
    assert_eq!(parse_hex_color("not-a-color"), None);
}

#[test]
fn choice_validation_canonicalizes() {
    let id = PreferenceId::GpuPowerPreference;
    assert_eq!(
        check(id, "Low Power").unwrap().value,
        PreferenceValue::from("low_power")
    );
    assert_eq!(
        check(id, "high-performance").unwrap().value,
        PreferenceValue::from("high_performance")
    );
    let err = check(id, "turbo").unwrap_err();
    assert!(matches!(err, ValidationError::UnknownChoice { .. }));
    assert!(err.to_string().contains("low_power"));
    assert!(check(PreferenceId::TimelinePlayheadFollow, 2).is_err());
}

#[test]
fn text_validation_strips_and_truncates() {
    let meta = PreferenceMeta {
        control: ControlKind::Text { max_len: 5 },
        ..*PreferenceId::TextFontFamily.meta()
    };
    let ok = meta.validate(&"  hi\u{7}  ".into()).unwrap();
    assert_eq!(
        ok,
        Normalized {
            value: PreferenceValue::from("hi"),
            clamped: false
        }
    );
    let long = meta.validate(&"abcdefgh".into()).unwrap();
    assert_eq!(
        long,
        Normalized {
            value: PreferenceValue::from("abcde"),
            clamped: true
        }
    );
    assert!(meta.validate(&PreferenceValue::Int(1)).is_err());
}

#[test]
fn font_family_validation() {
    let id = PreferenceId::TextFontFamily;
    assert_eq!(
        check(id, "  Noto \t Sans  ").unwrap().value,
        PreferenceValue::from("Noto Sans")
    );
    assert_eq!(
        check(id, "   "),
        Err(ValidationError::Empty {
            key: "text_font_family"
        })
    );
    assert!(matches!(
        check(id, "x".repeat(registry::MAX_FONT_FAMILY_LEN + 1)),
        Err(ValidationError::TooLong { .. })
    ));
}

#[test]
fn path_validation_allows_blank_and_rejects_oversized() {
    let id = PreferenceId::FfmpegBinaryPath;
    assert_eq!(check(id, "").unwrap().value, PreferenceValue::from(""));
    assert_eq!(
        check(id, "  /usr/bin/ffmpeg\n").unwrap().value,
        PreferenceValue::from("/usr/bin/ffmpeg")
    );
    assert!(matches!(
        check(id, "a".repeat(registry::MAX_PATH_LEN + 1)),
        Err(ValidationError::TooLong { .. })
    ));
}

// ---------------------------------------------------------------------------
// Store: persistence
// ---------------------------------------------------------------------------

#[test]
fn missing_file_yields_defaults_without_warnings() {
    let tmp = tempfile::tempdir().unwrap();
    let store = SettingsStore::open(tmp.path().join("settings.json"));
    assert_eq!(store.snapshot(), SettingsSnapshot::defaults());
    assert!(store.warnings().is_empty());
    assert!(!store.has_unsaved_changes());
    assert!(
        !tmp.path().join("settings.json").exists(),
        "loading never writes"
    );
}

#[test]
fn roundtrip_persists_every_control_type() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("nested").join("settings.json");
    let mut store = SettingsStore::open(&path);
    store.set(PreferenceId::ShowGuides, true).unwrap();
    store.set(PreferenceId::CaptionFontSize, 64).unwrap();
    store
        .set(PreferenceId::DefaultVisualDurationSec, 2.25)
        .unwrap();
    store.set(PreferenceId::ThemeColor, "#A6E3A1").unwrap();
    store.set(PreferenceId::WindowStyle, "compact").unwrap();
    store.set(PreferenceId::TextFontFamily, "Inter").unwrap();
    store
        .set(PreferenceId::FfmpegBinaryPath, "/opt/ffmpeg/bin/ffmpeg")
        .unwrap();
    assert!(store.has_unsaved_changes());
    store.save().unwrap();
    assert!(!store.has_unsaved_changes());

    let reloaded = SettingsStore::open(&path);
    assert!(reloaded.warnings().is_empty(), "{:?}", reloaded.warnings());
    assert_eq!(reloaded.snapshot(), store.snapshot());
    assert_eq!(
        reloaded.choice::<WindowStyle>(PreferenceId::WindowStyle),
        WindowStyle::Compact
    );
    assert_eq!(reloaded.text(PreferenceId::ThemeColor), "#a6e3a1");

    let doc = read_json(&path);
    assert_eq!(doc["schema_version"], json!(2));
    assert!(doc["saved_at"].is_string());
    assert_eq!(doc["trusted_sources"], json!([]));
    let kv = doc["key_values"].as_object().unwrap();
    assert_eq!(kv.len(), 7, "only explicitly-set keys are written: {kv:?}");
    assert_eq!(kv["caption_font_size"], json!(64));
    assert_eq!(kv["default_visual_duration_sec"], json!(2.25));
}

#[test]
fn legacy_v1_file_migrates_and_preserves_extra_keys() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    write(
        &path,
        r#"{
            "auto_check_updates": false,
            "show_guides": true,
            "show_ruler": true,
            "magnet_snap": false,
            "follow_ai": false,
            "mcp_enabled": false,
            "legacy_extra": "keep me"
        }"#,
    );
    let mut store = SettingsStore::open(&path);
    assert!(store
        .warnings()
        .contains(&SettingsWarning::MigratedLegacy { from_version: 1 }));
    assert!(
        store.has_unsaved_changes(),
        "migration should be persisted on next save"
    );
    assert!(!store.bool(PreferenceId::AutoCheckUpdates));
    assert!(store.bool(PreferenceId::ShowGuides));
    assert!(store.bool(PreferenceId::ShowRuler));
    assert!(!store.bool(PreferenceId::MagnetSnap));
    assert!(!store.bool(PreferenceId::FollowAi));
    assert!(!store.bool(PreferenceId::McpEnabled));
    // Untouched new preferences keep defaults.
    assert_eq!(store.int(PreferenceId::CaptionFontSize), 48);

    assert!(store.save_if_needed().unwrap());
    assert!(!store.save_if_needed().unwrap());
    let doc = read_json(&path);
    assert_eq!(doc["schema_version"], json!(2));
    assert_eq!(doc["key_values"]["show_guides"], json!(true));
    assert_eq!(doc["key_values"]["legacy_extra"], json!("keep me"));
    assert!(
        doc.get("show_guides").is_none(),
        "flat keys are moved under key_values"
    );

    let reopened = SettingsStore::open(&path);
    assert!(reopened.warnings().is_empty());
    assert!(reopened.bool(PreferenceId::ShowRuler));
}

#[test]
fn partial_legacy_file_fills_defaults() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    write(&path, r#"{"show_guides": true}"#);
    let store = SettingsStore::open(&path);
    assert!(store.bool(PreferenceId::ShowGuides));
    assert!(store.bool(PreferenceId::AutoCheckUpdates));
    assert!(store.bool(PreferenceId::MagnetSnap));
}

#[test]
fn unknown_keys_and_fields_survive_saves() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    write(
        &path,
        r#"{
            "schema_version": 2,
            "future_section": {"a": 1},
            "key_values": {
                "show_ruler": true,
                "future_pref": [1, 2, 3],
                "plugin.thing": {"nested": true}
            },
            "trusted_sources": [{"id": "local"}]
        }"#,
    );
    let mut store = SettingsStore::open(&path);
    assert!(store.warnings().is_empty(), "{:?}", store.warnings());
    assert_eq!(store.unknown_keys().len(), 2);
    store.set(PreferenceId::MagnetSnap, false).unwrap();
    store.save().unwrap();

    let doc = read_json(&path);
    assert_eq!(doc["future_section"], json!({"a": 1}));
    assert_eq!(doc["key_values"]["future_pref"], json!([1, 2, 3]));
    assert_eq!(doc["key_values"]["plugin.thing"], json!({"nested": true}));
    assert_eq!(doc["key_values"]["show_ruler"], json!(true));
    assert_eq!(doc["key_values"]["magnet_snap"], json!(false));
    assert_eq!(doc["trusted_sources"], json!([{"id": "local"}]));
}

#[test]
fn newer_schema_loads_known_keys_with_warning() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    write(
        &path,
        r#"{"schema_version": 9, "key_values": {"show_ruler": true}}"#,
    );
    let store = SettingsStore::open(&path);
    assert!(store.bool(PreferenceId::ShowRuler));
    assert!(store
        .warnings()
        .contains(&SettingsWarning::NewerSchema { found: 9 }));
}

#[test]
fn corrupt_file_is_backed_up_and_defaults_used() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    let truncated = r#"{"schema_version": 2, "key_values": {"show_gui"#;
    write(&path, truncated);

    let mut store = SettingsStore::open(&path);
    assert_eq!(store.snapshot(), SettingsSnapshot::defaults());
    let backup = tmp.path().join("settings.json.bak");
    match store.warnings() {
        [SettingsWarning::CorruptFile {
            backup: Some(b),
            backup_error: None,
            ..
        }] => {
            assert_eq!(b, &backup)
        }
        other => panic!("unexpected warnings: {other:?}"),
    }
    assert!(store.warnings()[0]
        .to_string()
        .contains("settings.json.bak"));
    assert_eq!(fs::read_to_string(&backup).unwrap(), truncated);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        truncated,
        "original untouched until save"
    );

    store.set(PreferenceId::ShowGuides, true).unwrap();
    store.save().unwrap();
    assert!(SettingsStore::open(&path).bool(PreferenceId::ShowGuides));
    assert_eq!(fs::read_to_string(&backup).unwrap(), truncated);
}

#[test]
fn structurally_invalid_documents_are_treated_as_corrupt() {
    for contents in [
        "[1, 2, 3]",
        r#"{"schema_version": "two"}"#,
        r#"{"schema_version": 2, "key_values": 5}"#,
    ] {
        let backend = MemoryBackend::new(Some(contents.as_bytes().to_vec()));
        let store = SettingsStore::with_backend(Box::new(backend.clone()));
        assert!(
            matches!(
                store.warnings().last(),
                Some(SettingsWarning::CorruptFile { .. })
            ),
            "{contents}: {:?}",
            store.warnings()
        );
        assert_eq!(store.snapshot(), SettingsSnapshot::defaults());
        assert_eq!(backend.backup().as_deref(), Some(contents.as_bytes()));
    }
    // Empty file: warn, but nothing worth backing up.
    let backend = MemoryBackend::new(Some(b"  \n".to_vec()));
    let store = SettingsStore::with_backend(Box::new(backend.clone()));
    assert!(matches!(
        store.warnings(),
        [SettingsWarning::CorruptFile { backup: None, .. }]
    ));
    assert!(backend.backup().is_none());
}

#[test]
fn invalid_known_values_fall_back_and_are_preserved_until_changed() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    write(
        &path,
        r#"{"schema_version": 2, "key_values": {
            "show_guides": "yes please",
            "window_style": "neon",
            "caption_font_size": 1000
        }}"#,
    );
    let mut store = SettingsStore::open(&path);
    assert!(!store.bool(PreferenceId::ShowGuides));
    assert_eq!(
        store.choice::<WindowStyle>(PreferenceId::WindowStyle),
        WindowStyle::Studio
    );
    assert_eq!(store.int(PreferenceId::CaptionFontSize), 240);
    let invalid: Vec<_> = store
        .warnings()
        .iter()
        .filter(|w| matches!(w, SettingsWarning::InvalidValue { .. }))
        .collect();
    assert_eq!(invalid.len(), 2);
    assert!(store.warnings().contains(&SettingsWarning::ClampedValue {
        key: "caption_font_size".into(),
        from: json!(1000),
        to: json!(240),
    }));

    store.save().unwrap();
    let doc = read_json(&path);
    assert_eq!(doc["key_values"]["show_guides"], json!("yes please"));
    assert_eq!(doc["key_values"]["window_style"], json!("neon"));
    assert_eq!(doc["key_values"]["caption_font_size"], json!(240));

    store.set(PreferenceId::ShowGuides, true).unwrap();
    store.reset(PreferenceId::WindowStyle);
    store.save().unwrap();
    let doc = read_json(&path);
    assert_eq!(doc["key_values"]["show_guides"], json!(true));
    assert!(doc["key_values"].get("window_style").is_none());
}

#[test]
fn failed_set_leaves_value_untouched() {
    let mut store = SettingsStore::with_backend(Box::new(MemoryBackend::default()));
    store.set(PreferenceId::ThemeColor, "#89b4fa").unwrap();
    store.take_dirty_keys();
    assert!(store
        .set_input(PreferenceId::ThemeColor, "blue-ish")
        .is_err());
    assert!(store.set(PreferenceId::CaptionFontSize, "big").is_err());
    assert_eq!(store.text(PreferenceId::ThemeColor), "#89b4fa");
    assert_eq!(store.int(PreferenceId::CaptionFontSize), 48);
    assert!(store.take_dirty_keys().is_empty());

    let outcome = store
        .set_input(PreferenceId::PreviewPaddingPx, "500px")
        .unwrap();
    assert_eq!(
        outcome,
        SetOutcome {
            value: PreferenceValue::Int(200),
            clamped: true,
            changed: true
        }
    );
    let outcome = store
        .set_json(PreferenceId::TimelinePlayheadFollow, &json!("Center"))
        .unwrap();
    assert_eq!(outcome.value, PreferenceValue::from("center"));
}

// ---------------------------------------------------------------------------
// Store: change tracking
// ---------------------------------------------------------------------------

#[test]
fn dirty_keys_track_resolved_changes() {
    let backend = MemoryBackend::default();
    let mut store = SettingsStore::with_backend(Box::new(backend.clone()));
    assert!(store.take_dirty_keys().is_empty());

    store.set(PreferenceId::ShowRuler, true).unwrap();
    store.set(PreferenceId::CaptionFontSize, 48).unwrap(); // same as default
    store.set(PreferenceId::ShowGuides, true).unwrap();
    assert_eq!(
        store.take_dirty_keys(),
        vec![PreferenceId::ShowGuides, PreferenceId::ShowRuler],
        "registry order, unchanged values excluded"
    );
    assert!(store.take_dirty_keys().is_empty());
    assert!(store.is_explicit(PreferenceId::CaptionFontSize));
    assert!(store.is_default(PreferenceId::CaptionFontSize));

    assert!(store.reset(PreferenceId::ShowRuler));
    assert!(!store.reset(PreferenceId::ShowRuler));
    assert_eq!(store.take_dirty_keys(), vec![PreferenceId::ShowRuler]);

    store.reset_all();
    assert_eq!(store.take_dirty_keys(), vec![PreferenceId::ShowGuides]);
    assert_eq!(store.snapshot(), SettingsSnapshot::defaults());
}

#[test]
fn reload_marks_external_edits_dirty() {
    let backend = MemoryBackend::default();
    let mut store = SettingsStore::with_backend(Box::new(backend.clone()));
    {
        let mut other = SettingsStore::with_backend(Box::new(backend.clone()));
        other.set(PreferenceId::FollowAi, false).unwrap();
        other.save().unwrap();
    }
    store.reload();
    assert!(!store.bool(PreferenceId::FollowAi));
    assert_eq!(store.take_dirty_keys(), vec![PreferenceId::FollowAi]);
}

// ---------------------------------------------------------------------------
// Paths, isolation, atomic writes
// ---------------------------------------------------------------------------

fn env(pairs: &[(&'static str, &str)]) -> impl Fn(&str) -> Option<OsString> {
    let owned: Vec<(&'static str, String)> =
        pairs.iter().map(|(k, v)| (*k, v.to_string())).collect();
    move |key| {
        owned
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| OsString::from(v))
    }
}

#[test]
fn settings_path_resolution_honors_env_overrides() {
    assert_eq!(
        resolve_settings_path_with(env(&[
            (SETTINGS_PATH_ENV, "/tmp/iso/custom.json"),
            (CONFIG_DIR_ENV, "/tmp/cfg"),
        ])),
        Path::new("/tmp/iso/custom.json")
    );
    assert_eq!(
        resolve_settings_path_with(env(&[
            (SETTINGS_PATH_ENV, "  "),
            (CONFIG_DIR_ENV, " /tmp/cfg ")
        ])),
        Path::new("/tmp/cfg/settings.json")
    );
    assert_eq!(
        resolve_settings_path_with(env(&[])),
        default_config_dir().join("settings.json")
    );
    assert!(default_config_dir().ends_with("anakot"));
}

#[test]
fn settings_path_override_isolates_reads_and_writes() {
    let tmp = tempfile::tempdir().unwrap();
    let isolated = tmp.path().join("iso").join("prefs.json");
    let sibling = tmp.path().join("cfg");
    let iso_str = isolated.display().to_string();
    let cfg_str = sibling.display().to_string();
    let path = resolve_settings_path_with(env(&[
        (SETTINGS_PATH_ENV, &iso_str),
        (CONFIG_DIR_ENV, &cfg_str),
    ]));
    assert_eq!(path, isolated);
    let mut store = SettingsStore::open(&path);
    assert_eq!(store.path(), Some(isolated.as_path()));
    store.set(PreferenceId::ShowGuides, true).unwrap();
    store.save().unwrap();
    assert!(isolated.exists());
    assert!(
        !sibling.exists(),
        "config dir must not be touched when the path override is set"
    );
}

#[test]
fn atomic_save_leaves_no_temp_files() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    let mut store = SettingsStore::open(&path);
    for i in 0..5 {
        store.set(PreferenceId::PreviewPaddingPx, i).unwrap();
        store.save().unwrap();
    }
    let names: Vec<_> = fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["settings.json".to_string()]);
}

#[cfg(unix)]
#[test]
fn created_config_dir_is_private_and_file_mode_is_preserved() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("anakot");
    let path = dir.join("settings.json");
    let mut store = SettingsStore::open(&path);
    store.save().unwrap();
    let mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);

    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    store.set(PreferenceId::ShowRuler, true).unwrap();
    store.save().unwrap();
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn unreadable_settings_path_warns_and_uses_defaults() {
    let tmp = tempfile::tempdir().unwrap();
    // A directory where the file should be cannot be read as a file.
    let path = tmp.path().join("settings.json");
    fs::create_dir(&path).unwrap();
    let mut store = SettingsStore::open(&path);
    assert!(matches!(
        store.warnings(),
        [SettingsWarning::ReadFailed { .. }]
    ));
    assert_eq!(store.snapshot(), SettingsSnapshot::defaults());
    assert!(store.save().is_err());
    assert_eq!(store.take_warnings().len(), 1);
    assert!(store.warnings().is_empty());
}

#[test]
fn code_theme_choice_roundtrip() {
    for &theme in CodeTheme::ALL {
        assert_eq!(CodeTheme::from_key(theme.key()), Some(theme));
    }
    assert_eq!(CodeTheme::from_key("One-Dark"), Some(CodeTheme::OneDark));
    assert_eq!(
        CodeTheme::from_key("CATPPUCCIN LATTE"),
        Some(CodeTheme::CatppuccinLatte)
    );
    assert_eq!(CodeTheme::from_key("dracula"), None);
    assert_eq!(PreferenceCategory::from_key("Trust"), Some(PreferenceCategory::Trust));

    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.json");
    let mut store = SettingsStore::open(&path);
    store
        .set(PreferenceId::CodeTheme, PreferenceValue::Text("nord".into()))
        .unwrap();
    store.save().unwrap();

    let reopened = SettingsStore::open(&path);
    assert_eq!(
        reopened.choice::<CodeTheme>(PreferenceId::CodeTheme),
        CodeTheme::Nord
    );
}

#[test]
fn trusted_sources_roundtrip_canonical_subpath_matching_and_legacy_preservation() {
    let tmp = tempfile::tempdir().unwrap();
    let settings_path = tmp.path().join("settings.json");
    let project_root = tmp.path().join("studio_projects");
    let sub_project = project_root.join("episode_01");
    let untrusted_dir = tmp.path().join("other");
    fs::create_dir_all(&sub_project).unwrap();
    fs::create_dir_all(&untrusted_dir).unwrap();

    write(
        &settings_path,
        r#"{
            "schema_version": 2,
            "key_values": {},
            "trusted_sources": [{"id": "local"}]
        }"#,
    );

    let mut store = SettingsStore::open(&settings_path);
    assert!(store.trusted_source_entries().is_empty());
    assert!(!store.is_path_trusted(&project_root));

    assert!(store.trust_path(&project_root, Some("Studio Projects")));
    assert!(!store.trust_path(&project_root, Some("Duplicate")));
    assert!(store.is_path_trusted(&project_root));
    assert!(store.is_path_trusted(&sub_project));
    assert!(!store.is_path_trusted(&untrusted_dir));
    assert_eq!(store.trusted_source_entries().len(), 1);
    assert_eq!(store.trusted_source_entries()[0].label, "Studio Projects");
    assert!(!store.trusted_source_entries()[0].added_at.is_empty());

    // Saving preserves legacy non-path entry alongside typed TrustedSource.
    store.save().unwrap();
    let doc = read_json(&settings_path);
    let raw_arr = doc["trusted_sources"].as_array().unwrap();
    assert_eq!(raw_arr.len(), 2);
    assert_eq!(raw_arr[0], json!({"id": "local"}));

    // Reopen and verify subpath trust + reset_all does not clear trusted folders.
    let mut reopened = SettingsStore::open(&settings_path);
    assert!(reopened.is_path_trusted(&sub_project));
    reopened.reset_all();
    assert!(reopened.is_path_trusted(&project_root));

    let stored_path = reopened.trusted_source_entries()[0].path.clone();
    assert!(reopened.untrust_path(&stored_path));
    assert!(!reopened.is_path_trusted(&project_root));
    reopened.save().unwrap();
    assert_eq!(read_json(&settings_path)["trusted_sources"], json!([{"id": "local"}]));

    // Clear removes only typed entries and keeps legacy entry.
    assert!(reopened.trust_path(&project_root, None));
    assert!(reopened.trust_path(&untrusted_dir, None));
    assert_eq!(reopened.trusted_source_entries().len(), 2);
    assert!(reopened.clear_trusted_sources());
    assert!(!reopened.clear_trusted_sources());
    assert!(reopened.trusted_source_entries().is_empty());
    reopened.save().unwrap();
    assert_eq!(read_json(&settings_path)["trusted_sources"], json!([{"id": "local"}]));
}
