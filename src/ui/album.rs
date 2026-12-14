//! Visible album actions, sharing the service's complete-album transaction API.
use super::*;
use crate::{
    catalog::album::AlbumRef,
    ipc::{AlbumAction, QueueAction},
};
pub(super) struct AlbumActions {
    pub album: AlbumRef,
    selected: usize,
}
const ACTIONS: &[(&str, AlbumAction)] = &[
    (
        "Play album — replaces current queue",
        AlbumAction::Play {
            start_song: None,
            shuffle: false,
        },
    ),
    (
        "Shuffle album — replaces current queue",
        AlbumAction::Play {
            start_song: None,
            shuffle: true,
        },
    ),
    ("Play album next — FIFO block", AlbumAction::PlayNext),
    ("Append whole album to end", AlbumAction::Append),
];
impl AlbumActions {
    pub(super) fn position(&self) -> usize {
        self.selected
    }

    pub(super) fn click(&mut self, window: Rect, point: ratatui::layout::Position) -> bool {
        let inner = Block::bordered().inner(App::album_menu_area(window));
        let Some(index) = scroll::menu_hit(inner, self.selected, ACTIONS.len(), point) else {
            return false;
        };
        self.selected = index;
        true
    }
}
impl App {
    pub(super) fn revision(&self) -> u64 {
        self.status.as_ref().map_or(0, |s| s.queue_revision)
    }
    pub(super) fn selected_album(&self) -> Option<AlbumRef> {
        if let Some(track) = self.items.get(self.selected).filter(|t| t.kind == "albums") {
            Some(AlbumRef {
                id: track.id.clone(),
                provider: if track.provider.is_empty() {
                    "music".into()
                } else {
                    track.provider.clone()
                },
                storefront: if track.storefront.is_empty() {
                    self.config.catalog_country.to_ascii_lowercase()
                } else {
                    track.storefront.clone()
                },
                title: track.title.clone(),
            })
        } else {
            self.album_view.clone()
        }
    }
    pub(super) fn album_request(&self, album: AlbumRef, action: AlbumAction) -> Request {
        Request::Album {
            key: ipc::operation_key(),
            revision: self.revision(),
            album,
            action,
        }
    }
    pub(super) fn open_album_actions(&mut self) {
        if let Some(album) = self.selected_album() {
            self.album_actions = Some(AlbumActions { album, selected: 0 });
        } else {
            self.note = "Choose an album result or open an album first".into();
        }
    }
    pub(super) fn album_menu_key(&mut self, key: KeyCode) -> (bool, Option<Request>) {
        let Some(menu) = self.album_actions.as_mut() else {
            return (false, None);
        };
        match key {
            KeyCode::Esc | KeyCode::Left => self.album_actions = None,
            KeyCode::Down | KeyCode::Char('j') => {
                menu.selected = (menu.selected + 1).min(ACTIONS.len() - 1)
            }
            KeyCode::Up | KeyCode::Char('k') => menu.selected = menu.selected.saturating_sub(1),
            KeyCode::Enter | KeyCode::Right => {
                let menu = self.album_actions.take().expect("menu exists");
                let action = ACTIONS[menu.selected].1.clone();
                return (false, Some(self.album_request(menu.album, action)));
            }
            _ => {}
        }
        (false, None)
    }
    pub(super) fn album_menu_area(area: Rect) -> Rect {
        scroll::centered(area, 66, 10)
    }

    pub(super) fn scroll_album_menu(&mut self, direction: Direction) {
        if let Some(menu) = &mut self.album_actions {
            menu.selected = direction.step(menu.selected, ACTIONS.len() - 1);
        }
    }

