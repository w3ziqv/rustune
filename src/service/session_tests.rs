use super::*;
use crate::{
    ipc::{QueueAction, queue_action},
    model::PlaybackPhase,
    queue::QueueContext,
};
async fn commit(e: &mut Engine, action: QueueAction) -> Result<()> {
    e.handle(queue_action(e.queue.revision, action)).await?;
    if let Some(done) = e.disk_events.recv().await {
        e.disk_complete(done).await;
    }
    Ok(())
}
#[tokio::test]
async fn failed_disk_commit_leaves_session_untouched_and_retry_is_idempotent() {
    let (_dir, mut e) = super::tests::engine();
    let old = e.queue.revision;
    let request = Request::QueueAction {
        key: "same-key".into(),
        revision: old,
        action: QueueAction::Append {
            tracks: vec![Track {
                id: "42".into(),
                kind: "songs".into(),
                ..Track::default()
            }],
            context: QueueContext::single(),
        },
    };
    std::fs::create_dir(e.paths.data.join("state.json")).unwrap();
    e.handle(request.clone()).await.unwrap();
    let done = e.disk_events.recv().await.unwrap();
    e.disk_complete(done).await;
    assert_eq!(e.queue.revision, old);
    assert_eq!(e.queue.tracks.len(), 3);
    std::fs::remove_dir(e.paths.data.join("state.json")).unwrap();
    e.handle(request.clone()).await.unwrap();
    let done = e.disk_events.recv().await.unwrap();
    e.disk_complete(done).await;
    assert_eq!(e.queue.tracks.len(), 4);
    e.handle(request).await.unwrap();
    assert_eq!(e.queue.tracks.len(), 4);
    assert!(e.pending.is_none());
}
#[tokio::test]
async fn queue_commit_and_audio_failure_are_distinct_and_undo_restores_without_autoplay() {
    let (_dir, mut e) = super::tests::engine();
    // A real start can still fail after validation and a successful disk write.
    e.factory = Arc::new(crate::backend::testing::Controlled::default());
    e.handle(queue_action(
        e.queue.revision,
        QueueAction::PlayContext {
            tracks: vec![Track {
                id: "42".into(),
                kind: "songs".into(),
                ..Track::default()
            }],
            context: QueueContext::single(),
            start: 0,
            shuffle: false,
        },
    ))
    .await
    .unwrap();
    let done = e.disk_events.recv().await.unwrap();
    e.factory = Arc::new(NativeFactory::default());
    e.disk_complete(done).await;
    assert!(e.operation.as_ref().unwrap().replaced_queue);
    assert_eq!(e.queue.tracks.len(), 1);
    assert_eq!(e.playback.phase, PlaybackPhase::Failed);
    assert!(!e.playback.playing);
    commit(&mut e, QueueAction::Undo).await.unwrap();
    assert_eq!(e.queue.tracks.len(), 3);
    assert_eq!(e.playback.phase, PlaybackPhase::Stopped);
}
#[tokio::test]
async fn append_and_clear_do_not_change_pause_position_or_repeat() {
    let (_dir, mut e) = super::tests::engine();
    e.playback.position = 17.0;
    e.playback.phase = PlaybackPhase::Paused;
    e.queue.repeat = Repeat::All;
    commit(
        &mut e,
        QueueAction::Append {
            tracks: vec![Track {
                id: "42".into(),
                kind: "songs".into(),
                ..Track::default()
            }],
            context: QueueContext::single(),
        },
    )
    .await
    .unwrap();
    commit(&mut e, QueueAction::ClearUpcoming).await.unwrap();
    assert_eq!(e.queue.tracks.len(), 1);
    assert_eq!(e.playback.position, 17.0);
    assert_eq!(e.playback.phase, PlaybackPhase::Paused);
    assert_eq!(e.queue.repeat, Repeat::All);
    assert_eq!(e.queue.candidate(false), None);
}

