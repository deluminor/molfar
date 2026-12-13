use super::*;

const FEED: &[u8] = include_bytes!("fixtures/feed.json");
const KEY: &str = include_str!("fixtures/public-key.txt");
const PACKAGE: &[u8] = include_bytes!("fixtures/package.txt");
const STABLE_FEED: &[u8] = include_bytes!("fixtures/stable-feed.json");
const STABLE_KEY: &str = include_str!("fixtures/stable-public-key.txt");
const STABLE_ENDPOINT: &str =
    "https://github.com/deluminor/molfar/releases/latest/download/molfar-native-stable.json";
const TARGETS: [&str; 6] = [
    "darwin-aarch64-app",
    "darwin-x86_64-app",
    "windows-x86_64-nsis",
    "linux-x86_64-appimage",
    "linux-x86_64-deb",
    "linux-x86_64-rpm",
];
fn config(version: &str) -> Config {
    Config::new(
        "https://updates.example.test/native-preview/molfar-native-preview.json",
        KEY,
        version,
        Channel::Preview,
    )
    .unwrap()
}
fn stable_config(version: &str) -> Config {
    Config::new(STABLE_ENDPOINT, STABLE_KEY, version, Channel::Stable).unwrap()
}
fn stable_manifest() -> serde_json::Value {
    let envelope: Envelope = serde_json::from_slice(STABLE_FEED).unwrap();
    serde_json::from_slice(&STANDARD.decode(envelope.payload).unwrap()).unwrap()
}

