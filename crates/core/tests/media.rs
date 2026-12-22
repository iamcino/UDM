use std::path::{Path, PathBuf};
use usagi::media::{
    enqueue_download_plan, parse_dash, parse_hls, plan_dash_download, plan_hls_download,
    HlsPlaylist, HlsPlaylistSelection, HlsRenditionKind, MediaError, MediaRole,
};
use usagi::{Engine, EngineBuilder, Paths, Settings, TaskState};

fn read_fixture(name: &str) -> String {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("tests/fixtures/media");
    path.push(name);
    std::fs::read_to_string(path).unwrap()
}

fn parse_hls_media(name: &str) -> usagi::media::HlsMediaPlaylist {
    match parse_hls("https://media.example/video/720.m3u8", &read_fixture(name)).unwrap() {
        HlsPlaylist::Media(playlist) => playlist,
        HlsPlaylist::Master(_) => panic!("fixture {name} is a master playlist"),
    }
}

#[test]
fn hls_master_lists_renditions_and_sidecar_subtitle_tracks() {
    let parsed = parse_hls(
        "https://media.example/master.m3u8",
        &read_fixture("hls-master.m3u8"),
    )
    .unwrap();
    let HlsPlaylist::Master(master) = parsed else {
        panic!("expected master playlist")
    };
    assert_eq!(master.variants.len(), 2);
    assert_eq!(master.variants[0].resolution.unwrap().width, 1280);
    assert_eq!(master.variants[0].codecs, vec!["avc1.4d401f", "mp4a.40.2"]);
    assert_eq!(master.variants[0].subtitles_group.as_deref(), Some("subs"));
    let subtitles = master.subtitle_tracks();
    assert_eq!(subtitles.len(), 2);
    assert!(subtitles
        .iter()
        .all(|track| track.kind == HlsRenditionKind::Subtitles));
    assert_eq!(subtitles[0].language.as_deref(), Some("en"));
    assert_eq!(
        subtitles[0].uri.as_deref(),
        Some("https://media.example/subs/en.m3u8")
    );
}

#[test]
fn hls_clear_playlist_plans_original_media_and_subtitle_objects() {
    let video = parse_hls_media("hls-video-clear.m3u8");
    let subs = parse_hls_media("hls-subtitles-en.m3u8");
    let plan = plan_hls_download(
        Some(HlsPlaylistSelection {
            role: MediaRole::Video,
            label: "720p",
            language: None,
            playlist: &video,
        }),
        &[HlsPlaylistSelection {
            role: MediaRole::Subtitle,
            label: "English",
            language: Some("en"),
            playlist: &subs,
        }],
    )
    .unwrap();
    assert_eq!(plan.items.len(), 6);
    assert_eq!(plan.items[0].role, MediaRole::Init);
    assert!(plan
        .items
        .iter()
        .any(|item| item.filename == "video-720p-000007.m4s"));
    assert!(plan
        .items
        .iter()
        .any(|item| item.filename == "subtitle-English-en-000001.vtt"));
    assert!(plan
        .items
        .iter()
        .all(|item| item.url.starts_with("https://media.example/video/")));
}

#[test]
fn hls_drm_playlist_is_plainly_refused_while_clear_subtitles_remain_capturable() {
    let drm = parse_hls_media("hls-drm.m3u8");
    let subs = parse_hls_media("hls-subtitles-en.m3u8");
    let refusal = plan_hls_download(
        Some(HlsPlaylistSelection {
            role: MediaRole::Video,
            label: "protected",
            language: None,
            playlist: &drm,
        }),
        &[],
    )
    .unwrap_err();
    assert!(matches!(refusal, MediaError::DrmProtected(_)));
    assert!(refusal.to_string().contains("DRM"));

    let subtitle_only = plan_hls_download(
        None,
        &[HlsPlaylistSelection {
            role: MediaRole::Subtitle,
            label: "English",
            language: Some("en"),
            playlist: &subs,
        }],
    )
    .unwrap();
    assert_eq!(subtitle_only.items.len(), 2);
    assert!(subtitle_only
        .items
        .iter()
        .all(|item| item.role == MediaRole::Subtitle));
}

