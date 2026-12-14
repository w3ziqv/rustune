//! Resolve remote commands against the current session on the service thread.
use super::*;

impl Engine {
    /// None means the remote intent is stale or already satisfied.
    pub(super) fn transport_intent(&self, request: Request) -> Result<Option<Request>> {
        // Interpret remote transport intents only when dequeued by the service.
        Ok(Some(match request {
            Request::SetPosition {
                entry_id,
                position_us,
            } => {
                let status = self.status();
                let length = crate::model::micros(status.playback.duration);
                if !status.can_seek()
                    || status.current_entry_id != Some(entry_id)
                    || position_us < 0
                    || position_us > length
                {
                    return Ok(None);
                }
                Request::Seek(if position_us == length {
                    status.playback.duration
                } else {
                    position_us as f64 / 1_000_000.0
                })
            }
            Request::SeekBy(offset) => {
                let target = self.pending_position.unwrap_or(self.playback.position)
                    + offset as f64 / 1_000_000.0;
                Request::Seek(target.max(0.0).min(self.playback.duration))
            }
            Request::MprisToggle => {
                let status = self.status();
                ensure!(
                    status.can_pause() || status.can_play(),
                    "No playable track is available"
                );
                Request::Toggle
            }
            Request::RelativeSeek(offset) => {
                let status = self.status();
                if !status.can_seek() {
                    return Ok(None);
                }
                let current =
                    crate::model::micros(self.pending_position.unwrap_or(status.playback.position));
                let target = current.saturating_add(offset).max(0);
                let length = crate::model::micros(status.playback.duration);
                if target > length {
                    Request::MprisNext
                } else if target == length {
                    Request::Seek(status.playback.duration)
                } else {
                    Request::Seek(target as f64 / 1_000_000.0)
                }
            }
            Request::SetRepeat(v) if v == self.queue.repeat && self.pending.is_none() => {
                return Ok(None);
            }
            Request::SetShuffle(v) if v == self.queue.shuffle && self.pending.is_none() => {
                return Ok(None);
            }
            Request::MprisPlay if self.status().can_play() => Request::Play,
            Request::MprisPause if self.status().can_pause() => Request::Pause,
            Request::MprisPlay | Request::MprisPause => {
                return Ok(None);
            }
            other => other,
        }))
    }

    pub(super) async fn navigate(&mut self, request: Request) -> Result<()> {
        let remote = matches!(request, Request::MprisNext | Request::MprisPrevious);
        let previous = matches!(request, Request::Previous | Request::MprisPrevious);
        if remote {
            let status = self.status();
            if (previous && !status.can_go_previous()) || (!previous && !status.can_go_next()) {
                return Ok(());
            }
        }
        if !remote && previous && self.playback.position > 3.0 && self.audio.is_some() {
            self.seek(0.0).await?;
        } else {
            ensure!(
                self.factory.available(&self.paths),
                self.factory.unavailable_reason()
            );
            ensure!(
                self.pending.is_none(),
                "Queue write in progress; retry navigation"
            );
            let mut q = self.queue.clone();
            let index = if previous {
                q.previous()
            } else {
                q.advance(true)
            };
            if let Some(index) = index {
                let after = if remote && self.audio.is_none() {
                    operations::After::Stop
                } else {
                    operations::After::Start {
                        entry_id: q.tracks[index].entry_id,
                        paused: self.desired_paused,
                    }
                };
                self.stage_navigation(q, after, crate::ipc::operation_key())?;
            } else if previous {
                anyhow::bail!("No previous track in listening history");
            } else {
                self.stop_audio().await;
            }
        }

        Ok(())
    }
}
