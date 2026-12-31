use std::sync::Arc;

use super::types::CachedMediaSnapshot;
use super::watcher::update_shared_and_emit;
use super::*;
use crate::events::{ShellEvent, ShellEventSink};
use crate::models::MediaState;

#[test]
fn detect_image_mime_identifies_magic_bytes_and_fallbacks() {
    assert_eq!(
        detect_image_mime(&[0x89, 0x50, 0x4E, 0x47, 0x0D], None),
        "image/png"
    );
    assert_eq!(
        detect_image_mime(&[0xFF, 0xD8, 0xFF, 0xE0], None),
        "image/jpeg"
    );
    assert_eq!(
        detect_image_mime(b"RIFF\x00\x00\x00\x00WEBP", None),
        "image/webp"
    );
    assert_eq!(detect_image_mime(b"GIF89a", None), "image/gif");
    assert_eq!(
        detect_image_mime(b"unknown", Some("image/avif")),
        "image/avif"
    );
    assert_eq!(
        detect_image_mime(b"unknown", Some("application/octet-stream")),
        "image/png"
    );
}

#[test]
fn compute_timeline_secs_handles_extrapolation_and_clamping() {
    const TICKS_PER_SEC: i64 = 10_000_000;
    const BASE_TIME: i64 = 133_000_000_000_000_000;

    let (pos, dur) = compute_timeline_secs(
        0,
        180 * TICKS_PER_SEC,
        30 * TICKS_PER_SEC,
        BASE_TIME,
        BASE_TIME + 5 * TICKS_PER_SEC,
        true,
    );
    assert!((dur - 180.0).abs() < 1e-6);
    assert!((pos - 35.0).abs() < 1e-6);

    let (pos_paused, _) = compute_timeline_secs(
        0,
        180 * TICKS_PER_SEC,
        30 * TICKS_PER_SEC,
        BASE_TIME,
        BASE_TIME + 20 * TICKS_PER_SEC,
        false,
    );
    assert!((pos_paused - 30.0).abs() < 1e-6);

    let (pos_clamped, _) = compute_timeline_secs(
        0,
        60 * TICKS_PER_SEC,
        55 * TICKS_PER_SEC,
        BASE_TIME,
        BASE_TIME + 30 * TICKS_PER_SEC,
        true,
    );
    assert!((pos_clamped - 60.0).abs() < 1e-6);
}

#[test]
fn format_source_app_name_maps_popular_apps_and_clean_executables() {
    let no_shell = |_: &str| None;

    assert_eq!(
        format_source_app_name_with_resolver("Spotify.exe", no_shell),
        Some(String::from("Spotify"))
    );
    assert_eq!(
        format_source_app_name_with_resolver(
            "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
            no_shell
        ),
        Some(String::from("Spotify"))
    );
    assert_eq!(
        format_source_app_name_with_resolver("Chrome.F0DC299D809B", no_shell),
        Some(String::from("Chrome"))
    );
    assert_eq!(
        format_source_app_name_with_resolver("Microsoft.Edge_8wekyb3d8bbwe!MSEdge", no_shell),
        Some(String::from("Edge"))
    );
    assert_eq!(
        format_source_app_name_with_resolver("308046B0AF4A39CB", no_shell),
        Some(String::from("Firefox"))
    );
    assert_eq!(
        format_source_app_name_with_resolver("brave.exe", no_shell),
        Some(String::from("Brave"))
    );
    assert_eq!(
        format_source_app_name_with_resolver("opera.exe", no_shell),
        Some(String::from("Opera"))
    );
    assert_eq!(
        format_source_app_name_with_resolver("Vivaldi.exe", no_shell),
        Some(String::from("Vivaldi"))
    );
    assert_eq!(
        format_source_app_name_with_resolver("Zephium.exe", no_shell),
        Some(String::from("Zephium"))
    );
    assert_eq!(
        format_source_app_name_with_resolver("C:\\Program Files\\VideoLAN\\VLC\\vlc.exe", no_shell),
        Some(String::from("VLC"))
    );
    assert_eq!(
        format_source_app_name_with_resolver(
            "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
            no_shell
        ),
        Some(String::from("Media Player"))
    );
    assert_eq!(
        format_source_app_name_with_resolver("C:\\Apps\\Foobar2000\\foobar2000.exe", no_shell),
        Some(String::from("foobar2000"))
    );
    assert_eq!(format_source_app_name_with_resolver("   ", no_shell), None);
}

