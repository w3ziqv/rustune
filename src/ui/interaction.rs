//! Keyboard actions and focused menus; no network or credential handling.
use super::*;
pub(super) struct BrowseView {
    album_view: Option<crate::catalog::album::AlbumRef>,
    playlist_view: Option<crate::catalog::playlist::PlaylistRef>,
    playlist_top: usize,
    list_view: scroll::ListViewport,
    playlist_bytes: usize,
    screen: Screen,
    browse_state: BrowseState,
    browse_retry: Option<Request>,
    inspected_track: Option<Track>,
    lyrics_scroll: Option<usize>,
    note: String,
    search_type: usize,
    catalog_context: String,
    kind: String,
    query: String,
    items: Vec<Track>,
    next: Option<String>,
    previous: Option<String>,
    selected: usize,
    queue_offset: usize,
    queue_revision: Option<u64>,
    catalog_offset: usize,
}
impl BrowseView {
    fn private(&self) -> bool {
        crate::catalog::playlist::private_kind(&self.kind)
            || self
                .inspected_track
                .as_ref()
                .is_some_and(|track| track.kind == "library-songs")
    }
}
pub(super) struct SongActions {
    track: Track,
    queue_index: Option<usize>,
    revision: u64,
    entry_id: Option<u64>,
    selected: usize,
    /// Page request that, once it actually applies the wheel-initiated shift,
    /// closes this menu; failures, retries and view changes keep it open.
    pending_scroll: Option<Box<Request>>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Intent {
    Append,
    Play,
    Next,
}

#[derive(Clone, Copy)]
enum SongAction {
    Lyrics,
    Song(Intent),
    PlayEntry,
    Remove,
    MoveUp,
    MoveDown,
    AddToPlaylist,
}
impl SongAction {
    fn label(self) -> &'static str {
        match self {
            Self::Lyrics => "Lyrics",
            Self::Song(Intent::Append) => "Append to end",
            Self::Song(Intent::Play) => "Play song — replaces queue",
            Self::Song(Intent::Next) => "Play next (FIFO)",
            Self::PlayEntry => "Play",
            Self::Remove => "Remove and advance (if current)",
            Self::MoveUp => "Move up",
            Self::MoveDown => "Move down",
            Self::AddToPlaylist => "Add song to Apple playlist…",
        }
    }
}
impl SongActions {
    fn actions(&self) -> &'static [SongAction] {
        use SongAction::*;
        if self.queue_index.is_some() {
            &[Lyrics, PlayEntry, Remove, MoveUp, MoveDown, AddToPlaylist]
        } else {
            &[
                Lyrics,
                Song(Intent::Append),
                Song(Intent::Play),
                Song(Intent::Next),
                AddToPlaylist,
            ]
        }
    }
    pub(super) fn click(&mut self, area: Rect, point: ratatui::layout::Position) -> bool {
        let actions = scroll::menu_rows(Self::block().inner(area))[1];
        if !actions.contains(point) || point.x + 1 >= actions.right() {
            return false;
        }
        let Some(index) = visible_range(self.selected, self.actions().len(), actions.height.into())
            .nth((point.y - actions.y).into())
        else {
            return false;
        };
        self.selected = index;
        true
    }
    fn block() -> Block<'static> {
        Block::bordered()
            .title(" SONG ACTIONS ")
            .padding(Padding::horizontal(1))
    }
}
/// A shortcut can mean a song edit or a collection menu, depending on the row.
#[derive(Clone, Copy)]
pub(super) enum QuickAction {
    Append,
    PlayNext,
    AlbumMenu,
    AlbumNext,
    PlaylistMenu,
    AddQueue,
}
impl QuickAction {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Append => "Append to end",
            Self::PlayNext | Self::AlbumNext => "Play next",
            Self::AlbumMenu => "Album actions",
            Self::PlaylistMenu => "Playlist actions",
            Self::AddQueue => "Add queue",
        }
    }
}

