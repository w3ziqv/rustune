//! Revision checked queue transactions, asynchronous album preparation and persistence.
use super::*;
use crate::{
    catalog::album::{PreparedAlbum, Skipped},
    ipc::{AlbumAction, QueueAction},
};
use persistence::{Receipt, STATE_VERSION, SavedState};
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Operation {
    pub id: String,
    pub phase: String,
    pub loaded: usize,
    pub skipped: Vec<Skipped>,
    pub message: String,
    pub committed_revision: Option<u64>,
    #[serde(default)]
    pub replaced_queue: bool,
}
#[derive(Serialize)]
pub(super) enum Undo {
    Snapshot(Queue),
    Edit(crate::queue::EditUndo),
}

/// Only materialize an inverse after a durable commit, from the old queue.
pub(super) enum Remember {
    Snapshot,
    Edit(usize),
}

pub(super) enum After {
    Keep,
    Start { entry_id: u64, paused: bool },
    Stop,
    Undo,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum WriteKind {
    Queue,
    RecordSearch,
    EditHistory,
}
pub(super) struct Pending {
    kind: WriteKind,
    pub(super) private_playlist: bool,
    pub after: After,
    pub undo: Option<Remember>,
    pub reply: Option<oneshot::Sender<Reply>>,
    pub key: String,
}
pub(super) struct DiskDone {
    pub(super) state: SavedState,
    pub(super) result: Result<()>,
}
pub(super) enum AlbumEvent {
    Progress(u64, String, usize),
    Done(u64, String, Result<PreparedAlbum>),
}
enum DownloadSource {
    Album(crate::catalog::album::AlbumRef),
    Playlist(
        crate::catalog::playlist::PlaylistRef,
        crate::catalog::playlist::PlaylistRead,
    ),
}
pub(super) struct Preparing {
    generation: u64,
    pub(super) key: String,
    revision: u64,
    fingerprint: String,
    action: AlbumAction,
    pub(super) task: tokio::task::JoinHandle<()>,
    pub(super) playlist_read: Option<crate::catalog::playlist::PlaylistRead>,
}
impl Engine {
    fn fingerprint(request: &Request) -> Result<String> {
        Ok(serde_json::to_string(request)?)
    }
    fn seen_request(&self, key: &str, fingerprint: &str) -> Result<bool> {
        ensure!(
            !key.is_empty()
                && key.len() <= 128
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
            "Invalid operation key"
        );
        if let Some(old) = self.receipts.iter().find(|r| r.key == key) {
            ensure!(
                old.fingerprint == fingerprint,
                "Operation key was already used with different arguments"
            );
            return Ok(true);
        }
        ensure!(
            !self.recovery_required,
            "Saved queue needs recovery; use recover-state before editing"
        );
        Ok(false)
    }
    pub(super) fn stage(
        &mut self,
        queue: Queue,
        after: After,
        undo: Option<Remember>,
        key: String,
        fingerprint: String,
    ) -> Result<()> {
        self.stage_guarded(queue, after, undo, key, fingerprint, None)
    }

    fn stage_guarded(
        &mut self,
        queue: Queue,
        after: After,
        undo: Option<Remember>,
        key: String,
        fingerprint: String,
        account_guard: Option<nix::fcntl::Flock<std::fs::File>>,
    ) -> Result<()> {
        ensure!(
            self.pending.is_none(),
            "Queue write in progress; retry after it completes"
        );
        ensure!(
            queue.tracks.len() <= self.config.max_queue,
            "queue limit reached"
        );
        for entry in &queue.tracks {
            validate_track(&entry.track)?;
            persistence::validate_context(&entry.context)?;
        }
        let mut receipts = self.receipts.clone();
        receipts.push(Receipt {
            key: key.clone(),
            fingerprint,
            revision: queue.revision,
        });
        if receipts.len() > 64 {
            receipts.remove(0);
        }
        let state = SavedState {
            version: STATE_VERSION,
            queue,
            history: self.history.clone(),
            dismissed: None,
            receipts,
        };
        self.staged_transport_epoch = self.transport_epoch;
        self.pending = Some(Pending {
            kind: WriteKind::Queue,
            private_playlist: account_guard.is_some(),
            after,
            undo,
            reply: None,
            key: key.clone(),
        });
        if self.operation.as_ref().is_some_and(|o| o.id == key) {
            let op = self.operation.as_mut().expect("operation exists");
            op.phase = "saving".into();
            op.message = "Validating and saving queue; audio unchanged".into();
        } else if self.preparing.is_none() {
            self.operation = Some(Operation {
                id: key,
                phase: "saving".into(),
                message: "Validating and saving queue; audio unchanged".into(),
                ..Operation::default()
            });
        }
        self.write_pending(state, account_guard);
        Ok(())
    }