#[tokio::test]
async fn controlled_worker_preserves_pause_thresholds_reports_failure_and_rejects_old_events() {
    use crate::backend::testing::Controlled;
    let (_dir, mut e) = super::tests::engine();
    let driver = std::sync::Arc::new(Controlled::default());
    e.factory = driver.clone();
    e.queue.clear();
    for id in ["1", "2", "3"] {
        e.queue
            .push(Track {
                id: id.into(),
                kind: "songs".into(),
                ..Track::default()
            })
            .unwrap();
    }
    e.queue.current = Some(0);
    e.handle(Request::Play).await.unwrap();
    let generation = e.audio_generation;
    driver
        .emit(Event::Ready {
            duration: 60.0,
            sample_rate: 44100,
            channels: 2,
        })
        .await;
    let (g, event) = e.events.recv().await.unwrap();
    e.native_event(g, event).await;
    driver
        .emit(Event::State {
            playing: true,
            position: 5.0,
            encrypted_packets: 1,
            decoded_frames: 1,
            nonzero_samples: 1,
        })
        .await;
    let (g, event) = e.events.recv().await.unwrap();
    e.native_event(g, event).await;
    assert_eq!(e.playback.phase, PlaybackPhase::Playing);
    e.handle(Request::Pause).await.unwrap();
    e.handle(Request::Next).await.unwrap();
    let done = e.disk_events.recv().await.unwrap();
    e.disk_complete(done).await;
    assert_eq!(e.queue.current_track().unwrap().id, "2");
    assert!(driver.starts().last().unwrap().1);
    e.playback.position = 4.0;
    e.handle(Request::Previous).await.unwrap();
    assert_eq!(e.queue.current_track().unwrap().id, "2");
    assert!(
        driver
            .commands()
            .iter()
            .any(|v| v.contains("Seek {") && v.contains("position: 0.0"))
    );
    e.playback.position = 3.0;
    e.handle(Request::Previous).await.unwrap();
    let done = e.disk_events.recv().await.unwrap();
    e.disk_complete(done).await;
    assert_eq!(e.queue.current_track().unwrap().id, "1");
    assert!(driver.starts().last().unwrap().1);
    e.native_event(generation, Event::Error("old error".into()))
        .await;
    assert!(e.audio_error.is_none());
    e.native_event(
        e.audio_generation,
        Event::Error("Synthetic audio failure".into()),
    )
    .await;
    assert_eq!(e.playback.phase, PlaybackPhase::Failed);
    assert_eq!(e.audio_error.as_deref(), Some("Synthetic audio failure"));
    e.handle(Request::Play).await.unwrap();
    assert!(e.audio_error.is_none());
}