impl App {
    pub(super) fn shortcut(&self, key: &str) -> Option<QuickAction> {
        use QuickAction::*;
        if self.playlist_target.is_some() {
            return None;
        }
        // Collection actions are already valid while the first page loads.
        let kind = self.items.get(self.selected).map(|t| t.kind.as_str());
        match (key, kind) {
            ("enqueue", _) if self.playlist_view.is_some() => Some(PlaylistMenu),
            ("enqueue", _) if self.album_view.is_some() => Some(AlbumMenu),
            ("enqueue", Some("library-playlists")) => Some(PlaylistMenu),
            ("play_next", Some("library-playlists")) => Some(AddQueue),
            ("enqueue", Some("albums")) => Some(AlbumMenu),
            ("play_next", Some("albums")) => Some(AlbumNext),
            ("enqueue", Some("songs" | "library-songs")) => Some(Append),
            ("play_next", Some("songs" | "library-songs")) => Some(PlayNext),
            _ => None,
        }
    }
    pub(super) fn quick_action(&mut self, shortcut: &str) -> Option<Request> {
        use QuickAction::*;
        let action = self.shortcut(shortcut)?;
        match action {
            Append | PlayNext => Some(self.song_request(
                self.items.get(self.selected)?.clone(),
                if matches!(action, Append) {
                    Intent::Append
                } else {
                    Intent::Next
                },
            )),
            AlbumMenu => {
                self.open_album_actions();
                None
            }
            AlbumNext => {
                Some(self.album_request(self.selected_album()?, ipc::AlbumAction::PlayNext))
            }
            PlaylistMenu => {
                self.dialog_scroll = 0;
                self.playlist_dialog = Some(playlists::PlaylistDialog::Actions {
                    playlist: self.selected_playlist()?,
                    selected: 0,
                });
                None
            }
            AddQueue => {
                let playlist = self.selected_playlist()?;
                if playlist.can_edit {
                    self.playlist_confirm(
                        ipc::PlaylistWriteSource::Queue {
                            revision: self.revision(),
                        },
                        crate::catalog::playlist_write::WriteAction::Add { playlist },
                    );
                } else {
                    self.note = "This playlist is read-only".into();
                }
                None
            }
        }
    }
    pub(super) fn song_selection(&self) -> Option<usize> {
        self.song_actions.as_ref().map(|m| m.selected)
    }
}
impl App {
    pub(super) fn private_views_present(&self) -> bool {
        crate::catalog::playlist::private_kind(&self.kind)
            || self.playlist_dialog.is_some()
            || self
                .status
                .as_ref()
                .is_some_and(|s| s.playlist_write.is_some())
            || self
                .inspected_track
                .as_ref()
                .is_some_and(|track| track.kind == "library-songs")
            || self.back_stack.iter().any(BrowseView::private)
    }

    pub(super) fn trim_playlist_history(&mut self, current: usize) {
        let allowance = crate::catalog::album::MAX_ALBUM_BYTES.saturating_sub(current);
        let mut stored: usize = self.back_stack.iter().map(|view| view.playlist_bytes).sum();
        while stored > allowance {
            let Some(index) = self
                .back_stack
                .iter()
                .position(|view| view.playlist_bytes != 0)
            else {
                break;
            };
            stored -= self.back_stack.remove(index).playlist_bytes;
        }
    }

    pub(super) fn invalidate_private_views(&mut self) {
        if let Some(status) = self.status.as_mut()
            && status.playlist_write.take().is_some()
        {
            self.note.clear();
        }
        self.back_stack.retain(|view| !view.private());
        self.playlist_dialog = None;
        self.playlist_target = None;
        let private_browse = crate::catalog::playlist::private_kind(&self.kind);
        if private_browse {
            if self.playlist_tracks() {
                self.kind = "playlists".into();
            }
            self.query.clear();
            self.text.clear();
            self.input = Input::None;
            self.catalog_context.clear();
            self.items.clear();
            self.next = None;
            self.previous = None;
            self.selected = 0;
            self.catalog_offset = 0;
            self.playlist_view = None;
            self.playlist_top = 0;
            self.list_view = Default::default();
            self.detail_scroll = 0;
            self.empty_scroll = 0;
            self.playlist_bytes = 0;
            self.browse_state = BrowseState::Idle;
            self.browse_retry = None;
            self.song_actions = None;
            self.note = "Account changed; reopen the library or playlist".into();
        }
        if self
            .inspected_track
            .as_ref()
            .is_some_and(|track| track.kind == "library-songs")
        {
            self.inspected_track = None;
            self.lyrics_result = None;
            self.lyric_layout.clear();
            self.lyrics_scroll = None;
        }
    }

