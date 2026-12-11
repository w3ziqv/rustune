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