async fn delayed_album(
    e: &mut Engine,
) -> (
    tokio::sync::oneshot::Sender<()>,
    tokio::sync::oneshot::Receiver<()>,
    tokio::task::JoinHandle<()>,
) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    e.catalog = std::sync::Arc::new(Catalog::with_origin(&origin));
    let (release, go) = tokio::sync::oneshot::channel();
    let (entered, started) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = [0; 8192];
        assert!(socket.read(&mut bytes).await.unwrap() > 0);
        let _ = entered.send(());
        let _ = go.await;
        let body=serde_json::json!({"results":[{"wrapperType":"collection","collectionType":"Album","collectionId":42,"collectionName":"Album","trackCount":1},{"kind":"song","trackId":99,"trackName":"Song"}]}).to_string();
        let _ = socket
            .write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            )
            .await;
    });
    (release, started, task)
}
fn album_request(e: &Engine, key: &str) -> Request {
    Request::Album {
        key: key.into(),
        revision: e.queue.revision,
        album: crate::catalog::album::AlbumRef {
            id: "42".into(),
            provider: "itunes".into(),
            storefront: "pl".into(),
            title: "Album".into(),
        },
        action: crate::ipc::AlbumAction::Append,
    }
}
#[tokio::test]
async fn slow_album_allows_pause_volume_and_cancellation_before_commit() {
    let (_dir, mut e) = super::tests::engine();
    e.queue.clear();
    e.queue
        .push(Track {
            id: "1".into(),
            kind: "songs".into(),
            ..Track::default()
        })
        .unwrap();
    e.queue.current = Some(0);
    let driver = std::sync::Arc::new(crate::backend::testing::Controlled::default());
    e.factory = driver.clone();
    e.handle(Request::Play).await.unwrap();
    let (release, started, http) = delayed_album(&mut e).await;
    let revision = e.queue.revision;
    e.handle(album_request(&e, "cancel-me")).await.unwrap();
    started.await.unwrap();
    tokio::time::timeout(
        std::time::Duration::from_millis(100),
        e.handle(Request::Pause),
    )
    .await
    .unwrap()
    .unwrap();
    tokio::time::timeout(
        std::time::Duration::from_millis(100),
        e.handle(Request::Volume(0.2)),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(driver.commands().iter().any(|c| c == "Pause(true)"));
    assert_eq!(e.playback.volume, 0.2);
    e.handle(Request::CancelOperation("cancel-me".into()))
        .await
        .unwrap();
    assert_eq!(e.queue.revision, revision);
    assert_eq!(e.queue.tracks.len(), 1);
    assert!(e.pending.is_none());
    release.send(()).unwrap();
    http.await.unwrap();
    assert_eq!(e.operation.as_ref().unwrap().phase, "cancelled");
}
#[tokio::test]
async fn late_album_does_not_overwrite_another_clients_edit_and_retry_survives_restart() {
    let (_dir, mut e) = super::tests::engine();
    let (release, started, http) = delayed_album(&mut e).await;
    e.handle(album_request(&e, "late-album")).await.unwrap();
    started.await.unwrap();
    commit(
        &mut e,
        QueueAction::Append {
            tracks: vec![Track {
                id: "4".into(),
                kind: "songs".into(),
                ..Track::default()
            }],
            context: QueueContext::single(),
        },
    )
    .await
    .unwrap();
    release.send(()).unwrap();
    http.await.unwrap();
    loop {
        let event = e.album_events.recv().await.unwrap();
        let done = matches!(event, operations::AlbumEvent::Done(..));
        e.album_event(event).await;
        if done {
            break;
        }
    }
    assert_eq!(e.queue.tracks.len(), 4);
    assert!(e.pending.is_none());
    assert_eq!(e.operation.as_ref().unwrap().phase, "failed");
    let request = Request::QueueAction {
        key: "durable-key".into(),
        revision: e.queue.revision,
        action: QueueAction::Append {
            tracks: vec![Track {
                id: "5".into(),
                kind: "songs".into(),
                ..Track::default()
            }],
            context: QueueContext::single(),
        },
    };
    e.handle(request.clone()).await.unwrap();
    let done = e.disk_events.recv().await.unwrap();
    e.disk_complete(done).await;
    let mut restored = Engine::new(e.config.clone(), e.paths.clone()).unwrap();
    restored.handle(request).await.unwrap();
    assert!(restored.pending.is_none());
    assert_eq!(restored.queue.tracks.len(), 5);
    assert_eq!(restored.playback.phase, PlaybackPhase::Stopped);
}
#[tokio::test]
async fn remove_current_hands_pause_to_successor_and_last_removal_stops() {
    let (_dir, mut e) = super::tests::engine();
    e.queue.clear();
    for id in ["1", "2"] {
        e.queue
            .push(Track {
                id: id.into(),
                kind: "songs".into(),
                ..Track::default()
            })
            .unwrap();
    }
    e.queue.current = Some(0);
    let driver = std::sync::Arc::new(crate::backend::testing::Controlled::default());
    e.factory = driver.clone();
    e.handle(Request::Play).await.unwrap();
    e.handle(Request::Pause).await.unwrap();
    let current = e.queue.current_entry_id().unwrap();
    commit(&mut e, QueueAction::RemoveAndAdvance { entry_id: current })
        .await
        .unwrap();
    assert_eq!(e.queue.current_track().unwrap().id, "2");
    assert!(driver.starts().last().unwrap().1);
    let current = e.queue.current_entry_id().unwrap();
    commit(&mut e, QueueAction::RemoveAndAdvance { entry_id: current })
        .await
        .unwrap();
    assert!(e.audio.is_none());
    assert_eq!(e.queue.current, None);
    assert_eq!(e.playback.phase, PlaybackPhase::Stopped);
}

#[tokio::test]
async fn eof_during_replacement_does_not_skip_new_first_track_and_stop_cancels_pending_audio() {
    let (_dir, mut e) = super::tests::engine();
    let driver = std::sync::Arc::new(crate::backend::testing::Controlled::default());
    e.factory = driver.clone();
    e.queue.clear();
    e.queue
        .push(Track {
            id: "1".into(),
            kind: "songs".into(),
            ..Track::default()
        })
        .unwrap();
    e.queue.current = Some(0);
    e.handle(Request::Play).await.unwrap();
    let replacement = || QueueAction::PlayContext {
        tracks: vec![
            Track {
                id: "2".into(),
                kind: "songs".into(),
                ..Track::default()
            },
            Track {
                id: "3".into(),
                kind: "songs".into(),
                ..Track::default()
            },
        ],
        context: QueueContext::single(),
        start: 0,
        shuffle: false,
    };
    e.handle(crate::ipc::queue_action(e.queue.revision, replacement()))
        .await
        .unwrap();
    e.native_event(
        e.audio_generation,
        Event::Ended {
            position: 60.0,
            encrypted_packets: 1,
            decoded_frames: 1,
            nonzero_samples: 1,
        },
    )
    .await;
    let done = e.disk_events.recv().await.unwrap();
    e.disk_complete(done).await;
    assert!(e.pending.is_none());
    assert_eq!(e.queue.current_track().unwrap().id, "2");
    e.handle(crate::ipc::queue_action(e.queue.revision, replacement()))
        .await
        .unwrap();
    e.handle(Request::StopAudio).await.unwrap();
    let done = e.disk_events.recv().await.unwrap();
    e.disk_complete(done).await;
    assert!(e.audio.is_none());
    assert_eq!(e.playback.phase, PlaybackPhase::Stopped);
}

#[tokio::test]
async fn blocked_state_writer_does_not_block_pause_volume_or_status() {
    use nix::{sys::stat::Mode, unistd::mkfifo};
    let (_dir, mut e) = super::tests::engine();
    e.queue.clear();
    e.queue
        .push(Track {
            id: "1".into(),
            kind: "songs".into(),
            ..Track::default()
        })
        .unwrap();
    e.queue.current = Some(0);
    e.factory = std::sync::Arc::new(crate::backend::testing::Controlled::default());
    e.handle(Request::Play).await.unwrap();
    let file = e.paths.data.join("state.json");
    mkfifo(&file, Mode::S_IRUSR | Mode::S_IWUSR).unwrap();
    e.handle(crate::ipc::queue_action(
        e.queue.revision,
        QueueAction::Append {
            tracks: vec![Track {
                id: "2".into(),
                kind: "songs".into(),
                ..Track::default()
            }],
            context: QueueContext::single(),
        },
    ))
    .await
    .unwrap();
    for request in [Request::Pause, Request::Volume(0.3), Request::Status] {
        tokio::time::timeout(std::time::Duration::from_millis(100), e.handle(request))
            .await
            .unwrap()
            .unwrap();
    }
    let writer = tokio::task::spawn_blocking(move || {
        std::fs::write(file, b"invalid state").unwrap();
    });
    let done = e.disk_events.recv().await.unwrap();
    e.disk_complete(done).await;
    writer.await.unwrap();
    assert_eq!(e.queue.tracks.len(), 1);
    assert_eq!(e.playback.volume, 0.3);
    assert_eq!(e.operation.as_ref().unwrap().phase, "failed");
}

#[tokio::test]
async fn stale_duplicate_edit_cannot_target_a_different_occurrence() {
    let (_dir, mut e) = super::tests::engine();
    e.queue.clear();
    for _ in 0..2 {
        e.queue
            .push(Track {
                id: "1".into(),
                kind: "songs".into(),
                ..Track::default()
            })
            .unwrap();
    }
    let revision = e.queue.revision;
    let first = e.queue.tracks[0].entry_id;
    let second = e.queue.tracks[1].entry_id;
    commit(
        &mut e,
        QueueAction::MoveBy {
            entry_id: first,
            delta: 1,
        },
    )
    .await
    .unwrap();
    let stale = Request::QueueAction {
        key: "stale-delete".into(),
        revision,
        action: QueueAction::RemoveAndAdvance { entry_id: first },
    };
    assert!(e.handle(stale).await.is_err());
    assert_eq!(e.queue.tracks[0].entry_id, second);
    assert!(
        e.handle(Request::Remove(0)).await.is_err(),
        "Unchecked positional IPC must not edit a stale row"
    );
}

#[tokio::test]
async fn removal_after_stop_selects_successor_without_autoplay_and_stop_clears_old_error() {
    let (_dir, mut e) = super::tests::engine();
    e.queue.clear();
    for id in ["1", "2", "3"] {
        e.queue
            .push(Track {
                id: id.into(),
                kind: "songs".into(),
                ..Track::default()
            })
            .unwrap();
    }
    e.queue.current = Some(0);
    let driver = std::sync::Arc::new(crate::backend::testing::Controlled::default());
    e.factory = driver.clone();
    e.handle(Request::Play).await.unwrap();
    e.handle(Request::StopAudio).await.unwrap();
    let started = driver.starts().len();
    let id = e.queue.current_entry_id().unwrap();
    commit(&mut e, QueueAction::RemoveAndAdvance { entry_id: id })
        .await
        .unwrap();
    assert_eq!(e.queue.current_track().unwrap().id, "2");
    assert_eq!(driver.starts().len(), started);
    assert_eq!(e.playback.phase, PlaybackPhase::Stopped);
    e.fail_audio("Synthetic failure".into()).await;
    e.handle(Request::StopAudio).await.unwrap();
    assert!(e.audio_error.is_none());
}

#[tokio::test]
async fn renamed_but_unsynced_state_is_adopted_without_audio_and_locks_edits() {
    let (_dir, mut e) = super::tests::engine();
    let request = crate::ipc::queue_action(
        e.queue.revision,
        QueueAction::Append {
            tracks: vec![Track {
                id: "4".into(),
                kind: "songs".into(),
                ..Track::default()
            }],
            context: QueueContext::single(),
        },
    );
    e.handle(request.clone()).await.unwrap();
    let mut done = e.disk_events.recv().await.unwrap();
    done.result = Err(persistence::DurabilityUncertain.into());
    e.disk_complete(done).await;
    assert_eq!(e.queue.tracks.len(), 4);
    assert!(e.recovery_required);
    assert!(e.audio.is_none());
    assert_eq!(e.playback.phase, PlaybackPhase::Stopped);
    e.handle(request).await.unwrap();
    assert!(e.pending.is_none());
    assert!(
        e.handle(crate::ipc::queue_action(
            e.queue.revision,
            QueueAction::ClearUpcoming
        ))
        .await
        .is_err()
    );
    assert_eq!(e.queue.tracks.len(), 4);
    assert!(
        e.handle(Request::RecoverState).await.is_err(),
        "A valid installed state must be reconciled on restart, not renamed as corrupt"
    );
    let restored = Engine::new(e.config.clone(), e.paths.clone()).unwrap();
    assert_eq!(restored.queue.tracks.len(), 4);
    assert!(!restored.recovery_required);
}

#[tokio::test]
async fn failed_batch_can_retry_with_same_key_without_duplicate_commit() {
    let (_dir, mut e) = super::tests::engine();
    std::fs::create_dir(e.paths.data.join("state.json")).unwrap();
    e.handle(crate::ipc::queue_action(
        e.queue.revision,
        QueueAction::Append {
            tracks: vec![Track {
                id: "4".into(),
                kind: "songs".into(),
                ..Track::default()
            }],
            context: QueueContext::single(),
        },
    ))
    .await
    .unwrap();
    let done = e.disk_events.recv().await.unwrap();
    e.disk_complete(done).await;
    std::fs::remove_dir(e.paths.data.join("state.json")).unwrap();
    e.handle(Request::RetryOperation).await.unwrap();
    let done = e.disk_events.recv().await.unwrap();
    e.disk_complete(done).await;
    assert_eq!(e.queue.tracks.len(), 4);
    e.handle(Request::RetryOperation).await.unwrap();
    assert!(e.pending.is_none());
    assert_eq!(e.queue.tracks.len(), 4);
}

#[tokio::test]
async fn cancelled_album_completion_cannot_commit_into_retry_with_same_key() {
    let (_dir, mut e) = super::tests::engine();
    let (release, started, http) = delayed_album(&mut e).await;
    let request = album_request(&e, "cancel-retry");
    e.handle(request.clone()).await.unwrap();
    started.await.unwrap();
    let old = e.album_generation;
    e.handle(Request::CancelOperation("cancel-retry".into()))
        .await
        .unwrap();
    e.handle(request).await.unwrap();
    e.album_event(operations::AlbumEvent::Done(
        old,
        "cancel-retry".into(),
        Ok(crate::catalog::album::PreparedAlbum {
            tracks: vec![Track {
                id: "99".into(),
                kind: "songs".into(),
                ..Track::default()
            }],
            skipped: Vec::new(),
            context: QueueContext::single(),
            playlist_read: None,
        }),
    ))
    .await;
    assert_eq!(e.queue.tracks.len(), 3);
    assert!(e.pending.is_none());
    assert!(e.preparing.is_some());
    e.handle(Request::CancelOperation("cancel-retry".into()))
        .await
        .unwrap();
    release.send(()).unwrap();
    http.await.unwrap();
}

#[tokio::test]
async fn disabling_queue_restore_keeps_identity_namespace_and_invalid_state_recovery() {
    let (_dir, mut e) = super::tests::engine();
    commit(
        &mut e,
        QueueAction::Append {
            tracks: vec![Track {
                id: "4".into(),
                kind: "songs".into(),
                ..Track::default()
            }],
            context: QueueContext::single(),
        },
    )
    .await
    .unwrap();
    let last = e.queue.next_entry_id;
    let revision = e.queue.revision;
    let mut config = e.config.clone();
    config.restore_queue = false;
    let mut empty = Engine::new(config.clone(), e.paths.clone()).unwrap();
    assert!(empty.queue.tracks.is_empty());
    assert!(empty.queue.revision > revision);
    empty
        .queue
        .push(Track {
            id: "5".into(),
            kind: "songs".into(),
            ..Track::default()
        })
        .unwrap();
    assert!(empty.queue.tracks[0].entry_id > last);
    crate::config::private_write(&e.paths.data.join("state.json"), b"invalid original").unwrap();
    let mut invalid = Engine::new(config, e.paths.clone()).unwrap();
    assert!(invalid.recovery_required);
    invalid.handle(Request::RecoverState).await.unwrap();
    assert!(!invalid.recovery_required);
}

#[tokio::test]
async fn complete_album_exceeding_session_limit_preserves_old_queue_and_audio() {
    let (_dir, mut e) = super::tests::engine();
    for (i, entry) in e.queue.tracks.iter_mut().enumerate() {
        entry.track.id = (i + 1).to_string();
    }
    e.config.max_queue = 3;
    let driver = std::sync::Arc::new(crate::backend::testing::Controlled::default());
    e.factory = driver.clone();
    e.handle(Request::Play).await.unwrap();
    e.handle(Request::Pause).await.unwrap();
    let before = e.queue.revision;
    let generation = e.audio_generation;
    let (release, started, http) = delayed_album(&mut e).await;
    e.handle(album_request(&e, "over-limit")).await.unwrap();
    started.await.unwrap();
    release.send(()).unwrap();
    http.await.unwrap();
    loop {
        let event = e.album_events.recv().await.unwrap();
        let done = matches!(event, operations::AlbumEvent::Done(..));
        e.album_event(event).await;
        if done {
            break;
        }
    }
    assert!(e.pending.is_none());
    assert_eq!(e.queue.tracks.len(), 3);
    assert_eq!(e.queue.revision, before);
    assert_eq!(e.audio_generation, generation);
    assert!(e.audio.is_some());
    assert!(e.desired_paused);
    assert_eq!(driver.starts().len(), 1);
    assert_eq!(e.operation.as_ref().unwrap().phase, "failed");
}

#[tokio::test]
async fn mpris_navigation_keeps_stopped_and_set_position_checks_occurrence_at_execution() {
    use crate::backend::testing::Controlled;
    let (_dir, mut e) = super::tests::engine();
    let driver = std::sync::Arc::new(Controlled::default());
    e.factory = driver.clone();
    e.queue.clear();
    for id in ["7", "7"] {
        e.queue
            .push(Track {
                id: id.into(),
                kind: "songs".into(),
                ..Track::default()
            })
            .unwrap();
    }
    e.queue.current = Some(0);
    let old_id = e.queue.current_entry_id().unwrap();
    let stale = Request::SetPosition {
        entry_id: old_id,
        position_us: 1_000_000,
    };
    e.handle(Request::Play).await.unwrap();
    let former_generation = e.audio_generation;
    e.playback.duration = 60.0;
    e.handle(Request::Seek(9.0)).await.unwrap();
    let late = Event::SeekApplied {
        request_id: 1,
        position: 9.0,
    };
    e.handle(Request::StopAudio).await.unwrap();
    e.handle(Request::MprisNext).await.unwrap();
    let done = e.disk_events.recv().await.unwrap();
    e.disk_complete(done).await;
    assert_eq!(e.queue.current, Some(1));
    assert!(e.audio.is_none());
    e.handle(Request::Play).await.unwrap();
    assert_eq!(e.playback.position, 0.0);
    e.playback.duration = 60.0;
    let commands = driver.commands();
    e.handle(stale).await.unwrap();
    assert_eq!(driver.commands(), commands);
    assert_eq!(e.native_event(former_generation, late).await, None);
    assert_eq!(e.playback.position, 0.0);
    // Two keyboard presses before an ack accumulate in the service. The backend
    // may coalesce them and report the actual frame nearest the second target.
    e.handle(Request::SeekBy(10_000_000)).await.unwrap();
    e.handle(Request::SeekBy(10_000_000)).await.unwrap();
    assert_eq!(e.pending_position, Some(20.0));
    let applied = Event::SeekApplied {
        request_id: 3,
        position: 19.998,
    };
    assert_eq!(
        e.native_event(former_generation, applied.clone()).await,
        None
    );
    assert_eq!(
        e.native_event(e.audio_generation, applied.clone()).await,
        Some(19_998_000)
    );
    assert_eq!(e.native_event(e.audio_generation, applied).await, None);
    assert_eq!(e.playback.position, 19.998);
    // The advertised length is rounded to a whole MPRIS microsecond.
    e.playback.duration = 60.000_000_8;
    let entry_id = e.queue.current_entry_id().unwrap();
    e.handle(Request::SetPosition {
        entry_id,
        position_us: 60_000_001,
    })
    .await
    .unwrap();
    assert_eq!(e.pending_position, Some(e.playback.duration));
}

#[tokio::test]
async fn busy_catalog_and_subscriptions_leave_ipc_capacity_for_control() {
    for apple in [false, true] {
        check_control_latency_with_busy_catalog(apple).await;
    }
}

async fn check_control_latency_with_busy_catalog(apple: bool) {
    use crate::{backend::testing::Controlled, ipc};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (_dir, e) = super::tests::engine();
    let paths = e.paths.clone();
    drop(e);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let metadata_dir = tempfile::tempdir().unwrap();
    let catalog = Arc::new(if apple {
        let metadata = crate::catalog::playlist_tests::paths(metadata_dir.path());
        Catalog::with_music_origin(metadata, origin)
    } else {
        Catalog::with_origin(&origin)
    });
    let next = apple.then(|| "music:pl:0".to_string());
    let service = tokio::spawn(run_with(
        Config::default(),
        paths.clone(),
        Arc::new(Controlled::default()),
        Some(catalog),
        Some("unix:path=/nonexistent".into()),
    ));
    while !paths.socket().exists() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    ipc::request(
        &paths,
        &Request::Enqueue {
            track: Track {
                id: "17".into(),
                kind: "songs".into(),
                ..Track::default()
            },
            next: false,
            play: true,
        },
    )
    .await
    .unwrap();
    let mut clients = Vec::new();
    for i in 0..4 {
        let mut socket = tokio::net::UnixStream::connect(paths.socket())
            .await
            .unwrap();
        ipc::write_frame(
            &mut socket,
            &Request::Browse {
                kind: "search:songs".into(),
                term: format!("slow-{i}"),
                next: next.clone(),
            },
        )
        .await
        .unwrap();
        clients.push(socket);
    }
    let mut upstream = Vec::new();
    for _ in 0..2 {
        upstream.push(
            tokio::time::timeout(Duration::from_secs(2), listener.accept())
                .await
                .expect("independent read must reach HTTP while the first waits")
                .unwrap()
                .0,
        );
    }
    assert!(
        tokio::time::timeout(Duration::from_millis(60), listener.accept())
            .await
            .is_err()
    );
    let req = Request::Browse {
        kind: "search:songs".into(),
        term: "extra".into(),
        next: next.clone(),
    };
    let excess = ipc::request(&paths, &req);
    assert!(
        tokio::time::timeout(Duration::from_secs(1), excess)
            .await
            .unwrap()
            .unwrap_err()
            .to_string()
            .contains("busy")
    );
    for _ in 0..8 {
        let mut socket = tokio::net::UnixStream::connect(paths.socket())
            .await
            .unwrap();
        ipc::write_frame(&mut socket, &Request::Subscribe)
            .await
            .unwrap();
        ipc::read_frame(&mut socket).await.unwrap();
        clients.push(socket);
    }
    for cmd in [Request::Pause, Request::Status] {
        let mut samples = Vec::new();
        for _ in 0..100 {
            let start = std::time::Instant::now();
            tokio::time::timeout(Duration::from_millis(800), ipc::request(&paths, &cmd))
                .await
                .expect("control slot under load")
                .unwrap();
            samples.push(start.elapsed());
        }
        samples.sort_unstable();
        let p95 = samples[94];
        let provider = if apple { "Apple Music" } else { "iTunes" };
        println!(
            "{provider} {cmd:?}: n=100 p95={:.3} ms",
            p95.as_secs_f64() * 1000.0
        );
        assert!(p95 < Duration::from_millis(100));
    }
    let mut header = tokio::net::UnixStream::connect(paths.socket())
        .await
        .unwrap();
    header.write_u32(65537).await.unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(1), header.read(&mut [0]))
            .await
            .unwrap()
            .unwrap(),
        0
    );
    let mut readers = Vec::new();
    for _ in 0..16 {
        let mut socket = tokio::net::UnixStream::connect(paths.socket())
            .await
            .unwrap();
        socket.write_u16(0).await.unwrap();
        readers.push(socket);
    }
    let pending = tokio::spawn({
        let paths = paths.clone();
        async move { ipc::request(&paths, &Request::Status).await }
    });
    tokio::time::sleep(Duration::from_millis(60)).await;
    assert!(
        !pending.is_finished(),
        "queued control must survive occupied reader slots"
    );
    drop(readers);
    tokio::time::timeout(Duration::from_secs(1), pending)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    drop(clients);
    drop(upstream);
    ipc::request(&paths, &Request::Shutdown).await.unwrap();
    service.await.unwrap().unwrap();
}