    /// Serialize with queue saves without changing revisions, receipts, Undo or
    /// the status of an album or playlist operation. Publish only after fsync.
    pub(super) fn stage_history(&mut self, history: Vec<String>, kind: WriteKind) -> Result<()> {
        ensure!(
            !self.recovery_required,
            "Saved state needs recovery before editing history"
        );
        ensure!(self.pending.is_none(), "A save is in progress. Try again.");
        self.pending = Some(Pending {
            kind,
            private_playlist: false,
            after: After::Keep,
            undo: None,
            reply: None,
            key: crate::ipc::operation_key(),
        });
        self.write_pending(
            SavedState {
                version: STATE_VERSION,
                history,
                ..SavedState::default()
            },
            None,
        );
        Ok(())
    }

    fn write_pending(
        &self,
        state: SavedState,
        account_guard: Option<nix::fcntl::Flock<std::fs::File>>,
    ) {
        let paths = self.paths.clone();
        let max = self.config.max_queue;
        let tx = self.disk_tx.clone();
        let history_only = self
            .pending
            .as_ref()
            .is_some_and(|p| p.kind != WriteKind::Queue);
        tokio::spawn(async move {
            let done = tokio::task::spawn_blocking(move || {
                let _account_guard = account_guard;
                let result = if history_only {
                    persistence::store_history(&paths, &state, max)
                } else {
                    persistence::store(&paths, &state, max)
                };
                DiskDone { state, result }
            })
            .await;
            if let Ok(done) = done {
                let _ = tx.send(done).await;
            }
        });
    }
    pub(super) fn stage_navigation(&mut self, q: Queue, after: After, key: String) -> Result<()> {
        self.stage(q, after, None, key, "transport".into())
    }
    pub(super) async fn queue_action(
        &mut self,
        key: String,
        revision: u64,
        action: QueueAction,
        fingerprint: String,
    ) -> Result<()> {
        self.queue_action_guarded(key, revision, action, fingerprint, None)
    }

    fn require_playback_start(&self) -> Result<()> {
        ensure!(
            self.factory.available(&self.paths),
            "{} {}",
            crate::backend::PLAY_REFUSED,
            self.factory.unavailable_reason()
        );
        Ok(())
    }