#[test]
fn hls_aes_encrypted_segments_are_refused_without_key_use() {
    let encrypted = parse_hls_media("hls-encrypted.m3u8");
    assert_eq!(encrypted.keys.len(), 1);
    assert_eq!(
        encrypted.keys[0].uri.as_deref(),
        Some("https://keys.example/key.bin")
    );
    let refusal = plan_hls_download(
        Some(HlsPlaylistSelection {
            role: MediaRole::Video,
            label: "encrypted",
            language: None,
            playlist: &encrypted,
        }),
        &[],
    )
    .unwrap_err();
    // The sentence people read stays plain; the method is kept for the log.
    assert!(matches!(&refusal, MediaError::EncryptedMedia(how) if how.contains("AES-128")));
}

#[test]
fn hls_byte_ranges_are_parsed_and_not_silently_misdownloaded() {
    let ranged = parse_hls_media("hls-byte-range.m3u8");
    assert_eq!(ranged.segments[0].byte_range, Some((0, 1000)));
    assert_eq!(ranged.segments[1].byte_range, Some((1000, 1000)));
    let err = plan_hls_download(
        Some(HlsPlaylistSelection {
            role: MediaRole::Video,
            label: "ranged",
            language: None,
            playlist: &ranged,
        }),
        &[],
    )
    .unwrap_err();
    assert!(matches!(err, MediaError::Unsupported(_)));
}

#[test]
fn hls_malformed_and_expired_manifests_are_negative_cases() {
    let malformed = parse_hls(
        "https://media.example/bad.m3u8",
        &read_fixture("hls-malformed.m3u8"),
    )
    .unwrap_err();
    assert!(matches!(malformed, MediaError::Malformed(_)));

    let expired = parse_hls_media("hls-expired.m3u8");
    let err = plan_hls_download(
        Some(HlsPlaylistSelection {
            role: MediaRole::Video,
            label: "expired",
            language: None,
            playlist: &expired,
        }),
        &[],
    )
    .unwrap_err();
    assert!(matches!(err, MediaError::ExpiredUrl { .. }));
    assert!(!err.to_string().contains("secret-token"));
}

#[test]
fn dash_manifest_lists_renditions_and_direct_sidecar_subtitles() {
    let manifest = parse_dash(
        "https://cdn.example/manifest.mpd",
        &read_fixture("dash-clear.mpd"),
    )
    .unwrap();
    assert_eq!(manifest.renditions.len(), 2);
    let video = manifest.renditions.iter().find(|r| r.id == "v720").unwrap();
    assert_eq!(video.role, MediaRole::Video);
    assert_eq!(video.width, Some(1280));
    assert_eq!(video.height, Some(720));
    assert_eq!(video.segments.len(), 2);
    assert_eq!(
        video.initialization_url.as_deref(),
        Some("https://cdn.example/video/init-v720.m4s")
    );
    assert_eq!(
        video.segments[0].url,
        "https://cdn.example/video/seg-00001.m4s?expires=4102444800"
    );
    assert_eq!(manifest.subtitles.len(), 1);
    assert_eq!(manifest.subtitles[0].language.as_deref(), Some("en"));
    assert_eq!(
        manifest.subtitles[0].segments[0].url,
        "https://cdn.example/video/subs/en.vtt"
    );
}

#[test]
fn dash_clear_selection_plans_original_media_and_subtitle_objects() {
    let manifest = parse_dash(
        "https://cdn.example/manifest.mpd",
        &read_fixture("dash-clear.mpd"),
    )
    .unwrap();
    let plan = plan_dash_download(&manifest, Some("v720"), &["en"]).unwrap();
    assert_eq!(plan.items.len(), 4);
    assert_eq!(plan.items[0].role, MediaRole::Init);
    assert!(plan
        .items
        .iter()
        .any(|item| item.filename == "video-HD-video-000001.m4s"));
    assert!(plan
        .items
        .iter()
        .any(|item| item.filename == "subtitle-English-000001.vtt"));
}