#[test]
fn format_source_app_name_resolves_raw_hex_aumid_and_never_leaks_hash() {
    assert!(is_raw_hex_aumid("F0DC299D809B9C88"));
    assert!(is_raw_hex_aumid("F0DC299D809B"));
    assert!(is_raw_hex_aumid("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}"));
    assert!(!is_raw_hex_aumid("Spotify"));
    assert!(!is_raw_hex_aumid("foobar2000"));

    // Shell lookup succeeds -> return friendly display name.
    assert_eq!(
        format_source_app_name_with_resolver("F0DC299D809B9C88", |_| Some(String::from(
            "Zen Browser"
        ))),
        Some(String::from("Zen Browser"))
    );

    // Shell lookup fails -> clean fallback, never raw hex string.
    assert_eq!(
        format_source_app_name_with_resolver("F0DC299D809B9C88", |_| None),
        Some(String::from("Web Browser"))
    );

    // Shell lookup echoing the raw hex string itself -> still falls back cleanly.
    assert_eq!(
        format_source_app_name_with_resolver("F0DC299D809B9C88", |_| Some(String::from(
            "F0DC299D809B9C88"
        ))),
        Some(String::from("Web Browser"))
    );

    // Hex package ID with `!App` suffix must also resolve cleanly instead of showing "App".
    assert_eq!(
        format_source_app_name_with_resolver("F0DC299D809B9C88!App", |_| None),
        Some(String::from("Web Browser"))
    );
    assert_eq!(
        format_source_app_name_with_resolver("F0DC299D809B9C88!App", |_| Some(String::from(
            "Zen Browser"
        ))),
        Some(String::from("Zen Browser"))
    );
}

#[test]
fn format_mm_ss_and_progress_ratio_handle_edge_cases() {
    assert_eq!(format_mm_ss(0.0), "0:00");
    assert_eq!(format_mm_ss(65.4), "1:05");
    assert_eq!(format_mm_ss(-10.0), "0:00");
    assert_eq!(format_mm_ss(f64::NAN), "0:00");

    assert_eq!(progress_ratio(30.0, 120.0), 0.25);
    assert_eq!(progress_ratio(200.0, 120.0), 1.0);
    assert_eq!(progress_ratio(10.0, 0.0), 0.0);
}

#[test]
fn encode_thumbnail_bytes_downscales_and_enforces_fallback_size_cap() {
    assert_eq!(
        encode_thumbnail_bytes_with_downscaler(&[], None, |_, _| None),
        None
    );

    let large_raw = vec![0xFFu8; 512 * 1024];
    let scaled = encode_thumbnail_bytes_with_downscaler(&large_raw, None, |bytes, max_dim| {
        assert_eq!(bytes.len(), 512 * 1024);
        assert_eq!(max_dim, MEDIA_THUMBNAIL_MAX_DIM);
        Some(String::from("data:image/png;base64,scaled"))
    });
    assert_eq!(scaled.as_deref(), Some("data:image/png;base64,scaled"));

    let small_png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    let fallback = encode_thumbnail_bytes_with_downscaler(&small_png, None, |_, _| None);
    assert!(fallback
        .as_deref()
        .is_some_and(|u| u.starts_with("data:image/png;base64,")));

    let oversized_raw = vec![0xFFu8; MAX_THUMBNAIL_FALLBACK_BYTES + 1];
    assert_eq!(
        encode_thumbnail_bytes_with_downscaler(&oversized_raw, Some("image/jpeg"), |_, _| None),
        None
    );
}

#[test]
fn sanitize_media_state_clears_thumbnail_when_no_session() {
    let stale = MediaState {
        has_session: false,
        is_playing: false,
        title: String::from("Old Track"),
        artist: String::from("Artist"),
        album: None,
        thumbnail_base64: Some(String::from("data:image/png;base64,stale")),
        position_secs: 10.0,
        duration_secs: 100.0,
        position_ms: 10_000,
        duration_ms: 100_000,
        can_seek: true,
        source_app: Some(String::from("Spotify")),
    };
    let cleaned = sanitize_media_state(stale);
    assert!(!cleaned.has_session);
    assert!(!cleaned.is_playing);
    assert!(cleaned.title.is_empty());
    assert!(cleaned.artist.is_empty());
    assert_eq!(cleaned.album, None);
    assert_eq!(cleaned.source_app, None);
    assert_eq!(cleaned.thumbnail_base64, None);

    let active = MediaState {
        has_session: true,
        thumbnail_base64: Some(String::from("data:image/png;base64,live")),
        ..MediaState::default()
    };
    assert_eq!(
        sanitize_media_state(active).thumbnail_base64.as_deref(),
        Some("data:image/png;base64,live")
    );
}