#[tokio::test]
async fn stop_during_album_preparation_cancels_a_deferred_play() {
    let (_dir, mut e) = super::tests::engine();
    e.factory = Arc::new(crate::backend::testing::Controlled::default());
    let (release, started, http) = delayed_album(&mut e).await;
    let mut req = album_request(&e, "deferred-play");
    if let Request::Album { action, .. } = &mut req {
        *action = crate::ipc::AlbumAction::Play {
            start_song: None,
            shuffle: false,
        };
    }
    e.handle(req).await.unwrap();
    started.await.unwrap();
    e.handle(Request::StopAudio).await.unwrap();
    release.send(()).unwrap();
    http.await.unwrap();
    assert_eq!(e.operation.as_ref().unwrap().phase, "cancelled");
    assert!(e.preparing.is_none() && e.audio.is_none());
}

#[tokio::test]
async fn unavailable_play_preserves_saved_queue_selection_and_undo() {
    let (_dir, mut e) = super::tests::engine();
    commit(&mut e, QueueAction::ClearUpcoming).await.unwrap();
    let song = Track {
        id: "42".into(),
        kind: "songs".into(),
        ..Default::default()
    };
    commit(
        &mut e,
        QueueAction::PlayNext {
            tracks: vec![song.clone()],
            context: QueueContext::single(),
        },
    )
    .await
    .unwrap();
    let original = serde_json::to_value(&e.queue).unwrap();
    let undo = serde_json::to_value(&e.undo).unwrap();
    let mut album = album_request(&e, "blocked");
    if let Request::Album { action, .. } = &mut album {
        *action = crate::ipc::AlbumAction::Play {
            start_song: None,
            shuffle: true,
        };
    }
    for request in [
        queue_action(
            e.queue.revision,
            QueueAction::PlayEntry {
                entry_id: e.queue.tracks[1].entry_id,
            },
        ),
        queue_action(
            e.queue.revision,
            QueueAction::PlayContext {
                tracks: vec![song],
                context: QueueContext::single(),
                start: 0,
                shuffle: false,
            },
        ),
        album,
    ] {
        let err = e.handle(request).await.unwrap_err();
        assert!(err.to_string().contains("Native Linux playback"));
        assert!(e.preparing.is_none() && e.pending.is_none());
        assert_eq!(serde_json::to_value(&e.queue).unwrap(), original);
        assert_eq!(serde_json::to_value(&e.undo).unwrap(), undo);
    }
    let restored = Engine::new(e.config.clone(), e.paths.clone()).unwrap();
    assert_eq!(serde_json::to_value(&restored.queue).unwrap(), original);
}