    pub(super) fn remember_view(&mut self) {
        if self.back_stack.len() == 8 {
            self.back_stack.remove(0);
        }
        self.back_stack.push(BrowseView {
            album_view: self.album_view.clone(),
            playlist_view: self.playlist_view.clone(),
            playlist_top: self.playlist_top,
            list_view: self.list_view.clone(),
            playlist_bytes: self.playlist_bytes,
            screen: self.screen,
            browse_state: self.browse_state,
            browse_retry: self.browse_retry.clone(),
            inspected_track: self.inspected_track.clone(),
            lyrics_scroll: self.lyrics_scroll,
            note: self.note.clone(),
            search_type: self.search_type,
            catalog_context: self.catalog_context.clone(),
            kind: self.kind.clone(),
            query: self.query.clone(),
            items: if self.screen == Screen::Queue {
                Vec::new()
            } else {
                std::mem::take(&mut self.items)
            },
            next: self.next.clone(),
            previous: self.previous.clone(),
            selected: self.selected,
            queue_offset: self.queue_offset,
            queue_revision: self.queue_view_revision,
            catalog_offset: self.catalog_offset,
        });
        self.playlist_bytes = 0;
    }
    pub(super) fn restore_view(&mut self) -> bool {
        let Some(view) = self.back_stack.pop() else {
            return false;
        };
        self.playlist_target = None;
        self.album_view = view.album_view;
        self.playlist_view = view.playlist_view;
        self.playlist_top = view.playlist_top;
        self.list_view = view.list_view;
        // A restored view re-fetches its pending pages: the pre-leave wheel
        // shift intent must not consume the restored reply and move rows.
        self.list_view.stop_append();
        self.list_view.forget_placement();
        self.rows_revision = self.rows_revision.wrapping_add(1);
        self.nav_top = None;
        self.detail_scroll = 0;
        self.empty_scroll = 0;
        self.queue_request = None;
        self.queue_retry = None;
        self.playlist_bytes = view.playlist_bytes;
        self.screen = view.screen;
        self.browse_state = view.browse_state;
        self.search_type = view.search_type;
        self.catalog_context = view.catalog_context;
        self.browse_retry = view.browse_retry;
        self.note = view.note;
        self.nav = view.screen.nav_index();
        self.kind = view.kind;
        self.query = view.query;
        self.items = if view.screen == Screen::Queue {
            if view.queue_revision != self.status.as_ref().map(|status| status.queue_revision) {
                self.list_view = Default::default();
            }
            self.list_view.forget_placement();
            self.queue_view_revision = None;
            Vec::new()
        } else {
            view.items
        };
        self.next = view.next;
        self.previous = view.previous;
        self.selected = view.selected;
        self.queue_offset = view.queue_offset;
        self.catalog_offset = view.catalog_offset;
        self.focus = Focus::Content;
        self.focus = Focus::Content;
        self.inspected_track = view.inspected_track;
        self.lyrics_scroll = view.lyrics_scroll;
        self.restore_lyrics_scroll = self.screen == Screen::Lyrics;
        self.input = Input::None;
        true
    }

    pub(super) fn checked_queue_edit(&self, index: usize, to: Option<usize>) -> Option<Request> {
        use crate::ipc::QueueAction;
        let row = self.queue_rows.get(index.checked_sub(self.queue_offset)?)?;
        let revision = self
            .queue_view_revision
            .filter(|revision| self.queue_revision_valid(*revision))?;
        let action = if let Some(to) = to {
            QueueAction::MoveBy {
                entry_id: row.entry_id,
                delta: if to > index { 1 } else { -1 },
            }
        } else {
            QueueAction::RemoveAndAdvance {
                entry_id: row.entry_id,
            }
        };
        Some(ipc::queue_action(revision, action))
    }
    fn queue_revision_valid(&self, revision: u64) -> bool {
        self.connected
            && self
                .status
                .as_ref()
                .is_none_or(|status| status.queue_revision == revision)
    }

    pub(super) fn close_queue_actions(&mut self) {
        if self
            .song_actions
            .as_ref()
            .is_some_and(|menu| menu.queue_index.is_some())
        {
            self.song_actions = None;
        }
    }
    pub(super) fn song_menu_area(&self, area: Rect) -> Option<Rect> {
        self.song_actions
            .as_ref()
            .map(|menu| scroll::centered(area, 80, menu.actions().len() as u16 + 6))
    }