#[test]
fn channel_follows_the_pre_release_part_of_the_version() {
    for (version, channel) in [
        ("2.0.0", Channel::Stable),
        ("2.0.0+ci-1", Channel::Stable),
        ("2.0.1-preview.1", Channel::Preview),
        ("2.0.1-preview.1+ci-1", Channel::Preview),
    ] {
        assert_eq!(
            Channel::for_version(&Version::parse(version).unwrap()),
            channel,
            "{version}"
        );
    }
}
#[test]
fn signed_tauri_key_and_packages_work_for_each_native_target() {
    for target in TARGETS {
        let update = verify_feed(FEED, &config("0.16.0-preview.1"), target)
            .unwrap()
            .unwrap();
        assert_eq!(update.version.to_string(), "0.16.0-preview.2");
        verify(PACKAGE, &update.artifact.signature, KEY).unwrap();
        assert!(verify(b"tampered package", &update.artifact.signature, KEY).is_err());
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(PACKAGE).unwrap();
        update.verify_file(file.path()).unwrap();
        file.as_file_mut().set_len(0).unwrap();
        assert!(update.verify_file(file.path()).is_err());
    }
}
#[test]
fn modified_feed_cannot_redirect_a_valid_package_or_invent_a_new_version() {
    let mut envelope: serde_json::Value = serde_json::from_slice(FEED).unwrap();
    let mut payload: serde_json::Value = serde_json::from_slice(
        &STANDARD
            .decode(envelope["payload"].as_str().unwrap())
            .unwrap(),
    )
    .unwrap();
    payload["version"] = serde_json::json!("99.0.0");
    envelope["payload"] = serde_json::json!(STANDARD.encode(serde_json::to_vec(&payload).unwrap()));
    assert!(verify_feed(
        &serde_json::to_vec(&envelope).unwrap(),
        &config("0.16.0-preview.1"),
        "darwin-aarch64-app"
    )
    .unwrap_err()
    .contains("signature verification failed"));
}
#[test]
fn equal_older_and_final_versions_are_never_downgraded_to_a_preview() {
    for current in ["0.16.0-preview.2", "0.16.0-preview.10", "0.16.0", "0.17.0"] {
        assert!(verify_feed(FEED, &config(current), "darwin-aarch64-app")
            .unwrap()
            .is_none());
    }
}
#[test]
fn another_architecture_is_not_used_when_a_target_is_missing() {
    assert!(
        verify_feed(FEED, &config("0.16.0-preview.1"), "windows-aarch64-nsis")
            .unwrap_err()
            .contains("No native update package")
    );
}
#[test]
fn wrong_application_and_channel_are_rejected_even_in_a_signed_payload() {
    let envelope: Envelope = serde_json::from_slice(FEED).unwrap();
    let payload = STANDARD.decode(envelope.payload).unwrap();
    for field in ["app_id", "channel"] {
        let mut manifest: serde_json::Value = serde_json::from_slice(&payload).unwrap();
        manifest[field] = serde_json::json!("production-tauri");
        assert!(select(
            serde_json::from_value(manifest).unwrap(),
            &config("0.16.0-preview.1"),
            "darwin-aarch64-app"
        )
        .unwrap_err()
        .contains("different application or release channel"));
    }
}
#[test]
fn update_endpoints_require_https_and_a_valid_embedded_key() {
    for endpoint in [
        "http://updates.example.test/latest.json",
        "file:///tmp/update",
        "https://user:password@example.test/latest.json",
    ] {
        assert!(Config::new(endpoint, KEY, "0.16.0", Channel::Preview).is_err());
    }
    assert!(Config::new(
        "https://updates.example.test/latest.json",
        "invalid key",
        "0.16.0",
        Channel::Stable
    )
    .is_err());
}
#[test]
fn unsigned_tauri_production_feed_is_never_accepted_as_native() {
    assert!(verify_feed(
        br#"{"version":"99.0.0","platforms":{}}"#,
        &config("0.16.0-preview.1"),
        "darwin-aarch64-app"
    )
    .is_err());
}
#[test]
fn stable_channel_accepts_a_signed_stable_feed_for_each_native_target() {
    for target in TARGETS {
        let update = verify_feed(STABLE_FEED, &stable_config("2.0.0"), target)
            .unwrap()
            .unwrap();
        assert_eq!(update.version.to_string(), "2.0.1");
        assert!(update
            .artifact
            .url
            .starts_with("https://github.com/deluminor/molfar/releases/download/v2.0.1/"));
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(PACKAGE).unwrap();
        update.verify_file(file.path()).unwrap();
    }
    for current in ["2.0.1", "2.1.0"] {
        assert!(
            verify_feed(STABLE_FEED, &stable_config(current), "linux-x86_64-deb")
                .unwrap()
                .is_none()
        );
    }
}
#[test]
fn stable_and_preview_channels_reject_each_others_feeds() {
    let stable_with_preview_key =
        Config::new(STABLE_ENDPOINT, KEY, "0.16.0-preview.1", Channel::Stable).unwrap();
    assert!(
        verify_feed(FEED, &stable_with_preview_key, "darwin-aarch64-app")
            .unwrap_err()
            .contains("different application or release channel")
    );
    let preview_with_stable_key = Config::new(
        "https://updates.example.test/molfar-native-preview.json",
        STABLE_KEY,
        "2.0.0-preview.1",
        Channel::Preview,
    )
    .unwrap();
    assert!(
        verify_feed(STABLE_FEED, &preview_with_stable_key, "darwin-aarch64-app")
            .unwrap_err()
            .contains("different application or release channel")
    );
}
#[test]
fn stable_channel_rejects_a_pre_release_version_even_in_a_signed_payload() {
    for version in ["2.1.0-preview.1", "2.1.0-rc.1"] {
        let mut manifest = stable_manifest();
        manifest["version"] = serde_json::json!(version);
        assert!(select(
            serde_json::from_value(manifest).unwrap(),
            &stable_config("2.0.0"),
            "darwin-aarch64-app"
        )
        .unwrap_err()
        .contains("pre-release"));
    }
}
#[test]
fn a_feed_signed_by_another_key_is_rejected() {
    let stable_with_preview_key =
        Config::new(STABLE_ENDPOINT, KEY, "2.0.0", Channel::Stable).unwrap();
    assert!(
        verify_feed(STABLE_FEED, &stable_with_preview_key, "darwin-aarch64-app")
            .unwrap_err()
            .contains("signature verification failed")
    );
}
#[test]
fn empty_or_garbage_feed_signatures_are_rejected() {
    for signature in [
        String::new(),
        "garbage".into(),
        STANDARD.encode("untrusted comment: forged\nnot a signature\n"),
    ] {
        let mut envelope: serde_json::Value = serde_json::from_slice(STABLE_FEED).unwrap();
        envelope["signature"] = serde_json::json!(signature);
        assert!(verify_feed(
            &serde_json::to_vec(&envelope).unwrap(),
            &stable_config("2.0.0"),
            "darwin-aarch64-app"
        )
        .is_err());
    }
}