#[tokio::test]
async fn unavailable_after_album_fetch_rejects_replacement_before_save() {
    let (_dir, mut e) = super::tests::engine();
    e.factory = Arc::new(crate::backend::testing::Controlled::default());
    let (release, started, http) = delayed_album(&mut e).await;
    let mut req = album_request(&e, "lost-audio");
    if let Request::Album { action, .. } = &mut req {
        *action = crate::ipc::AlbumAction::Play {
            start_song: None,
            shuffle: false,
        };
    }
    e.handle(req).await.unwrap();
    started.await.unwrap();
    e.factory = Arc::new(NativeFactory::default());
    release.send(()).unwrap();
    http.await.unwrap();
    while e.preparing.is_some() {
        let ev = e.album_events.recv().await.unwrap();
        e.album_event(ev).await;
    }
    assert!(e.pending.is_none());
    let op = e.operation.unwrap();
    assert_eq!(op.phase, "failed");
    assert!(op.message.contains("Native Linux playback"));
}

#[tokio::test]
async fn sleep_expiry_without_audio_does_not_report_a_pause_or_change_transport() {
    let (_dir, mut e) = super::tests::engine();
    e.factory = Arc::new(crate::backend::testing::Controlled::default());
    e.handle(Request::Sleep(10)).await.unwrap();
    let epoch = e.transport_epoch;
    e.tick_sleep(e.sleep_until.unwrap()).await;
    assert_eq!(e.status().sleep_remaining, None);
    assert!(!e.desired_paused);
    assert_eq!(e.transport_epoch, epoch);
    assert!(e.message.contains("no active track"));
}

