//! Route input in priority order, with shared player controls for clicks and shortcuts.
use super::*;
use crossterm::event::KeyEvent;

type KeyResult = (bool, Option<Request>);

impl App {
    fn menu_key(&self, key: KeyEvent) -> KeyCode {
        match keys::action_for(key, &self.config.keybindings) {
            Some("up") => KeyCode::Up,
            Some("down") => KeyCode::Down,
            Some("select" | "menu_right") => KeyCode::Enter,
            Some("back" | "menu_left") => KeyCode::Esc,
            _ => key.code,
        }
    }

    pub(super) fn key(&mut self, k: KeyEvent) -> Result<KeyResult> {
        if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
            return Ok((true, None));
        }
        if let Some(result) = self.modal_key(k) {
            return Ok(result);
        }
        if self.input != Input::None {
            return self.text_key(k);
        }
        self.view_key(k)
    }

    // Modal input owns the event even when it produces no command.
    fn modal_key(&mut self, k: KeyEvent) -> Option<KeyResult> {
        if self.updater.open {
            let window = Rect::new(0, 0, self.viewport.width, self.viewport.height);
            if k.modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            {
                return Some((false, None));
            }
            if updates::large_enough(window) || k.code == KeyCode::Esc {
                self.updater.key(k.code)
            }
            return Some((false, None));
        }
        if self.theme_picker.is_some() {
            return Some((false, self.theme_key(self.menu_key(k))));
        }
        if let Some(dialog) = &self.dialog {
            let code = if matches!(dialog, Dialog::History { .. }) {
                match keys::action_for(k, &self.config.keybindings) {
                    Some("remove") => KeyCode::Delete,
                    Some("page") => KeyCode::PageDown,
                    Some("page_back") => KeyCode::PageUp,
                    _ => self.menu_key(k),
                }
            } else if k
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            {
                return Some((false, None));
            } else {
                k.code
            };
            return Some((false, self.dialog_key(code)));
        }
        if let Some(input) = self.token_input.as_mut() {
            match k.code {
                KeyCode::Esc => {
                    self.token_input = None;
                    self.note = "Login cancelled; saved token unchanged.".into();
                }
                KeyCode::Enter => {
                    let input = self.token_input.take().expect("token input exists");
                    match input.finish() {
                        Ok(token) => {
                            self.auth_job = Some(LocalAuth::Save(token));
                            self.note = "Saving token privately…".into();
                        }
                        Err(_) => {
                            self.token_input = Some(TokenInput::default());
                            self.note="Invalid token. Paste one token, at most 16 KiB, without internal whitespace.".into();
                        }
                    }
                }
                KeyCode::Char('u') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                    input.clear();
                    self.dialog_scroll = usize::MAX;
                }
                KeyCode::Backspace => {
                    input.backspace();
                    self.dialog_scroll = usize::MAX;
                }
                KeyCode::Char(c)
                    if !k
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    input.append(&c.to_string());
                    self.dialog_scroll = usize::MAX;
                }
                _ => {}
            }
            return Some((false, None));
        }
        if let Some(dialog) = &self.playlist_dialog {
            let code = if matches!(dialog, playlists::PlaylistDialog::Actions { .. }) {
                self.menu_key(k)
            } else {
                k.code
            };
            return Some(self.playlist_menu_key(code));
        }
        if self.album_actions.is_some() {
            return Some(self.album_menu_key(self.menu_key(k)));
        }
        if self.song_actions.is_some() {
            return Some(self.song_menu_key(self.menu_key(k)));
        }
        None
    }

    fn text_key(&mut self, k: KeyEvent) -> Result<KeyResult> {
        match k.code {
            KeyCode::Esc => {
                self.input = Input::None;
                self.text.clear();
            }
            KeyCode::Backspace => {
                self.text.pop();
            }
            KeyCode::Enter => {
                let r = if self.input == Input::Search {
                    if self.text.trim().is_empty() {
                        self.note = "Enter a song, album or artist to search".into();
                        return Ok((false, None));
                    }
                    if !matches!(self.screen, Screen::Search) {
                        self.screen = Screen::Search;
                    }
                    self.nav = self.screen.nav_index();
                    self.focus = Focus::Content;
                    self.items.clear();
                    self.list_view = Default::default();
                    self.detail_scroll = 0;
                    self.empty_scroll = 0;
                    self.album_view = None;
                    self.playlist_view = None;
                    self.playlist_target = None;
                    self.next = None;
                    self.previous = None;
                    self.catalog_offset = 0;
                    self.back_stack.clear();
                    self.note = "Searching…".into();
                    self.browse_state = BrowseState::Loading;
                    self.browse_retry = None;
                    self.selected = 0;
                    self.query = self.text.trim().into();
                    self.kind = format!(
                        "search:{}",
                        ["songs", "albums", "artists", "library-songs"][self.search_type]
                    );
                    Some(self.page_request())
                } else {
                    self.command()?
                };
                self.input = Input::None;
                self.text.clear();
                return Ok((false, r));
            }
            KeyCode::Char(c)
                if !k
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                if self.text.len() + c.len_utf8() <= 512 {
                    self.text.push(c);
                }
            }
            KeyCode::F(2) | KeyCode::Tab | KeyCode::Up | KeyCode::Down
                if self.input == Input::Search =>
            {
                self.search_type = (self.search_type + 1) % 4
            }
            _ => {}
        }
        Ok((false, None))
    }

    fn view_key(&mut self, k: KeyEvent) -> Result<KeyResult> {
        let action = keys::action_for(k, &self.config.keybindings);
        if self.focus != Focus::Navigation && action.is_none_or(|a| a == "lyrics_refresh") {
            match k.code {
                KeyCode::Char('N') if self.screen == Screen::Playlists => {
                    self.playlist_name(false);
                    return Ok((false, None));
                }
                KeyCode::Char('S') if matches!(self.screen, Screen::Playlists | Screen::Queue) => {
                    self.playlist_name(true);
                    return Ok((false, None));
                }
                KeyCode::Char('u') if self.screen == Screen::Queue => {
                    return Ok((
                        false,
                        Some(ipc::queue_action(self.revision(), ipc::QueueAction::Undo)),
                    ));
                }
                KeyCode::Char('c') => {
                    if let Some(op) = self
                        .status
                        .as_ref()
                        .and_then(|s| s.operation.as_ref())
                        .filter(|o| o.phase == "preparing")
                    {
                        return Ok((false, Some(Request::CancelOperation(op.id.clone()))));
                    }
                }
                KeyCode::F(5) if self.screen == Screen::Playlists => {
                    return Ok((false, Some(self.page_request())));
                }
                KeyCode::Char('R')
                    if self.screen == Screen::Queue && self.queue_retry.is_some() =>
                {
                    return Ok((
                        false,
                        self.queue_retry.map(|offset| self.queue_page(offset)),
                    ));
                }
                KeyCode::Char('R') if self.screen == Screen::AudioInfo => {
                    self.refresh_diagnostics();
                    return Ok((false, None));
                }
                KeyCode::Char('R') if self.browse_state == BrowseState::Limited => {
                    return Ok((false, None));
                }
                KeyCode::Char('R')
                    if !matches!(self.screen, Screen::Lyrics | Screen::NowPlaying) =>
                {
                    return Ok((
                        false,
                        self.browse_retry.clone().or(Some(Request::RetryOperation)),
                    ));
                }
                _ => {}
            }
        }
        if self.screen == Screen::Equalizer
            && k.modifiers.is_empty()
            && self.focus != Focus::Navigation
            && !matches!(self.focus, Focus::Player(_))
            && matches!(
                k.code,
                KeyCode::Up
                    | KeyCode::Down
                    | KeyCode::Left
                    | KeyCode::Right
                    | KeyCode::Enter
                    | KeyCode::Home
                    | KeyCode::Char('j' | 'k' | 'b' | 'r')
            )
        {
            return Ok((false, self.equalizer_key(k.code)));
        }
        if let Focus::Player(index) = self.focus {
            match action {
                Some("menu_left") => {
                    if index > 0 {
                        self.focus = Focus::Player(index - 1);
                    } else {
                        self.focus = Focus::Navigation;
                        self.nav = self.screen.nav_index();
                    }
                    return Ok((false, None));
                }
                Some("menu_right") => {
                    self.focus = Focus::Player((index + 1).min(player::ACTIONS.len() - 1));
                    return Ok((false, None));
                }
                Some("select") => return Ok(self.player_action(index)),
                Some("up" | "down") => {
                    self.focus = Focus::Content;
                    return Ok((false, None));
                }
                _ => {}
            }
        }
        if action == Some("down")
            && k.code == KeyCode::Down
            && self.screen == Screen::NowPlaying
            && self.focus != Focus::Navigation
            && !matches!(
                self.lyrics_result.as_ref().map(|r| &r.state),
                Some(lyrics::LyricsState::Found(_))
            )
        {
            self.focus = Focus::Player(0);
            return Ok((false, None));
        }

        if matches!(action, Some("down" | "up"))
            && matches!(self.screen, Screen::NowPlaying | Screen::Lyrics)
            && self.focus != Focus::Navigation
        {
            let area = player::lyrics_area(self, self.viewport);
            player::scroll_lyrics(self, area, direction(action == Some("down")));
            return Ok((false, None));
        }
        if self.focus != Focus::Navigation && matches!(action, Some("up" | "down")) {
            let main = navigation::layout(self.viewport, self.screen).main;
            let direction = direction(action == Some("down"));
            match self.screen {
                Screen::AudioInfo => {
                    audio_info::scroll(self, main, direction);
                    return Ok((false, None));
                }
                Screen::Help => {
                    self.scroll_help(main, direction);
                    return Ok((false, None));
                }
                _ => {}
            }
        }

        if let Some(result) = action.and_then(|name| self.transport_action(name)) {
            return Ok(result);
        }
        self.global_key(k, action)
    }

    fn global_key(&mut self, k: KeyEvent, action: Option<&str>) -> Result<KeyResult> {
        let mut req = None;
        match action {
            Some("lyrics_follow") => self.lyrics_scroll = None,
            Some("lyrics_refresh") => {
                self.lyrics_generation = self.lyrics_generation.wrapping_add(1);
                self.lyrics_scroll = None;
            }
            Some("login") => {
                self.dialog_scroll = 0;
                self.token_input = Some(TokenInput::default());
            }
            Some("search") => {
                self.focus = Focus::Content;
                self.input = Input::Search;
                self.text = self.query.clone();
            }
            Some("command") => {
                self.input = Input::Command;
                self.text.clear();
            }
            Some("down" | "up") => {
                let direction = direction(action == Some("down"));
                if self.focus == Focus::Navigation {
                    self.nav = match direction {
                        Direction::Down => (self.nav + 1) % SCREENS.len(),
                        Direction::Up => self.nav.saturating_sub(1),
                    };
                    self.nav_top = None;
                } else {
                    self.move_list_selection(direction);
                }
            }
            Some("focus") => {
                if self.focus == Focus::Navigation {
                    self.focus = Focus::Content;
                    if self.screen == Screen::NowPlaying {
                        self.focus = Focus::Player(0);
                    }
                } else if matches!(self.focus, Focus::Player(_)) {
                    self.focus = Focus::Content;
                } else {
                    self.focus = Focus::Navigation;
                    self.nav = self.screen.nav_index();
                    self.nav_top = None;
                }
            }
            Some("back" | "menu_left")
                if self.focus != Focus::Navigation && self.restore_view() =>
            {
                if self.screen == Screen::Queue {
                    req = Some(self.page_request());
                } else if self.browse_state == BrowseState::Loading {
                    req = self.browse_retry.clone();
                }
            }
            Some("back" | "menu_left") => {
                self.focus = Focus::Content;
                self.focus = Focus::Navigation;
                self.nav = self.screen.nav_index();
                self.nav_top = None;
            }
            Some("menu_right")
                if self.focus != Focus::Navigation && self.screen == Screen::NowPlaying =>
            {
                self.focus = Focus::Player(0);
            }

            Some("select" | "menu_right") => {
                if self.focus == Focus::Navigation {
                    if Screen::MAIN[self.nav] == Screen::Lyrics {
                        self.inspected_track = None;
                        self.remember_view();
                    }
                    req = self.go(Screen::MAIN[self.nav]);
                } else if self.catalog_screen() && self.catalog_selection_hidden() {
                    return Ok((false, self.reveal_selection()));
                } else if self.screen == Screen::Settings {
                    if self.settings_selection_hidden() {
                        self.list_view.top = None;
                        return Ok((false, None));
                    }
                    return Ok(self.settings_action());
                } else if let Some(track) = self.items.get(self.selected).cloned() {
                    if track.kind == "library-playlists" && self.playlist_target.is_some() {
                        let playlist = self.selected_playlist().expect("playlist row");
                        if !playlist.can_edit {
                            self.note =
                                "This playlist is read-only; choose an editable destination".into();
                            return Ok((false, None));
                        }
                        let source = self.playlist_target.take().expect("destination source");
                        self.playlist_confirm(
                            source,
                            crate::catalog::playlist_write::WriteAction::Add { playlist },
                        );
                    } else if track.kind == "songs" || track.kind == "library-songs" {
                        self.open_song_actions(track);
                    } else {
                        let playlist = self.selected_playlist();
                        let album = self.selected_album();
                        self.remember_view();
                        self.catalog_offset = 0;
                        self.list_view = Default::default();
                        self.detail_scroll = 0;
                        self.empty_scroll = 0;
                        self.playlist_top = 0;
                        self.playlist_bytes = 0;
                        self.playlist_view = playlist;
                        self.album_view = album;
                        self.kind = format!("open:{}:{}", track.kind, track.id);
                        self.query.clear();
                        self.selected = 0;
                        self.items.clear();
                        self.next = None;
                        self.previous = None;
                        self.note = "Loading public catalog items…".into();
                        req = Some(self.page_request());
                    }
                }
            }
            Some(shortcut @ ("enqueue" | "play_next"))
                if self.focus == Focus::Content && self.catalog_screen() =>
            {
                if self.catalog_selection_hidden() {
                    return Ok((false, self.reveal_selection()));
                }
                req = self.quick_action(shortcut);
            }
            Some("remove") if self.screen == Screen::Queue && self.selection_on_page() => {
                req = self.checked_queue_edit(self.queue_offset + self.selected, None)
            }
            Some("move_up")
                if self.screen == Screen::Queue
                    && self.selection_on_page()
                    && self.queue_offset + self.selected > 0 =>
            {
                let from = self.queue_offset + self.selected;
                req = self.checked_queue_edit(from, Some(from - 1));
                self.selected = self.selected.saturating_sub(1);
            }
            Some("move_down") if self.screen == Screen::Queue && self.selection_on_page() => {
                let from = self.queue_offset + self.selected;
                if self.status.as_ref().is_some_and(|s| from + 1 < s.queue_len) {
                    req = self.checked_queue_edit(from, Some(from + 1));
                    self.selected = (self.selected + 1).min(self.items.len().saturating_sub(1));
                }
            }
            Some("page_back" | "page") if self.catalog_screen() => {
                let down = action == Some("page");
                if self.playlist_tracks() {
                    self.list_view.top = None;
                    self.selected = if down {
                        self.selected
                            .saturating_add(playlists::TRACK_WINDOW)
                            .min(self.items.len().saturating_sub(1))
                    } else {
                        self.selected.saturating_sub(playlists::TRACK_WINDOW)
                    };
                    if down {
                        req = self.playlist_page(true);
                    }
                } else {
                    req = self.keyboard_page(direction(down));
                }
            }
            Some("seek_back") | Some("seek_forward") => {
                if self.status.is_some() {
                    let offset = if action == Some("seek_forward") {
                        10_000_000
                    } else {
                        -10_000_000
                    };
                    req = Some(Request::SeekBy(offset));
                }
            }
            Some("shuffle") => req = Some(Request::Shuffle),
            Some("repeat") => req = Some(Request::Repeat),
            Some("help") => {
                self.go(Screen::Help);
            }
            Some("settings") => {
                self.go(Screen::Settings);
            }
            Some("equalizer") => {
                if self.screen != Screen::Settings {
                    self.go(Screen::Settings);
                }
                self.go(Screen::Equalizer);
            }
            Some("lyrics") => {
                let inspect = matches!(
                    self.screen,
                    Screen::Search | Screen::Library | Screen::Playlists | Screen::Queue
                );
                let selected = if inspect && self.selection_on_page() {
                    self.items.get(self.selected).cloned()
                } else {
                    None
                };
                if inspect {
                    self.remember_view();
                }
                self.inspected_track = selected;
                self.go(Screen::Lyrics);
                if self.lyrics_preview() {
                    self.note = "Lyrics preview for the selected song; playback unchanged.".into();
                }
            }
            Some("visualizer") => self.note = "Visualizer is not implemented in this build.".into(),
            _ => match k.code {
                KeyCode::Char(c @ '1'..='7') => {
                    let destination = Screen::MAIN[c as usize - '1' as usize];
                    if destination == Screen::Lyrics {
                        self.inspected_track = None;
                        self.remember_view();
                    }
                    req = self.go(destination);
                }
                KeyCode::Up | KeyCode::Down => {
                    self.move_list_selection(direction(k.code == KeyCode::Down));
                }
                _ => {}
            },
        }
        self.update_playlist_top();
        if req.is_none() && self.focus == Focus::Content && matches!(action, Some("down" | "page"))
        {
            req = self.playlist_page(false);
        }
        Ok((false, req))
    }

    pub(super) fn player_action(&self, index: usize) -> KeyResult {
        player::ACTIONS
            .get(index)
            .and_then(|(name, _)| self.transport_action(name))
            .unwrap_or_default()
    }

    fn transport_action(&self, name: &str) -> Option<KeyResult> {
        let request = match name {
            "quit" => return Some((true, None)),
            "toggle" => Request::Toggle,
            "next" => Request::Next,
            "previous" => Request::Previous,
            "mute" => Request::Mute,
            "volume_up" | "volume_down" => {
                let v = self
                    .status
                    .as_ref()
                    .map_or(self.config.volume, |s| s.playback.volume);
                let delta = if name == "volume_up" { 0.05 } else { -0.05 };
                Request::Volume((v + delta).clamp(0.0, 1.0))
            }
            _ => return None,
        };
        Some((false, Some(request)))
    }
}