#[test]
fn seek_position_clamping_and_100ns_tick_conversion_are_overflow_safe() {
    assert_eq!(clamp_seek_position_ms(45_000, 180_000), 45_000);
    assert_eq!(clamp_seek_position_ms(250_000, 180_000), 180_000);
    assert_eq!(clamp_seek_position_ms(45_000, 0), 45_000);

    assert_eq!(ms_to_windows_ticks(0), Ok(0));
    assert_eq!(ms_to_windows_ticks(1_500), Ok(15_000_000));
    assert!(ms_to_windows_ticks(u64::MAX).is_err());

    assert_eq!(
        compute_seek_target_ticks(20_000, 120_000, 5_000 * 10_000),
        Ok((20_000 + 5_000) * 10_000)
    );
    assert_eq!(
        compute_seek_target_ticks(999_000, 120_000, 0),
        Ok(120_000 * 10_000)
    );
}

#[test]
fn track_change_detection_invalidates_stale_thumbnail_and_timeline_and_clamps_position() {
    let track_a = MediaState {
        has_session: true,
        is_playing: true,
        title: String::from("Song A"),
        artist: String::from("Artist A"),
        album: Some(String::from("Album A")),
        thumbnail_base64: Some(String::from("data:image/png;base64,coverA")),
        position_secs: 95.0,
        duration_secs: 180.0,
        position_ms: 95_000,
        duration_ms: 180_000,
        can_seek: true,
        source_app: Some(String::from("Spotify")),
    };
    let track_b = MediaState {
        title: String::from("Song B"),
        ..track_a.clone()
    };

    assert!(is_same_media_track(&track_a, &track_a));
    assert!(!is_same_media_track(&track_a, &track_b));

    let invalidated = invalidate_stale_media_on_skip(track_a);
    assert!(invalidated.has_session);
    assert_eq!(invalidated.thumbnail_base64, None);
    assert_eq!(invalidated.position_ms, 0);
    assert_eq!(invalidated.duration_ms, 0);
    assert_eq!(invalidated.position_secs, 0.0);
    assert_eq!(invalidated.duration_secs, 0.0);
    assert!(!invalidated.can_seek);

    assert!(should_refresh_thumbnail(true, true, true));
    assert!(should_refresh_thumbnail(false, false, true));
    assert!(should_refresh_thumbnail(false, true, false));
    assert!(!should_refresh_thumbnail(false, true, true));

    let over_pos = MediaState {
        has_session: true,
        position_ms: 250_000,
        duration_ms: 180_000,
        position_secs: 250.0,
        duration_secs: 180.0,
        ..MediaState::default()
    };
    let clamped = sanitize_media_state(over_pos);
    assert_eq!(clamped.position_ms, 180_000);
    assert!((clamped.position_secs - 180.0).abs() < 1e-6);
}

#[test]
fn native_rgba_thumbnail_clears_when_session_ends_or_skips() {
    struct NoopSink;
    impl ShellEventSink for NoopSink {
        fn emit(&self, _event: ShellEvent) {}
    }

    let shared = MediaSharedState::new_native_rgba(112);
    let track_key = build_media_track_key(Some("Spotify"), "Track", "Artist", None);
    let thumb = Arc::new(MediaThumbnailRgba {
        track_key: track_key.clone(),
        width: 4,
        height: 4,
        bytes: vec![255; 64],
    });

    update_shared_and_emit(
        &NoopSink,
        &shared,
        CachedMediaSnapshot {
            state: MediaState {
                has_session: true,
                title: String::from("Track"),
                artist: String::from("Artist"),
                source_app: Some(String::from("Spotify")),
                ..MediaState::default()
            },
            timeline: None,
            thumbnail_rgba: Some(thumb),
        },
    );
    assert_eq!(
        shared
            .current_thumbnail_rgba()
            .as_ref()
            .map(|t| t.track_key.as_str()),
        Some(track_key.as_str())
    );

    invalidate_and_resync_after_skip(&shared, &NoopSink);
    assert!(shared.current_thumbnail_rgba().is_none());

    update_shared_and_emit(&NoopSink, &shared, CachedMediaSnapshot::default());
    assert!(shared.current_thumbnail_rgba().is_none());
    assert!(!shared.current_state().has_session);
    assert!(shared.current_state().title.is_empty());
}