#[tokio::test]
async fn sleep_timer_can_be_cancelled_and_only_pauses_once_at_expiry() {
    let (_dir, mut e) = super::tests::engine();
    let driver = Arc::new(crate::backend::testing::Controlled::default());
    e.factory = driver.clone();
    e.queue.tracks[0].track.id = "123".into();
    e.handle(Request::Play).await.unwrap();
    e.handle(Request::Sleep(60)).await.unwrap();
    let first = e.sleep_until.unwrap();
    assert!(e.handle(Request::Sleep(86401)).await.is_err());
    assert_eq!(e.sleep_until, Some(first));
    e.handle(Request::Sleep(0)).await.unwrap();
    e.tick_sleep(first).await;
    assert!(!e.desired_paused);
    e.handle(Request::Sleep(5)).await.unwrap();
    let expires = e.sleep_until.unwrap();
    e.tick_sleep(expires - Duration::from_millis(1)).await;
    assert!(!e.desired_paused);
    e.tick_sleep(expires).await;
    e.tick_sleep(expires + Duration::from_secs(1)).await;
    assert!(e.desired_paused);
    assert_eq!(
        driver
            .commands()
            .iter()
            .filter(|s| *s == "Pause(true)")
            .count(),
        1
    );
    assert!(e.sleep_until.is_none());
}

