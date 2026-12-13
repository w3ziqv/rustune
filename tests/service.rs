use rustune::{
    config::{Config, Paths, PerformanceMode},
    ipc::{self, Request},
    model::Track,
};
use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::fs::PermissionsExt,
    process::{Child, Command, Stdio},
    time::Duration,
};
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[tokio::test]
async fn fresh_daemon_keeps_directories_and_socket_private_with_a_permissive_umask() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths {
        config: dir.path().join("config/rustune"),
        data: dir.path().join("data/rustune"),
        cache: dir.path().join("cache/rustune"),
        runtime: dir.path().join("run/rustune"),
    };
    let mut daemon = tokio::process::Command::new("sh")
        .args(["-c", r#"umask 000; exec "$@""#, "rustune-service"])
        .arg(env!("CARGO_BIN_EXE_rustune"))
        .arg("daemon")
        .env("XDG_CONFIG_HOME", dir.path().join("config"))
        .env("XDG_DATA_HOME", dir.path().join("data"))
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .env("XDG_RUNTIME_DIR", dir.path().join("run"))
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            format!("unix:path={}/no-bus", dir.path().display()),
        )
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while ipc::request(&paths, &Request::Status).await.is_err() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    for path in [&paths.config, &paths.data, &paths.cache, &paths.runtime] {
        for component in [path.as_path(), path.parent().unwrap()] {
            assert_eq!(
                fs::metadata(component).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
    }
    assert_eq!(
        fs::metadata(paths.socket()).unwrap().permissions().mode() & 0o777,
        0o600
    );
    ipc::request(&paths, &Request::Shutdown).await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_secs(5), daemon.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
}

#[tokio::test]
async fn real_service_persists_queue_pushes_updates_and_obeys_mpris() {
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths {
        config: dir.path().join("config/rustune"),
        data: dir.path().join("data/rustune"),
        cache: dir.path().join("cache/rustune"),
        runtime: dir.path().join("run/rustune"),
    };
    paths.init().unwrap();
    let config = Config::default();
    config.save(&paths).unwrap();
    let mut bus = Process(
        Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let mut address = String::new();
    BufReader::new(bus.0.stdout.take().unwrap())
        .read_line(&mut address)
        .unwrap();
    let address = address.trim();
    let spawn = || {
        Process(
            Command::new(env!("CARGO_BIN_EXE_rustune"))
                .arg("daemon")
                .env("XDG_CONFIG_HOME", dir.path().join("config"))
                .env("XDG_DATA_HOME", dir.path().join("data"))
                .env("XDG_CACHE_HOME", dir.path().join("cache"))
                .env("XDG_RUNTIME_DIR", dir.path().join("run"))
                .env("DBUS_SESSION_BUS_ADDRESS", address)
                .stdout(Stdio::null())
                .stderr(Stdio::inherit())
                .spawn()
                .unwrap(),
        )
    };
    let mut daemon = spawn();
    for _ in 0..100 {
        if ipc::request(&paths, &Request::Status).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let status = ipc::request(&paths, &Request::Status).await.unwrap();
    assert_eq!(
        status["playback"]["volume"], 0.7,
        "idle volume must match config"
    );
    assert_eq!(
        status["browser_pid"],
        serde_json::Value::Null,
        "idle must not launch Chromium"
    );
    {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut socket = tokio::net::UnixStream::connect(paths.socket())
            .await
            .unwrap();
        socket.write_u32(65537).await.unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), socket.read(&mut [0]))
                .await
                .expect("reject from header alone")
                .unwrap(),
            0
        );
    }
    let mut stream = tokio::net::UnixStream::connect(paths.socket())
        .await
        .unwrap();
    ipc::write_frame(&mut stream, &Request::Subscribe)
        .await
        .unwrap();
    ipc::read_frame(&mut stream).await.unwrap();
    ipc::request(&paths, &Request::Profile(PerformanceMode::Minimal))
        .await
        .unwrap();
    let update = tokio::time::timeout(Duration::from_secs(2), ipc::read_frame(&mut stream))
        .await
        .unwrap()
        .unwrap();
    assert!(String::from_utf8(update).unwrap().contains("minimal"));
    drop(stream);
    for request in [
        Request::Artwork(false),
        Request::Lyrics(false),
        Request::CatalogCountry("US".into()),
    ] {
        ipc::request(&paths, &request).await.unwrap();
    }
    // IPC acknowledges the in-memory update; persistence runs independently.
    // Wait for the actual disk result instead of racing the config writer.
    let updated = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let saved = Config::load(&paths).unwrap();
            if !saved.artwork && !saved.lyrics && saved.catalog_country == "US" {
                break saved;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("config writer must persist all accepted settings");
    assert!(!updated.artwork && !updated.lyrics);
    assert_eq!(updated.catalog_country, "US");
    assert_eq!(
        ipc::request(&paths, &Request::Status).await.unwrap()["catalog_country"],
        "US"
    );
    for request in [
        Request::Artwork(true),
        Request::Lyrics(true),
        Request::CatalogCountry("PL".into()),
    ] {
        ipc::request(&paths, &request).await.unwrap();
    }
    for id in ["a", "b", "c"] {
        let track = Track {
            id: id.into(),
            kind: "songs".into(),
            title: id.into(),
            ..Track::default()
        };
        ipc::request(
            &paths,
            &Request::Enqueue {
                track,
                next: false,
                play: false,
            },
        )
        .await
        .unwrap();
    }
    let entries = ipc::request(
        &paths,
        &Request::QueuePage {
            offset: 0,
            annotated: false,
        },
    )
    .await
    .unwrap();
    ipc::request(
        &paths,
        &ipc::queue_action(
            entries["revision"].as_u64().unwrap(),
            ipc::QueueAction::Move {
                entry_id: entries["items"][2]["entry_id"].as_u64().unwrap(),
                before: entries["items"][0]["entry_id"].as_u64(),
            },
        ),
    )
    .await
    .unwrap();
    let page = ipc::request(
        &paths,
        &Request::QueuePage {
            offset: 0,
            annotated: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(page["items"][0]["id"], "c");
    assert!(
        ipc::request(&paths, &Request::Play).await.is_err(),
        "missing native engine must fail clearly"
    );
    assert_eq!(
        ipc::request(&paths, &Request::Status).await.unwrap()["browser_pid"],
        serde_json::Value::Null
    );
    let get = Command::new("busctl")
        .arg(format!("--address={address}"))
        .args([
            "get-property",
            "org.mpris.MediaPlayer2.rustune",
            "/org/mpris/MediaPlayer2",
            "org.mpris.MediaPlayer2.Player",
            "Volume",
        ])
        .output()
        .unwrap();
    assert!(
        get.status.success(),
        "{}",
        String::from_utf8_lossy(&get.stderr)
    );
    assert!(String::from_utf8_lossy(&get.stdout).contains("0.7"));
    let result = tokio::process::Command::new("busctl")
        .arg(format!("--address={address}"))
        .args([
            "set-property",
            "org.mpris.MediaPlayer2.rustune",
            "/org/mpris/MediaPlayer2",
            "org.mpris.MediaPlayer2.Player",
            "Shuffle",
            "b",
            "true",
        ])
        .output()
        .await
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        ipc::request(&paths, &Request::Status).await.unwrap()["shuffle"],
        true
    );
    let style: Request =
        serde_json::from_value(serde_json::json!({"command":"artwork_style","args":"smooth"}))
            .unwrap();
    let appearance = ipc::request(&paths, &style).await.unwrap();
    assert_eq!(appearance["appearance"]["artwork_style"], "smooth");
    for _ in 0..100 {
        if Config::load(&paths).unwrap().artwork_style == rustune::config::ArtworkStyle::Smooth {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        Config::load(&paths).unwrap().artwork_style,
        rustune::config::ArtworkStyle::Smooth
    );
    let before_restart = ipc::request(
        &paths,
        &Request::QueuePage {
            offset: 0,
            annotated: false,
        },
    )
    .await
    .unwrap();
    let journal = paths.data.join("playlist-writes.json");
    let fixture = br#"{"version":1,"records":[]}"#;
    fs::write(&journal, fixture).unwrap();
    let state = paths.data.join("state.json");
    let saved = || serde_json::from_slice::<serde_json::Value>(&fs::read(&state).unwrap()).unwrap();
    let before = saved();
    for request in [
        Request::RecordSearch("older".into()),
        Request::RecordSearch("recent".into()),
        Request::SaveHistory(false),
        Request::RecordSearch("never-persist".into()),
        Request::DeleteHistory("older".into()),
    ] {
        ipc::request(&paths, &request).await.unwrap();
    }
    assert_eq!(
        ipc::request(&paths, &Request::History).await.unwrap(),
        serde_json::json!(["recent"])
    );
    assert_eq!(saved()["receipts"], before["receipts"]);
    assert_eq!(saved()["queue"], before["queue"]);
    assert!(
        !fs::read_to_string(&state)
            .unwrap()
            .contains("never-persist")
    );
    ipc::request(&paths, &Request::Stop).await.unwrap();
    for _ in 0..100 {
        if daemon.0.try_wait().unwrap().is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let _daemon = spawn();
    for _ in 0..100 {
        if ipc::request(&paths, &Request::Status).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let restored = ipc::request(
        &paths,
        &Request::QueuePage {
            offset: 0,
            annotated: false,
        },
    )
    .await
    .unwrap();
    assert_eq!(restored["items"], before_restart["items"]);
    assert!(!Config::load(&paths).unwrap().save_history);
    ipc::request(&paths, &Request::RecordSearch("still-disabled".into()))
        .await
        .unwrap();
    assert_eq!(
        ipc::request(&paths, &Request::History).await.unwrap(),
        serde_json::json!(["recent"])
    );
    ipc::request(&paths, &Request::ClearHistory).await.unwrap();
    assert_eq!(saved()["history"], serde_json::json!([]));
    assert_eq!(saved()["queue"], before["queue"]);
    assert_eq!(fs::read(&journal).unwrap(), fixture);
    assert_eq!(restored["total"], 3);
    assert_eq!(
        ipc::request(&paths, &Request::Status).await.unwrap()["appearance"]["artwork_style"],
        "smooth"
    );
    ipc::request(&paths, &Request::Stop).await.unwrap();
}