#[test]
fn smtc_stopped_closed_and_empty_paused_sessions_are_treated_as_inactive() {
    assert!(!is_live_smtc_session(
        SmtcPlaybackKind::Stopped,
        "Old Track",
        "Artist",
        Some("Album")
    ));
    assert!(!is_live_smtc_session(
        SmtcPlaybackKind::Closed,
        "Old Track",
        "Artist",
        None
    ));
    assert!(!is_live_smtc_session(
        SmtcPlaybackKind::Paused,
        "   ",
        "",
        None
    ));
    assert!(!is_live_smtc_session(
        SmtcPlaybackKind::Opened,
        "",
        "",
        None
    ));
    assert!(is_live_smtc_session(
        SmtcPlaybackKind::Paused,
        "Paused Song",
        "",
        None
    ));
    assert!(is_live_smtc_session(
        SmtcPlaybackKind::Playing,
        "",
        "",
        None
    ));
    assert!(is_live_smtc_session(
        SmtcPlaybackKind::Changing,
        "",
        "",
        None
    ));
}

#[test]
fn select_best_smtc_candidate_prefers_playing_over_paused_current_session() {
    let candidates = [
        SmtcSessionCandidate {
            status: SmtcPlaybackKind::Paused,
            is_current: true,
            has_title: true,
            has_artist: true,
            has_album: true,
        },
        SmtcSessionCandidate {
            status: SmtcPlaybackKind::Playing,
            is_current: false,
            has_title: true,
            has_artist: false,
            has_album: false,
        },
    ];
    assert_eq!(select_best_smtc_candidate(&candidates), Some(1));
}

#[test]
fn select_best_smtc_candidate_ranks_playing_changing_live_paused_and_ignores_dead() {
    // Two playing sessions: prefer current session, else richer metadata.
    let both_playing = [
        SmtcSessionCandidate {
            status: SmtcPlaybackKind::Playing,
            is_current: false,
            has_title: true,
            has_artist: true,
            has_album: true,
        },
        SmtcSessionCandidate {
            status: SmtcPlaybackKind::Playing,
            is_current: true,
            has_title: true,
            has_artist: false,
            has_album: false,
        },
    ];
    assert_eq!(select_best_smtc_candidate(&both_playing), Some(1));

    // Changing beats live Paused even if Paused is current.
    let changing_vs_paused = [
        SmtcSessionCandidate {
            status: SmtcPlaybackKind::Paused,
            is_current: true,
            has_title: true,
            has_artist: true,
            has_album: false,
        },
        SmtcSessionCandidate {
            status: SmtcPlaybackKind::Changing,
            is_current: false,
            has_title: false,
            has_artist: false,
            has_album: false,
        },
    ];
    assert_eq!(select_best_smtc_candidate(&changing_vs_paused), Some(1));

    // Empty Paused current session must not shadow a live Paused secondary session.
    let empty_paused_vs_live_paused = [
        SmtcSessionCandidate {
            status: SmtcPlaybackKind::Paused,
            is_current: true,
            has_title: false,
            has_artist: false,
            has_album: false,
        },
        SmtcSessionCandidate {
            status: SmtcPlaybackKind::Paused,
            is_current: false,
            has_title: true,
            has_artist: false,
            has_album: false,
        },
    ];
    assert_eq!(
        select_best_smtc_candidate(&empty_paused_vs_live_paused),
        Some(1)
    );

    // Stopped/Closed/empty Opened return None.
    let dead = [
        SmtcSessionCandidate {
            status: SmtcPlaybackKind::Stopped,
            is_current: true,
            has_title: true,
            has_artist: true,
            has_album: true,
        },
        SmtcSessionCandidate {
            status: SmtcPlaybackKind::Closed,
            is_current: false,
            has_title: true,
            has_artist: true,
            has_album: false,
        },
        SmtcSessionCandidate {
            status: SmtcPlaybackKind::Opened,
            is_current: false,
            has_title: false,
            has_artist: false,
            has_album: false,
        },
    ];
    assert_eq!(select_best_smtc_candidate(&dead), None);
}