#[tokio::test]
async fn sleep_expiry_during_a_committing_start_keeps_the_new_track_paused() {
    let (_dir, mut e) = super::tests::engine();
    let driver = Arc::new(crate::backend::testing::Controlled::default());
    e.factory = driver.clone();
    e.queue.tracks[1].track.id = "234".into();
    e.handle(Request::Sleep(5)).await.unwrap();
    let entry_id = e.queue.tracks[1].entry_id;
    e.handle(queue_action(
        e.queue.revision,
        QueueAction::PlayEntry { entry_id },
    ))
    .await
    .unwrap();
    assert!(e.pending.is_some());
    e.tick_sleep(e.sleep_until.unwrap()).await;
    let done = e.disk_events.recv().await.unwrap();
    e.disk_complete(done).await;
    assert_eq!(driver.starts(), [("234".into(), true)]);
}

#[tokio::test]
async fn sleep_expiry_does_not_claim_success_when_the_worker_rejects_pause() {
    let (_dir, mut e) = super::tests::engine();
    let driver = Arc::new(crate::backend::testing::Controlled::default());
    e.factory = driver.clone();
    e.queue.tracks[0].track.id = "123".into();
    e.handle(Request::Play).await.unwrap();
    e.handle(Request::Sleep(10)).await.unwrap();
    driver.reject_commands();
    e.tick_sleep(e.sleep_until.unwrap()).await;
    assert!(!e.desired_paused);
    assert!(e.sleep_until.is_none());
    assert!(e.message.contains("could not pause"));
}