    pub(super) fn scroll_song_menu(&mut self, direction: Direction) {
        if let Some(menu) = &mut self.song_actions {
            menu.selected = direction.step(menu.selected, menu.actions().len() - 1);
        }
    }

    pub(super) fn open_song_actions(&mut self, track: Track) {
        if self.screen == Screen::Queue
            && (!self.connected || self.queue_rows.get(self.selected).is_none())
        {
            return;
        }
        self.song_actions = Some(SongActions {
            track,
            entry_id: if self.screen == Screen::Queue {
                self.queue_rows.get(self.selected).map(|e| e.entry_id)
            } else {
                None
            },
            revision: self
                .queue_view_revision
                .or_else(|| self.status.as_ref().map(|status| status.queue_revision))
                .unwrap_or(0),
            queue_index: (self.screen == Screen::Queue)
                .then_some(self.queue_offset + self.selected),
            selected: 0,
            pending_scroll: None,
        });
    }
    /// Bind the wheel-initiated close to the page application that completes
    /// the shift: a newly issued request first, else the one already in
    /// flight. Without any pending page the rows already moved, so the menu
    /// closes now.
    pub(super) fn defer_menu_scroll(&mut self, request: Option<Request>) {
        let bound = request.or_else(|| {
            if self.browse_state == BrowseState::Loading {
                self.browse_retry.clone()
            } else if self.screen == Screen::Queue {
                self.queue_request.map(|offset| self.queue_page(offset))
            } else {
                None
            }
        });
        match bound.map(Box::new) {
            Some(bound) => {
                if let Some(menu) = self.song_actions.as_mut() {
                    menu.pending_scroll = Some(bound);
                }
            }
            None => self.song_actions = None,
        }
    }
    /// Close the open menu only when this applied page is the very shift the
    /// wheel that opened the intent started.
    pub(super) fn close_menu_after_scroll(&mut self, applied: &Request) {
        if let Some(menu) = self.song_actions.as_ref()
            && let Some(pending) = menu.pending_scroll.as_ref()
            && Self::page_request_matches(pending, applied)
        {
            self.song_actions = None;
        }
    }
    pub(super) fn queue_page(&self, offset: usize) -> Request {
        Request::QueuePage {
            offset,
            annotated: true,
        }
    }
    fn page_request_matches(pending: &Request, applied: &Request) -> bool {
        match (pending, applied) {
            (
                Request::Browse {
                    kind: pending_kind,
                    term: pending_term,
                    next: pending_next,
                },
                Request::Browse { kind, term, next },
            ) => pending_kind == kind && pending_term == term && pending_next == next,
            (
                Request::QueuePage {
                    offset: pending, ..
                },
                Request::QueuePage { offset, .. },
            ) => pending == offset,
            _ => false,
        }
    }
    pub(super) fn song_menu_key(&mut self, key: KeyCode) -> (bool, Option<Request>) {
        if self.song_actions.is_none() {
            return (false, None);
        }
        match key {
            KeyCode::Esc | KeyCode::Left => {
                self.song_actions = None;
            }
            KeyCode::Up | KeyCode::Char('k') => self.scroll_song_menu(Direction::Up),
            KeyCode::Down | KeyCode::Char('j') => self.scroll_song_menu(Direction::Down),
            // Keep the page retry reachable while the menu is open: a pending
            // page close waits for its application, so a failed fetch must be
            // retryable without leaving the menu first.
            KeyCode::Char('R') => {
                let request = if self.screen == Screen::Queue {
                    self.queue_retry.map(|offset| self.queue_page(offset))
                } else if self.browse_state == BrowseState::Failed {
                    self.browse_retry.clone()
                } else {
                    None
                };
                return (false, request);
            }
            KeyCode::Enter | KeyCode::Right => {
                let menu = self.song_actions.take().expect("song menu exists");
                if menu.queue_index.is_some()
                    && (!self.queue_revision_valid(menu.revision)
                        || self
                            .queue_view_revision
                            .is_some_and(|revision| revision != menu.revision))
                {
                    self.note = "Queue changed; select the song again".into();
                    return (false, None);
                }
                let action = menu.actions()[menu.selected];
                if matches!(action, SongAction::Lyrics) {
                    self.remember_view();
                    self.inspected_track = Some(menu.track);
                    self.go(Screen::Lyrics);
                    self.note = "Lyrics preview · playback unchanged".into();
                } else if menu.queue_index.is_some()
                    && self.queue_view_revision != Some(menu.revision)
                {
                    self.note = "Refresh Queue before editing".into();
                } else if matches!(action, SongAction::AddToPlaylist) {
                    let source = if let Some(entry_id) = menu.entry_id {
                        ipc::PlaylistWriteSource::Entry {
                            revision: menu.revision,
                            entry_id,
                        }
                    } else {
                        ipc::PlaylistWriteSource::Track {
                            track: Box::new(menu.track),
                        }
                    };
                    let request = self.playlist_destination(source);
                    return (false, Some(request));
                } else if let Some(index) = menu.queue_index {
                    let Some(entry_id) = menu.entry_id else {
                        self.note = "Refresh Queue before editing".into();
                        return (false, None);
                    };
                    let action = match action {
                        SongAction::PlayEntry => Some(ipc::QueueAction::PlayEntry { entry_id }),
                        SongAction::Remove => Some(ipc::QueueAction::RemoveAndAdvance { entry_id }),
                        SongAction::MoveUp if index > 0 => Some(ipc::QueueAction::MoveBy {
                            entry_id,
                            delta: -1,
                        }),
                        SongAction::MoveDown => {
                            Some(ipc::QueueAction::MoveBy { entry_id, delta: 1 })
                        }
                        _ => None,
                    };
                    return (false, action.map(|a| ipc::queue_action(menu.revision, a)));
                } else if let SongAction::Song(intent) = action {
                    return (false, Some(self.song_request(menu.track, intent)));
                }
            }
            _ => {}
        }
        (false, None)
    }
    pub(super) fn player_action(&mut self, index: usize) -> (bool, Option<Request>) {
        let volume = self
            .status
            .as_ref()
            .map_or(self.config.volume, |s| s.playback.volume);
        (
            index == 6,
            match index {
                0 => Some(Request::Toggle),
                1 => Some(Request::Next),
                2 => Some(Request::Previous),
                3 => Some(Request::Volume((volume + 0.05).min(1.0))),
                4 => Some(Request::Volume((volume - 0.05).max(0.0))),
                5 => Some(Request::Mute),
                _ => None,
            },
        )
    }
    pub(super) fn render_song_menu(&self, f: &mut Frame, p: Palette) {
        let Some(menu) = self.song_actions.as_ref() else {
            return;
        };
        let area = self.song_menu_area(f.area()).expect("song menu exists");
        f.render_widget(Clear, area);
        let block = SongActions::block().style(Style::default().fg(p.fg).bg(p.bg));
        let inner = block.inner(area);
        f.render_widget(block, area);
        let [title, actions, hint] = scroll::menu_rows(inner);
        f.render_widget(
            Paragraph::new(track_summary(&menu.track, title.width.into())),
            title,
        );
        let range = visible_range(menu.selected, menu.actions().len(), actions.height as usize);
        f.render_widget(
            List::new(
                range
                    .map(|i| {
                        ListItem::new(format!(
                            "{} {}",
                            if i == menu.selected { "›" } else { " " },
                            menu.actions()[i].label()
                        ))
                        .style(if i == menu.selected {
                            Style::default().fg(p.fg).bg(p.bg).bold().underlined()
                        } else {
                            Style::default().fg(p.fg)
                        })
                    })
                    .collect::<Vec<_>>(),
            ),
            actions,
        );
        scroll::indicator(f, actions, menu.selected, menu.actions().len() - 1, p);
        let playback = if self.status.as_ref().is_some_and(|s| !s.start_available) {
            format!(
                "Playback unavailable · {} then {}audio",
                self.binding("back"),
                self.command_key()
            )
        } else {
            "Play uses your saved token and the native CDM".into()
        };
        f.render_widget(
            Paragraph::new(vec![
                Line::from(format!(
                    "{} / {} or wheel · {} confirm · {} back",
                    self.binding("up"),
                    self.binding("down"),
                    self.binding("select"),
                    self.binding("back")
                )),
                Line::from(playback),
            ]),
            hint,
        );
    }
}