#[test]
fn dash_drm_media_is_refused_but_unencrypted_subtitle_only_capture_works() {
    let manifest = parse_dash(
        "https://cdn.example/manifest.mpd",
        &read_fixture("dash-drm.mpd"),
    )
    .unwrap();
    let refusal = plan_dash_download(&manifest, Some("vdrm"), &[]).unwrap_err();
    assert!(matches!(refusal, MediaError::DrmProtected(_)));
    assert!(refusal.to_string().contains("DRM"));

    let subtitles = plan_dash_download(&manifest, None, &["enclear"]).unwrap();
    assert_eq!(subtitles.items.len(), 1);
    assert_eq!(subtitles.items[0].role, MediaRole::Subtitle);
}

#[test]
fn dash_open_ended_video_is_incomplete_without_hiding_clear_subtitles() {
    let manifest = parse_dash(
        "https://cdn.example/live.mpd",
        &read_fixture("dash-live-incomplete.mpd"),
    )
    .unwrap();
    let video = manifest
        .renditions
        .iter()
        .find(|r| r.id == "vlive")
        .unwrap();
    assert!(!video.segmentation_complete);
    assert_eq!(manifest.subtitles.len(), 1);
    let err = plan_dash_download(&manifest, Some("vlive"), &[]).unwrap_err();
    assert!(matches!(err, MediaError::NoCompleteSegments));
    let subtitles = plan_dash_download(&manifest, None, &["liveen"]).unwrap();
    assert_eq!(subtitles.items.len(), 1);
}

#[test]
fn dash_malformed_and_expired_manifests_are_negative_cases() {
    let malformed = parse_dash(
        "https://cdn.example/bad.mpd",
        &read_fixture("dash-malformed.mpd"),
    )
    .unwrap_err();
    assert!(matches!(malformed, MediaError::Malformed(_)));

    let expired = parse_dash(
        "https://cdn.example/expired.mpd",
        &read_fixture("dash-expired.mpd"),
    )
    .unwrap();
    let err = plan_dash_download(&expired, Some("vexpired"), &[]).unwrap_err();
    assert!(matches!(err, MediaError::ExpiredUrl { .. }));
    assert!(!err.to_string().contains("secret-token"));
}

#[test]
fn hls_media_sequence_overflow_is_refused_not_panicking() {
    let err = parse_hls(
        "https://media.example/video.m3u8",
        r#"#EXTM3U
#EXT-X-TARGETDURATION:2
#EXT-X-MEDIA-SEQUENCE:18446744073709551615
#EXTINF:2,
seg1.ts
#EXTINF:2,
seg2.ts
#EXT-X-ENDLIST
"#,
    )
    .unwrap_err();
    assert!(matches!(err, MediaError::Malformed(_)));
}

#[test]
fn dash_template_start_number_overflow_is_refused() {
    let err = parse_dash(
        "https://cdn.example/manifest.mpd",
        r#"<MPD type="static" mediaPresentationDuration="PT10S">
  <Period><AdaptationSet contentType="video"><Representation id="v" bandwidth="1">
    <SegmentTemplate timescale="1" duration="2" startNumber="18446744073709551615" media="seg-$Number$.m4s" />
  </Representation></AdaptationSet></Period>
</MPD>"#,
    )
    .unwrap_err();
    assert!(matches!(err, MediaError::Malformed(_)));
}

#[test]
fn dash_timeline_number_overflow_is_refused() {
    let err = parse_dash(
        "https://cdn.example/manifest.mpd",
        r#"<MPD type="static">
  <Period><AdaptationSet contentType="video"><Representation id="v" bandwidth="1">
    <SegmentTemplate timescale="1" startNumber="18446744073709551615" media="seg-$Number$.m4s">
      <SegmentTimeline><S t="0" d="2" r="1" /></SegmentTimeline>
    </SegmentTemplate>
  </Representation></AdaptationSet></Period>
</MPD>"#,
    )
    .unwrap_err();
    assert!(matches!(err, MediaError::Malformed(_)));
}