#[tokio::test]
async fn edit_undo_keeps_transport_and_restores_exact_duplicate() {
    let (_dir, mut e) = super::tests::engine();
    e.queue.tracks[1].track = e.queue.tracks[0].track.clone();
    let id = e.queue.tracks[1].entry_id;
    e.playback.position = 19.;
    e.playback.phase = PlaybackPhase::Paused;
    for action in [
        QueueAction::MoveBy {
            entry_id: id,
            delta: -1,
        },
        QueueAction::RemoveAndAdvance { entry_id: id },
    ] {
        commit(&mut e, action).await.unwrap();
        assert_ne!(e.queue.index(id), Some(1));
        let rev = e.queue.revision;
        commit(&mut e, QueueAction::Undo).await.unwrap();
        assert_eq!(e.queue.index(id), Some(1));
        assert_eq!(e.queue.current, Some(0));
        assert_eq!(e.playback.position, 19.);
        assert_eq!(e.playback.phase, PlaybackPhase::Paused);
        assert!(e.queue.revision > rev);
        assert!(e.undo.is_none());
    }
}

#[tokio::test]
async fn edit_undo_is_invalidated_by_later_queue_changes() {
    let (_dir, mut e) = super::tests::engine();
    let entry_id = e.queue.tracks[2].entry_id;
    commit(&mut e, QueueAction::RemoveAndAdvance { entry_id })
        .await
        .unwrap();
    assert!(e.undo.is_some());
    commit(
        &mut e,
        QueueAction::SetRepeat {
            repeat: Repeat::All,
        },
    )
    .await
    .unwrap();
    assert!(e.undo.is_none());
    assert!(commit(&mut e, QueueAction::Undo).await.is_err());
}
