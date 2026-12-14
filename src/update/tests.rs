use super::*;
use serde_json::json;

fn release(tag: &str) -> serde_json::Value {
    json!({"tag_name":tag,"draft":false,"prerelease":true,"assets":[]})
}

#[test]
fn latest_public_numeric_tag_includes_github_prereleases_but_ignores_drafts_and_old_versions() {
    let mut draft = release("v1.0.0");
    draft["draft"] = json!(true);
    let list = json!([
        release("v0.9.9"),
        release("v0.9.10"),
        draft,
        release("v0.9.20-rc.1"),
        release("v0.8.0")
    ]);
    let found = latest(&list.to_string().into_bytes(), "0.9.0")
        .unwrap()
        .unwrap();
    assert_eq!(found.version(), "0.9.10");
    assert!(
        latest(&list.to_string().into_bytes(), "0.10.0")
            .unwrap()
            .is_none()
    );
    assert!(latest(b"{}", "0.9.0").is_err());
}
#[test]
fn asset_selection_requires_unique_matching_name_digest_size_and_channel() {
    let mut r = release("v0.9.1");
    let arch = json!({"name":"rustune-applemusic-bin-0.9.1-1-x86_64.pkg.tar.zst","state":"uploaded","size":3,"digest":format!("sha256:{}","a".repeat(64))});
    let mut valid = |a: serde_json::Value, channel| {
        r["assets"] = a;
        latest(&serde_json::to_vec(&[&r]).unwrap(), "0.9.0")
            .unwrap()
            .unwrap()
            .asset(channel)
            .is_ok()
    };

    assert!(valid(json!([arch]), Channel::Arch));
    assert!(!valid(json!([arch]), Channel::Home));
    let mut second = arch.clone();
    second["name"] = json!("rustune-applemusic-bin-0.9.1-2-x86_64.pkg.tar.zst");
    assert!(valid(json!([second]), Channel::Arch));
    assert!(!valid(json!([arch, arch]), Channel::Arch));
    for (field, val) in [
        ("size", json!(0)),
        ("size", json!(999999999)),
        ("digest", json!(null)),
        ("digest", json!("sha256:a")),
        ("name", json!("../evil.pkg.tar.zst")),
        ("state", json!("new")),
    ] {
        let mut bad = arch.clone();
        bad[field] = val;
        assert!(!valid(json!([bad]), Channel::Arch));
    }
}
#[test]
fn damaged_or_incomplete_download_never_activates() {
    let file = Asset {
        name: "fixture".into(),
        size: 3,
        digest: Some(
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        ),
        state: "uploaded".into(),
    };
    assert!(file.verify(b"abc").is_ok());
    assert!(file.verify(b"abd").is_err());
    assert!(file.verify(b"ab").is_err());
}

#[test]
fn cache_is_a_version_hint_only_and_redirects_stay_on_github() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("release");
    for invalid in ["../../other", "0.9.4\n", "0.9.1-rc.2", "file:///tmp/other"] {
        std::fs::write(&path, invalid).unwrap();
        assert_eq!(cached(&path), None);
    }
    std::fs::write(&path, "999.0.0").unwrap();
    assert_eq!(cached(&path), Some(Some("999.0.0".into())));
    std::fs::write(&path, "0.1.0").unwrap();
    assert_eq!(cached(&path), Some(None));
    for url in [
        "https://github.com.invalid/",
        "http://github.com/",
        "https://example.com/",
        "https://github.com:444/",
    ] {
        assert!(!trusted(&url.parse().unwrap()));
    }
    assert!(trusted(
        &"https://release-assets.githubusercontent.com/asset"
            .parse()
            .unwrap()
    ));
}

#[tokio::test]
#[ignore = "online release metadata from the public Rustune repository"]
async fn public_feed_can_be_checked_anonymously() {
    let result = fetch(&client().unwrap(), API, 2 * 1024 * 1024, 10)
        .await
        .unwrap();
    let release = latest(&result, "0.0.0").unwrap().unwrap();
    assert!(release.asset(Channel::Home).is_ok());
}