    fn queue_action_guarded(
        &mut self,
        key: String,
        revision: u64,
        action: QueueAction,
        fingerprint: String,
        account_guard: Option<nix::fcntl::Flock<std::fs::File>>,
    ) -> Result<()> {
        if self.seen_request(&key, &fingerprint)? {
            self.message = "Operation already committed; no duplicate entries added".into();
            return Ok(());
        }
        ensure!(
            revision == self.queue.revision,
            "Queue changed; refresh before retrying this action"
        );
        ensure!(
            self.pending.is_none(),
            "Queue write in progress; retry after it completes"
        );
        // This is also the commit boundary for a completed album or playlist fetch.
        // Leave the previous session and its Undo snapshot intact on refusal.
        if matches!(
            action,
            QueueAction::PlayContext { .. } | QueueAction::PlayEntry { .. }
        ) {
            self.require_playback_start()?;
        }
        let mut q = match (&action, &self.undo) {
            (QueueAction::PlayContext { .. }, _) => self.queue.replacement_base(),
            (QueueAction::Undo, Some(Undo::Snapshot(previous))) => previous.clone(),
            _ => self.queue.clone(),
        };
        let mut undo = None;
        let mut after = After::Keep;
        match action {
            QueueAction::PlayContext {
                tracks,
                context,
                start,
                shuffle,
            } => {
                validate_songs(&tracks)?;
                undo = Some(Remember::Snapshot);
                q.replace(tracks, start, shuffle, context)?;
                after = After::Start {
                    entry_id: q.current_entry_id().expect("replace selects entry"),
                    paused: false,
                };
            }
            QueueAction::PlayEntry { entry_id } => {
                let index = q.index(entry_id).context("Queue entry no longer exists")?;
                q.select(index);
                after = After::Start {
                    entry_id,
                    paused: false,
                };
            }
            QueueAction::PlayNext { tracks, context } => {
                validate_songs(&tracks)?;
                q.insert_next(tracks, context)?;
            }
            QueueAction::Append { tracks, context } => {
                validate_songs(&tracks)?;
                q.append(tracks, context)?;
            }
            QueueAction::ClearUpcoming => {
                undo = Some(Remember::Snapshot);
                q.clear_upcoming();
            }
            QueueAction::Undo => match self.undo.as_ref().context("No queue edit to undo")? {
                Undo::Edit(edit) => edit.apply(&mut q)?,
                Undo::Snapshot(_) => {
                    q.next_entry_id = q.next_entry_id.max(self.queue.next_entry_id);
                    q.revision = self.queue.revision.saturating_add(1);
                    after = After::Undo;
                }
            },
            QueueAction::SetShuffle { enabled } => q.set_shuffle(enabled),
            QueueAction::SetRepeat { repeat } => {
                q.repeat = repeat;
                q.changed();
            }
            QueueAction::MoveBy { entry_id, delta } => {
                ensure!(matches!(delta, -1 | 1), "Move one place at a time");
                let from = q.index(entry_id).context("Queue entry no longer exists")?;
                let to = from
                    .checked_add_signed(isize::from(delta))
                    .context("Already at the start")?;
                undo = Some(Remember::Edit(from));
                ensure!(q.move_item(from, to), "Already at the end");
            }
            QueueAction::Move { entry_id, before } => {
                let from = q.index(entry_id).context("Queue entry no longer exists")?;
                let to = if let Some(id) = before {
                    q.index(id).context("Target entry no longer exists")?
                } else {
                    q.tracks.len()
                };
                let to = if to > from { to - 1 } else { to };
                undo = Some(Remember::Edit(from));
                ensure!(q.move_item(from, to), "Invalid queue move");
            }
            QueueAction::RemoveAndAdvance { entry_id } => {
                let index = q.index(entry_id).context("Queue entry no longer exists")?;
                let current = q.current == Some(index);
                let successor = if current {
                    q.candidate(true)
                        .filter(|i| *i != index)
                        .map(|i| q.tracks[i].entry_id)
                } else {
                    None
                };
                undo = Some(Remember::Edit(index));
                q.remove(index);
                if current {
                    if let Some(id) = successor {
                        let next = q.index(id).expect("successor retained");
                        q.select(next);
                        after = if self.audio.is_some() {
                            After::Start {
                                entry_id: id,
                                paused: self.desired_paused,
                            }
                        } else {
                            After::Stop
                        };
                    } else {
                        after = After::Stop;
                    }
                }
            }
        }
        self.stage_guarded(q, after, undo, key, fingerprint, account_guard)
    }
    pub(super) async fn disk_complete(&mut self, done: DiskDone) {
        let Some(mut pending) = self.pending.take() else {
            return;
        };
        let continue_ended = (done.result.is_err()
            && !done
                .result
                .as_ref()
                .is_err_and(|e| e.is::<persistence::DurabilityUncertain>()))
            || matches!(pending.after, After::Keep);
        if pending.kind != WriteKind::Queue
            && (done.result.is_ok()
                || done
                    .result
                    .as_ref()
                    .is_err_and(|e| e.is::<persistence::DurabilityUncertain>()))
        {
            self.history = done.state.history;
        }
        let result = match done.result {
            Err(error) => {
                if error.is::<persistence::DurabilityUncertain>() {
                    if pending.kind == WriteKind::Queue {
                        self.queue = done.state.queue;
                        self.receipts = done.state.receipts;
                    }
                    self.stop_audio().await;
                    self.recovery_required = true;
                    self.uncertain_disk = true;
                }
                self.message = error.to_string();
                if let Some(op) = &mut self.operation
                    && op.id == pending.key
                {
                    op.phase = "failed".into();
                    op.message = self.message.clone();
                }
                Err(error)
            }
            Ok(()) if pending.kind == WriteKind::RecordSearch => Ok(json!(self.status())),
            Ok(()) if pending.kind == WriteKind::EditHistory => {
                Ok(serde_json::to_value(&self.history).expect("history serializes"))
            }
            Ok(()) => {
                let old = std::mem::replace(&mut self.queue, done.state.queue);
                self.receipts = done.state.receipts;
                let replaced = matches!(pending.undo, Some(Remember::Snapshot))
                    && matches!(pending.after, After::Start { .. });
                self.undo = match pending.undo {
                    Some(Remember::Snapshot) => Some(Undo::Snapshot(old)),
                    Some(Remember::Edit(index)) => Some(Undo::Edit(
                        crate::queue::EditUndo::capture(old, index, &self.queue),
                    )),
                    None => self
                        .undo
                        .take()
                        .filter(|undo| matches!(undo, Undo::Snapshot(_))),
                };
                if let Some(op) = &mut self.operation
                    && op.id == pending.key
                {
                    op.phase = "committed".into();
                    op.committed_revision = Some(self.queue.revision);
                    op.replaced_queue = replaced;
                    op.message = "Queue saved".into();
                }
                self.message = "Queue committed and saved".into();
                match pending.after {
                    After::Keep => {}
                    After::Undo => {
                        self.stop_audio().await;
                        self.undo = None;
                    }
                    After::Stop => {
                        self.stop_audio().await;
                    }
                    After::Start { entry_id, paused } => {
                        // Pause/Play received during disk I/O takes precedence over the old intent.
                        let paused = if self.transport_epoch != self.staged_transport_epoch {
                            self.desired_paused
                        } else {
                            paused
                        };
                        if let Some(index) = self.queue.index(entry_id)
                            && let Err(error) = self.start_audio_paused(index, paused).await
                        {
                            self.fail_audio(error.to_string()).await;
                        }
                    }
                }
                Ok(serde_json::to_value(self.status()).expect("status serializes"))
            }
        };
        if let Some(reply) = pending.reply.take() {
            let _ = reply.send(Reply::result(result));
        }
        if self.deferred_ended {
            self.deferred_ended = false;
            if continue_ended && !self.recovery_required {
                self.advance_audio(false).await;
            }
        }
    }
    pub(super) fn begin_album(&mut self, request: Request) -> Result<()> {
        let fingerprint = Self::fingerprint(&request)?;
        let (key, revision, source, action) = match request.clone() {
            Request::Album {
                key,
                revision,
                album,
                action,
            } => {
                album.validate()?;
                (key, revision, DownloadSource::Album(album), action)
            }
            Request::Playlist {
                key,
                revision,
                playlist,
                account_generation,
                action,
            } => {
                playlist.validate()?;
                ensure!(
                    self.playlist_write_task.is_none(),
                    "A playlist write is in progress; retry after it finishes"
                );
                let generation =
                    account_generation.context("Open the playlist under the current account")?;
                let binding = self.catalog.playlist_binding(generation)?;
                (
                    key,
                    revision,
                    DownloadSource::Playlist(playlist, binding),
                    action,
                )
            }
            _ => anyhow::bail!("Invalid album/playlist request"),
        };
        if self.seen_request(&key, &fingerprint)? {
            self.message = "Album operation already committed".into();
            return Ok(());
        }
        if let Some(pending) = self.preparing.as_ref().filter(|p| p.key == key) {
            ensure!(
                pending.fingerprint == fingerprint,
                "Operation key is in use with different arguments"
            );
            return Ok(());
        }
        ensure!(
            self.preparing.is_none() && self.pending.is_none(),
            "Another bulk operation is in progress"
        );
        ensure!(
            revision == self.queue.revision,
            "Queue changed; refresh before loading album"
        );
        if matches!(
            action,
            AlbumAction::Play { .. } | AlbumAction::PlayFromPosition { .. }
        ) {
            self.require_playback_start()?;
        }
        let catalog = self.catalog.clone();
        let tx = self.album_tx.clone();
        let id = key.clone();
        let limits = self.config.performance.limits();
        self.retry_request = Some(request);
        self.operation = Some(Operation {
            id: key.clone(),
            phase: "preparing".into(),
            message: "Loading complete album/playlist; queue and audio unchanged".into(),
            ..Operation::default()
        });
        self.album_generation = self.album_generation.wrapping_add(1);
        let generation = self.album_generation;
        let playlist_read = match &source {
            DownloadSource::Playlist(_, binding) => Some(*binding),
            DownloadSource::Album(_) => None,
        };
        let task = tokio::spawn(async move {
            let progress = |n| {
                let _ = tx.try_send(AlbumEvent::Progress(generation, id.clone(), n));
            };
            let prepared = match source {
                DownloadSource::Album(album) => catalog.album(&album, limits, progress).await,
                DownloadSource::Playlist(playlist, binding) => {
                    catalog
                        .prepare_playlist(&playlist, binding, limits, progress)
                        .await
                }
            };
            let _ = tx.send(AlbumEvent::Done(generation, id, prepared)).await;
        });
        self.preparing = Some(Preparing {
            generation,
            key,
            revision,
            fingerprint,
            action,
            task,
            playlist_read,
        });
        Ok(())
    }
    pub(super) async fn album_event(&mut self, event: AlbumEvent) {
        match event {
            AlbumEvent::Progress(generation, key, n) => {
                if self
                    .preparing
                    .as_ref()
                    .is_some_and(|p| p.key == key && p.generation == generation)
                    && let Some(op) = &mut self.operation
                {
                    op.loaded = n;
                }
            }
            AlbumEvent::Done(generation, key, result) => {
                if !self
                    .preparing
                    .as_ref()
                    .is_some_and(|p| p.key == key && p.generation == generation)
                {
                    return;
                }
                let pending = self.preparing.take().expect("checked album operation");
                let skipped = result
                    .as_ref()
                    .map(|a| a.skipped.clone())
                    .unwrap_or_default();
                let result = match result {
                    Err(error) => Err(error),
                    Ok(album) => {
                        let action = match pending.action {
                            AlbumAction::PlayFromPosition {
                                source_index,
                                expected_song,
                                shuffle,
                            } => {
                                let start = album.tracks.iter().position(|t| {
                                    t.source_index == Some(source_index)
                                        && expected_song.as_ref().is_none_or(|song| song == &t.id)
                                });
                                start.context("Selected playlist occurrence changed or is unavailable; reopen the playlist").map(|start|QueueAction::PlayContext{tracks:album.tracks,context:album.context,start,shuffle})
                            }
                            AlbumAction::Append => Ok(QueueAction::Append {
                                tracks: album.tracks,
                                context: album.context,
                            }),
                            AlbumAction::PlayNext => Ok(QueueAction::PlayNext {
                                tracks: album.tracks,
                                context: album.context,
                            }),
                            AlbumAction::Play {
                                start_song,
                                shuffle,
                            } => {
                                let start = start_song.as_ref().map_or(Some(0), |id| {
                                    album.tracks.iter().position(|t| t.id == *id)
                                });
                                let count = album.tracks.len();
                                start
                                    .context("Selected song is unavailable in this complete album")
                                    .map(|start| QueueAction::PlayContext {
                                        tracks: album.tracks,
                                        context: album.context,
                                        start: if shuffle && start_song.is_none() {
                                            fastrand::usize(..count)
                                        } else {
                                            start
                                        },
                                        shuffle,
                                    })
                            }
                        };
                        action.and_then(|action| {
                            ensure!(
                                album.playlist_read == pending.playlist_read,
                                "Playlist preparation no longer matches the requested account"
                            );
                            let account_guard = album
                                .playlist_read
                                .map(|binding| {
                                    let guard = self.catalog.private_publication()?;
                                    self.catalog.check_playlist_binding(binding)?;
                                    Ok::<_, anyhow::Error>(guard)
                                })
                                .transpose()?;
                            self.queue_action_guarded(
                                pending.key,
                                pending.revision,
                                action,
                                pending.fingerprint,
                                account_guard,
                            )
                        })
                    }
                };
                if let Some(op) = &mut self.operation {
                    op.skipped = skipped;
                    if let Err(error) = result {
                        op.phase = "failed".into();
                        op.message = error.to_string();
                        self.message = op.message.clone();
                    }
                }
            }
        }
    }
    pub(super) fn cancel_deferred_play(&mut self) -> Result<()> {
        if let Some(prep) = &self.preparing
            && matches!(
                prep.action,
                AlbumAction::Play { .. } | AlbumAction::PlayFromPosition { .. }
            )
        {
            let key = prep.key.clone();
            self.cancel_operation(&key)?;
        }
        Ok(())
    }
    pub(super) fn cancel_operation(&mut self, key: &str) -> Result<()> {
        ensure!(
            self.pending.as_ref().is_none_or(|p| p.key != key),
            "Queue is already being saved; cancellation is no longer possible"
        );
        let pending = self
            .preparing
            .take()
            .context("No album is being prepared")?;
        if pending.key != key {
            self.preparing = Some(pending);
            anyhow::bail!("Operation changed; refresh before cancelling");
        }
        pending.task.abort();
        if let Some(op) = &mut self.operation {
            op.phase = "cancelled".into();
            op.message = "Cancelled before queue commit".into();
        }
        Ok(())
    }
}
fn validate_songs(tracks: &[Track]) -> Result<()> {
    ensure!(
        !tracks.is_empty() && tracks.len() <= crate::queue::MAX_QUEUE,
        "Invalid track count"
    );
    for track in tracks {
        validate_track(track)?;
        ensure!(
            matches!(track.kind.as_str(), "songs" | "library-songs") && track.unavailable.is_none(),
            "Choose an available song or use album actions"
        );
    }
    Ok(())
}