    pub(super) fn render_album_menu(&self, f: &mut Frame, p: Palette) {
        let Some(menu) = &self.album_actions else {
            return;
        };
        let area = Self::album_menu_area(f.area());
        f.render_widget(Clear, area);
        let block = Block::bordered()
            .title(" ALBUM ACTIONS ")
            .style(Style::default().fg(p.fg).bg(p.bg));
        let inner = block.inner(area);
        f.render_widget(block, area);
        let [title, actions, hint] = scroll::menu_rows(inner);
        f.render_widget(Paragraph::new(menu.album.title.as_str()), title);
        let rows = visible_range(menu.selected, ACTIONS.len(), actions.height as usize)
            .map(|i| {
                ListItem::new(format!(
                    "{} {}",
                    if menu.selected == i { "›" } else { " " },
                    ACTIONS[i].0
                ))
                .style(if menu.selected == i {
                    Style::default().bold().underlined()
                } else {
                    Style::default()
                })
            })
            .collect::<Vec<_>>();
        f.render_widget(List::new(rows), actions);
        scroll::indicator(f, actions, menu.selected, ACTIONS.len() - 1, p);
        f.render_widget(Paragraph::new(format!("{}/{} choose · {} confirm · {} back\nu restores the previous queue without the playback position",self.binding("up"),self.binding("down"),self.binding("select"),self.binding("back"))),hint);
    }
    pub(super) fn song_request(&self, track: Track, intent: Intent) -> Request {
        if intent == Intent::Play
            && let Some(playlist) = &self.playlist_view
        {
            return self.playlist_request(
                playlist.clone(),
                ipc::ContextAction::PlayFromPosition {
                    source_index: track.source_index.unwrap_or(self.selected),
                    expected_song: Some(track.id),
                    shuffle: false,
                },
            );
        }
        if intent == Intent::Play
            && let Some(album) = &self.album_view
        {
            return self.album_request(
                album.clone(),
                AlbumAction::Play {
                    start_song: Some(track.id),
                    shuffle: false,
                },
            );
        }
        let context = crate::queue::QueueContext {
            provider: track.provider.clone(),
            storefront: track.storefront.clone(),
            ..crate::queue::QueueContext::single()
        };
        let action = match intent {
            Intent::Play => QueueAction::PlayContext {
                tracks: vec![track],
                context,
                start: 0,
                shuffle: false,
            },
            Intent::Next => QueueAction::PlayNext {
                tracks: vec![track],
                context,
            },
            Intent::Append => QueueAction::Append {
                tracks: vec![track],
                context,
            },
        };
        ipc::queue_action(self.revision(), action)
    }
    pub(super) fn command_key(&self) -> &str {
        self.config
            .keybindings
            .get("command")
            .map_or(":", String::as_str)
    }

    pub(super) fn status_message(&self) -> String {
        if !self.connected {
            return "Service disconnected; reconnecting…".into();
        }
        if let Some(error) = self.status.as_ref().and_then(|s| s.config_error.as_ref()) {
            return error.clone();
        }
        let command = self.command_key();
        let status = self.status.as_ref();
        let operation = status.and_then(|s| s.operation.as_ref());
        if self.note.starts_with(crate::backend::PLAY_REFUSED)
            || operation.is_some_and(|op| {
                op.phase == "failed" && op.message.starts_with(crate::backend::PLAY_REFUSED)
            })
        {
            return format!("Playback unavailable · {command}audio · Queue unchanged");
        }
        if let Some(s) = status
            && let Some(error) = &s.audio_error
        {
            if s.undo_available
                && operation.is_some_and(|op| {
                    op.replaced_queue && op.committed_revision == Some(s.queue_revision)
                })
            {
                return format!("Failed: queue replaced · {command}undo Restore · {command}audio");
            }
            if error == crate::backend::NATIVE_UNAVAILABLE {
                return format!("Failed: Native Linux playback unavailable · {command}audio");
            }
            return format!("Failed: {command}audio Details · {error}");
        }
        if let Some(write) = status
            .and_then(|s| s.playlist_write.as_ref())
            .filter(|s| s.phase != "completed")
        {
            return format!(
                "Playlist write {} · {command}playlist-status · {}",
                write.phase, write.message
            );
        }
        if let Some(op) = operation {
            if matches!(
                op.phase.as_str(),
                "preparing" | "saving" | "failed" | "cancelled"
            ) {
                return format!(
                    "Album/queue {} · {} records · {} · {}",
                    op.phase,
                    op.loaded,
                    op.message,
                    match op.phase.as_str() {
                        "preparing" => "c cancel",
                        "saving" => "commit in progress; cannot cancel",
                        _ => "R retry",
                    }
                );
            }
            let skipped = op
                .skipped
                .iter()
                .map(|s| format!("{}: {}", s.count, s.reason))
                .collect::<Vec<_>>()
                .join("; ");
            if !skipped.is_empty() {
                return format!("Queue committed · skipped {skipped}");
            }
        }
        self.note.clone()
    }
}
