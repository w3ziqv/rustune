use rustune::ipc::{self, Request};
use serde_json::{Value, json};
use std::process::Command;
use tokio::{
    net::UnixListener,
    time::{Duration, timeout},
};

fn command(home: &std::path::Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_rustune"));
    cmd.env("HOME", home)
        .env("XDG_RUNTIME_DIR", home)
        .arg("now");
    cmd
}

#[test]
fn offline_does_not_start_the_service() {
    let home = tempfile::tempdir().unwrap();
    let out = command(home.path()).output().unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("not running"));
    assert!(!home.path().join("rustune").exists());
}

async fn run(args: &[&str], updates: Vec<Value>) -> std::process::Output {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join("rustune")).unwrap();
    let listener = UnixListener::bind(home.path().join("rustune/service.sock")).unwrap();
    let watch = args.contains(&"--watch");
    let mut cmd = command(home.path());
    cmd.args(args);
    let client = tokio::task::spawn_blocking(move || cmd.output().unwrap());
    let (mut socket, _) = timeout(Duration::from_secs(5), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let request: Request =
        serde_json::from_slice(&ipc::read_frame(&mut socket).await.unwrap()).unwrap();
    assert!(matches!(
        (watch, request),
        (true, Request::Subscribe) | (false, Request::Status)
    ));
    for data in updates {
        ipc::write_frame(&mut socket, &json!({"ok":true,"data":data}))
            .await
            .unwrap();
    }
    drop(socket);
    client.await.unwrap()
}

#[tokio::test]
async fn text_stays_on_one_line() {
    let paused = json!({"playback": {
        "phase": "paused",
        "track": {"artist": "Björk\n", "title": "Jóga\u{1b}\r"}
    }});
    let out = run(&[], vec![paused]).await;
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "Paused: Björk - Jóga\n"
    );
    let out = run(&[], vec![json!({"playback":{"phase":"stopped"}})]).await;
    assert_eq!(out.stdout, b"Stopped\n");
}

#[tokio::test]
async fn watch_filters_position_ticks_but_keeps_duplicate_occurrences() {
    let snapshot = |entry, phase, position| {
        json!({
            "current_entry_id": entry,
            "audio_error": "private",
            "playback": {
                "phase": phase,
                "position": position,
                "track": {"artist": "A", "title": "T", "album": "B", "url": "private"}
            }
        })
    };
    let out = run(
        &["--watch", "--json"],
        vec![
            snapshot(1, "playing", 0),
            snapshot(1, "playing", 1),
            snapshot(2, "playing", 0),
            snapshot(2, "paused", 0),
        ],
    )
    .await;
    assert!(!out.status.success()); // The service closed the subscription.
    let lines: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(
        lines[0],
        json!({"phase":"playing","entry_id":1,"artist":"A","title":"T","album":"B"})
    );
    assert_eq!(lines[1]["entry_id"], 2);
    assert_eq!(lines[2]["phase"], "paused");
}

#[tokio::test]
async fn empty_snapshot_keeps_all_json_fields() {
    let output = run(&["--json"], vec![json!({"playback":{"phase":"stopped"}})]).await;
    assert!(output.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        json!({"phase":"stopped","entry_id":null,"artist":null,"title":null,"album":null})
    );
}

#[tokio::test]
async fn reconnect_clears_stale_metadata_and_resubscribes_after_restart() {
    use tokio::io::{AsyncBufReadExt, BufReader};
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("rustune");
    let path = dir.join("service.sock");
    let mut cmd = tokio::process::Command::from(command(home.path()));
    let mut watcher = cmd
        .args(["--watch", "--reconnect", "--json"])
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(watcher.stdout.take().unwrap()).lines();
    let offline =
        json!({"phase":"disconnected","entry_id":null,"artist":null,"title":null,"album":null});
    let next = async |lines: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>| {
        let line = timeout(Duration::from_secs(6), lines.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };
    assert_eq!(next(&mut lines).await, offline);
    assert!(!dir.exists());
    std::fs::create_dir(&dir).unwrap();
    for _ in 0..2 {
        let listener = UnixListener::bind(&path).unwrap();
        let start = std::time::Instant::now();
        let (mut client, _) = timeout(Duration::from_secs(6), listener.accept())
            .await
            .unwrap()
            .unwrap();
        assert!(start.elapsed() >= Duration::from_millis(200));
        assert!(matches!(
            serde_json::from_slice::<Request>(&ipc::read_frame(&mut client).await.unwrap())
                .unwrap(),
            Request::Subscribe
        ));
        ipc::write_frame(
            &mut client,
            &json!({"ok":true,"data":{"playback":{
                "phase":"playing","track":{"title":"Same title","artist":"A"}
            }}}),
        )
        .await
        .unwrap();
        assert_eq!(next(&mut lines).await["title"], "Same title");
        drop(listener);
        std::fs::remove_file(&path).unwrap();
        drop(client);
        assert_eq!(next(&mut lines).await, offline);
    }
    watcher.kill().await.unwrap();
}

#[test]
fn reconnect_requires_watch() {
    let home = tempfile::tempdir().unwrap();
    let output = command(home.path()).arg("--reconnect").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--watch"));
    assert!(!home.path().join("rustune").exists());
}