#[test]
fn dash_segment_list_number_overflow_is_refused() {
    let err = parse_dash(
        "https://cdn.example/manifest.mpd",
        r#"<MPD type="static">
  <Period><AdaptationSet contentType="video"><Representation id="v" bandwidth="1">
    <SegmentList startNumber="18446744073709551615">
      <SegmentURL media="seg1.m4s" />
      <SegmentURL media="seg2.m4s" />
    </SegmentList>
  </Representation></AdaptationSet></Period>
</MPD>"#,
    )
    .unwrap_err();
    assert!(matches!(err, MediaError::Malformed(_)));
}

#[test]
fn dash_single_segment_at_max_start_number_still_parses() {
    let manifest = parse_dash(
        "https://cdn.example/manifest.mpd",
        r#"<MPD type="static" mediaPresentationDuration="PT2S">
  <Period><AdaptationSet contentType="video"><Representation id="v" bandwidth="1">
    <SegmentTemplate timescale="1" duration="2" startNumber="18446744073709551615" media="seg-$Number$.m4s" />
  </Representation></AdaptationSet></Period>
</MPD>"#,
    )
    .unwrap();
    assert_eq!(manifest.renditions.len(), 1);
    assert_eq!(manifest.renditions[0].segments.len(), 1);
    assert_eq!(
        manifest.renditions[0].segments[0].sequence,
        18446744073709551615
    );
}

#[test]
fn dash_template_width_beyond_cap_is_refused() {
    let err = parse_dash(
        "https://cdn.example/manifest.mpd",
        r#"<MPD type="static" mediaPresentationDuration="PT2S">
  <Period><AdaptationSet contentType="video"><Representation id="v" bandwidth="1">
    <SegmentTemplate timescale="1" duration="2" media="seg-$Number%010000000d$.m4s" />
  </Representation></AdaptationSet></Period>
</MPD>"#,
    )
    .unwrap_err();
    assert!(matches!(err, MediaError::Malformed(_)));

    let manifest = parse_dash(
        "https://cdn.example/manifest.mpd",
        r#"<MPD type="static" mediaPresentationDuration="PT2S">
  <Period><AdaptationSet contentType="video"><Representation id="v" bandwidth="1">
    <SegmentTemplate timescale="1" duration="2" media="seg-$Number%020d$.m4s" />
  </Representation></AdaptationSet></Period>
</MPD>"#,
    )
    .unwrap();
    assert!(manifest.renditions[0].segments[0]
        .url
        .contains("00000000000000000001"));
}

fn test_paths(root: &Path) -> Paths {
    Paths {
        root: root.into(),
        db_file: root.join("udm.redb"),
        log_file: root.join("logs/udm.log"),
        temp_dir: root.join("tmp"),
        default_download_dir: root.join("downloads"),
        portable: true,
        exe_dir: Some(root.into()),
    }
}

fn test_engine(root: &Path) -> Engine {
    EngineBuilder::new()
        .paths(test_paths(root))
        .settings(Settings {
            http3_enabled: false,
            use_system_proxy: false,
            learn_alt_svc: false,
            ..Settings::default()
        })
        .build()
        .unwrap()
}

#[test]
fn download_plan_enqueues_original_objects_through_real_usagi_engine() {
    let dir = tempfile::tempdir().unwrap();
    let engine = test_engine(dir.path());
    let manifest = parse_dash(
        "https://cdn.example/manifest.mpd",
        &read_fixture("dash-clear.mpd"),
    )
    .unwrap();
    let plan = plan_dash_download(&manifest, Some("v720"), &["en"]).unwrap();
    let dest = dir.path().join("media-output");
    let ids = enqueue_download_plan(&engine, &plan, &dest, true).unwrap();
    assert_eq!(ids.len(), plan.items.len());

    let snapshot = engine.snapshot();
    assert_eq!(snapshot.len(), plan.items.len());
    assert!(snapshot.iter().all(|task| task.state == TaskState::Paused));
    assert!(snapshot
        .iter()
        .all(|task| Path::new(&task.dest_dir) == dest.as_path()));
    assert!(snapshot
        .iter()
        .any(|task| task.filename == "video-HD-video-000001.m4s"));
    assert!(snapshot
        .iter()
        .any(|task| task.filename == "subtitle-English-000001.vtt"));
    assert!(snapshot
        .iter()
        .all(|task| task.segments_total == 1 || task.segments_total == 0));
    engine.shutdown();
}
