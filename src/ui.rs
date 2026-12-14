//! Event-driven terminal client. Only visible rows are constructed.
mod album;
mod audio_info;
mod dialog;
mod equalizer;
mod settings;
use dialog::{Confirmation, Dialog};
#[cfg(test)]
mod flow_tests;
mod interaction;
mod keyboard;
use interaction::Intent;
mod labels;
use labels::track_summary;
#[cfg(test)]
mod keyboard_tests;
mod player;
mod playlists;
mod runtime;
use crate::{
    artwork::{self, CoverRequest, CoverResult},
    auth::{self, LocalAuth, TokenInput},
    config::{Config, Paths, PerformanceMode},
    diagnostics,
    input::{Events, InputEvent as Event},
    ipc::{self, Request},
    keys,
    lyrics::{self, LyricsQuery, LyricsRequest, LyricsResult},
    model::{Page, Track},
    service::{Reply, Status},
};
use anyhow::{Context, Result};
use crossterm::{
    event::{
        DisableMouseCapture, EnableMouseCapture, KeyCode, KeyModifiers, MouseButton, MouseEventKind,
    },
    execute,
};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect, Size},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Gauge, List, ListItem, Padding, Paragraph, Wrap},
};
use std::{
    io::{IsTerminal, stdout},
    ops::Range,
};
use tokio::sync::mpsc;

mod graphics;
mod lyric_layout;
mod mouse;
mod navigation;
mod scroll;
use navigation::Focus;
pub use navigation::Screen;
use scroll::{Direction, direction};
pub const SCREENS: &[&str] = &[
    "Search",
    "Library",
    "Playlists",
    "Queue",
    "Now Playing",
    "Lyrics",
    "Settings",
];
pub fn visible_range(selected: usize, len: usize, height: usize) -> Range<usize> {
    if len == 0 || height == 0 {
        return 0..0;
    }
    let start = selected
        .min(len - 1)
        .saturating_sub(height / 2)
        .min(len.saturating_sub(height));
    start..(start + height).min(len)
}
#[derive(Clone, Copy)]
struct Palette {
    bg: Color,
    fg: Color,
    muted: Color,
    accent: Color,
    panel: Color,
}
fn palette(c: &Config) -> Palette {
    let (bg, fg, muted, accent, panel) = match c.theme.as_str() {
        "light" | "catppuccin_latte" => (0xeff1f5, 0x4c4f69, 0x6c6f85, 0x8839ef, 0xe6e9ef),
        "gruvbox" => (0x282828, 0xebdbb2, 0xa89984, 0xfabd2f, 0x32302f),
        "nord" => (0x2e3440, 0xeceff4, 0x9caabc, 0x88c0d0, 0x3b4252),
        "monochrome" => (0x000000, 0xffffff, 0xffffff, 0xffffff, 0x000000),
        "tokyo_night" | "tokio" => (0x1a1b26, 0xc0caf5, 0x9aa5ce, 0x7aa2f7, 0x24283b),
        "graphite" => (0x161619, 0xe6e3df, 0xaaa6ad, 0xb8a7d9, 0x202024),
        "dark" => (0x111318, 0xe6e6e6, 0x939ba8, 0x84c7b5, 0x1c2028),
        _ => (0x1e1e2e, 0xcdd6f4, 0x9399b2, 0xcba6f7, 0x313244),
    };
    let rgb = |n: u32| Color::Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8);
    let custom = |name: &str, n: u32| {
        c.colors
            .get(name)
            .filter(|_| c.theme == "custom")
            .and_then(|v| u32::from_str_radix(v.trim_start_matches('#'), 16).ok())
            .map_or(rgb(n), rgb)
    };
    Palette {
        bg: custom("background", bg),
        fg: custom("foreground", fg),
        muted: custom("muted", muted),
        accent: custom("accent", accent),
        panel: custom("panel", panel),
    }
}
#[derive(Default, PartialEq)]
enum Input {
    #[default]
    None,
    Search,
    Command,
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum BrowseState {
    #[default]
    Idle,
    Loading,
    Ready,
    Failed,
    Rejected,
    Limited,
}
pub struct App {
    eq_selected: usize,
    eq_preset: usize,
    eq_pending: Option<rustune_core::equalizer::EqSettings>,
    eq_confirmed: rustune_core::equalizer::EqSettings,
    pub config: Config,
    pub status: Option<Status>,
    pub screen: Screen,
    pub selected: usize,
    focus: Focus,
    song_actions: Option<interaction::SongActions>,
    album_actions: Option<album::AlbumActions>,
    album_view: Option<crate::catalog::album::AlbumRef>,
    playlist_view: Option<crate::catalog::playlist::PlaylistRef>,
    playlist_top: usize,
    list_view: scroll::ListViewport,
    rows_revision: u64,
    nav_top: Option<usize>,
    detail_scroll: usize,
    help_scroll: usize,
    empty_scroll: usize,
    dialog_scroll: usize,
    playlist_bytes: usize,
    account_generation: Option<u64>,
    playlist_dialog: Option<playlists::PlaylistDialog>,
    playlist_target: Option<ipc::PlaylistWriteSource>,
    queue_rows: Vec<crate::queue::QueueEntry>,
    queue_upcoming: std::collections::HashMap<u64, usize>,
    nav: usize,
    items: Vec<Track>,
    next: Option<String>,
    previous: Option<String>,
    queue_offset: usize,
    queue_request: Option<usize>,
    queue_retry: Option<usize>,
    queue_view_revision: Option<u64>,
    catalog_offset: usize,
    back_stack: Vec<interaction::BrowseView>,
    input: Input,
    text: String,
    query: String,
    catalog_context: String,
    kind: String,
    search_type: usize,
    note: String,
    busy: bool,
    browse_state: BrowseState,
    browse_retry: Option<Request>,
    connected: bool,
    lyric_layout: lyric_layout::WrappedLyrics,
    cover: Option<CoverResult>,
    graphics: graphics::Graphics,
    token_input: Option<TokenInput>,
    dialog: Option<Dialog>,
    auth_job: Option<LocalAuth>,
    token_stored: bool,
    diagnostics: Option<diagnostics::Report>,
    diagnostics_generation: u64,
    audio_info_scroll: usize,
    lyrics_result: Option<LyricsResult>,
    lyrics_generation: u64,
    lyrics_scroll: Option<usize>,
    restore_lyrics_scroll: bool,
    viewport: Size,
    inspected_track: Option<Track>,
}
impl App {
    fn private_view_guard(&mut self, paths: &Paths) -> Option<nix::fcntl::Flock<std::fs::File>> {
        if !self.private_views_present() {
            return None;
        }
        let lock = auth::token_publication(paths).ok();
        let current = auth::token_stamp(paths).map(auth::TokenStamp::generation);
        if lock.is_none() || current != self.account_generation {
            self.invalidate_private_views();
        }
        lock
    }

    fn dispatch(&mut self, jobs: &mpsc::Sender<Request>, request: Request) {
        if matches!(request, Request::Browse { .. }) {
            self.browse_state = BrowseState::Loading;
            self.browse_retry = Some(request.clone());
        }
        if let Request::QueuePage { offset, .. } = &request {
            self.queue_request = Some(*offset);
            self.queue_retry = None;
        }
        match jobs.try_send(request) {
            Ok(()) => self.busy = true,
            Err(error) => {
                self.request_failed(&error.into_inner());
                self.note = "Command queue is full; wait for the current request.".into();
            }
        }
    }
    fn request_failed(&mut self, request: &Request) {
        if matches!(request, Request::History | Request::DeleteHistory(_))
            && matches!(self.dialog, Some(Dialog::History { .. }))
        {
            self.dialog = None;
        }
        if let Request::Browse { kind, term, .. } = request
            && kind == &self.kind
            && term == &self.query
        {
            self.browse_state = BrowseState::Failed;
            self.browse_retry = Some(request.clone());
        }
        if let Request::QueuePage { offset, .. } = request
            && self.queue_request == Some(*offset)
        {
            self.queue_request = None;
            self.queue_retry = Some(*offset);
        }
        if let Request::Equalizer(settings) = request
            && self.eq_pending.as_ref() == Some(settings)
        {
            self.eq_pending = None;
            self.config.equalizer = self.eq_confirmed.clone();
        }
    }
    pub fn new(config: Config) -> Self {
        let eq_confirmed = config.equalizer.clone();
        Self {
            eq_selected: 0,
            eq_preset: 0,
            eq_pending: None,
            eq_confirmed,
            config,
            status: None,
            screen: Screen::Search,
            selected: 0,
            focus: Focus::Content,
            song_actions: None,
            album_actions: None,
            album_view: None,
            playlist_view: None,
            playlist_top: 0,
            list_view: Default::default(),
            rows_revision: 0,
            nav_top: None,
            detail_scroll: 0,
            help_scroll: 0,
            empty_scroll: 0,
            dialog_scroll: 0,
            playlist_bytes: 0,
            account_generation: None,
            playlist_dialog: None,
            playlist_target: None,
            queue_rows: Vec::new(),
            queue_upcoming: std::collections::HashMap::new(),
            nav: 0,
            items: Vec::new(),
            next: None,
            previous: None,
            queue_offset: 0,
            queue_request: None,
            queue_retry: None,
            queue_view_revision: None,
            catalog_offset: 0,
            back_stack: Vec::new(),
            input: Input::None,
            text: String::new(),
            query: String::new(),
            catalog_context: "Apple Music catalog".into(),
            kind: "search:songs".into(),
            search_type: 0,
            note: String::new(),
            busy: false,
            browse_state: BrowseState::Idle,
            browse_retry: None,
            connected: true,
            lyric_layout: Default::default(),
            cover: None,
            graphics: graphics::Graphics::default(),
            token_input: None,
            dialog: None,
            auth_job: None,
            token_stored: false,
            diagnostics: None,
            diagnostics_generation: 0,
            audio_info_scroll: 0,
            lyrics_result: None,
            lyrics_generation: 0,
            lyrics_scroll: None,
            restore_lyrics_scroll: false,
            viewport: Size::new(100, 30),
            inspected_track: None,
        }
    }
    pub fn artwork_request(&self, size: Size) -> Option<CoverRequest> {
        let profile = self
            .status
            .as_ref()
            .map_or(self.config.performance, |s| s.profile);
        if self.screen == Screen::Lyrics
            || !self.config.artwork
            || profile.limits().artwork_entries == 0
        {
            return None;
        }
        let cover_size = if self.screen == Screen::NowPlaying {
            player::cover_size(self, size)?
        } else if navigation::layout(size, self.screen).detail.is_some() && size.height >= 28 {
            artwork::COVER_SIZE
        } else {
            return None;
        };
        let protocol = self.graphics.resolve(&self.config, cover_size).ok()?;
        let url = self.displayed_track()?.artwork.as_ref()?.clone();
        let background = match palette(&self.config).bg {
            Color::Rgb(r, g, b) => [r, g, b],
            _ => [0, 0, 0],
        };
        Some(CoverRequest {
            size: cover_size,
            url,
            profile,
            protocol,
            cell: if protocol == ratatui_image::picker::ProtocolType::Halfblocks {
                (10, 20)
            } else {
                self.graphics.cell
            },
            image_id: self.graphics.image_id,
            background,
        })
    }
    fn smooth_error(&self, size: Size) -> Option<String> {
        self.graphics
            .resolve(&self.config, size)
            .err()
            .map(|reason| {
                format!("Smooth artwork unavailable.\n{reason}\nChoose Auto in Settings.")
            })
    }
    pub fn accept_artwork(&mut self, cover: CoverResult) {
        self.cover = Some(cover);
    }
    pub fn lyrics_request(&self) -> Option<LyricsRequest> {
        if !self.config.lyrics || !matches!(self.screen, Screen::NowPlaying | Screen::Lyrics) {
            return None;
        }
        let mut query = LyricsQuery::from_track(self.displayed_track()?)?;
        query.generation = self.lyrics_generation;
        Some(LyricsRequest {
            query,
            profile: self
                .status
                .as_ref()
                .map_or(self.config.performance, |s| s.profile),
        })
    }
    pub fn accept_lyrics(&mut self, result: LyricsResult) {
        self.lyrics_result = Some(result);
    }
    fn on_status(&mut self, status: Status) -> Option<Request> {
        let account_changed = self.account_generation != status.account_generation;
        if account_changed {
            self.account_generation = status.account_generation;
            self.invalidate_private_views();
        }
        if !self.connected {
            self.connected = true;
            self.note = "Connected to service".into();
        }
        if let Some(appearance) = &status.appearance {
            self.config.theme = appearance.theme.clone();
            self.config.artwork = appearance.artwork;
            self.config.artwork_style = appearance.artwork_style;
            self.config.lyrics = appearance.lyrics;
            self.config.save_history = appearance.save_history;
        }
        self.config.performance = status.profile;
        self.eq_confirmed = status.equalizer.clone();
        if self.eq_pending.as_ref() == Some(&status.equalizer) {
            self.eq_pending = None;
        }
        if self.eq_pending.is_none() {
            self.config.equalizer = status.equalizer.clone();
        }
        if status.sleep_remaining.is_none()
            && self
                .status
                .as_ref()
                .is_some_and(|s| s.sleep_remaining.is_some())
        {
            self.note = status.message.clone();
        }
        let refresh_queue = self.update_queue_view(&status);
        if let Some(write) = &status.playlist_write
            && self
                .status
                .as_ref()
                .and_then(|s| s.playlist_write.as_ref())
                .is_none_or(|old| old.id != write.id || old.phase != write.phase)
        {
            self.note = format!(
                "Playlist write {} · {}playlist-status",
                write.phase,
                self.command_key()
            );
        }
        self.status = Some(status);
        (refresh_queue
            || account_changed && matches!(self.screen, Screen::Library | Screen::Playlists))
        .then(|| self.page_request())
    }

    fn update_queue_view(&mut self, status: &Status) -> bool {
        let queue_replaced = self.status.as_ref().is_none_or(|old| {
            old.queue_revision != status.queue_revision
                || old.pid != status.pid
                || old.profile != status.profile
        });
        let changed = queue_replaced
            || self.status.as_ref().is_some_and(|old| {
                old.queue_len != status.queue_len || old.current != status.current
            });
        if changed {
            self.close_queue_actions();
            if self.screen == Screen::Queue && queue_replaced {
                self.items.clear();
                self.queue_rows.clear();
                self.queue_upcoming.clear();
                self.queue_view_revision = None;
                self.queue_request = None;
                self.queue_retry = None;
                self.list_view = Default::default();
                if self.queue_offset >= status.queue_len {
                    let size = status.profile.limits().page_size;
                    self.queue_offset = status.queue_len.saturating_sub(1) / size * size;
                    self.selected = 0;
                } else if let Some(old) = &self.status
                    && old.profile != status.profile
                {
                    let size = status.profile.limits().page_size;
                    let position =
                        (self.queue_offset + self.selected).min(status.queue_len.saturating_sub(1));
                    self.queue_offset = position / size * size;
                    self.selected = position % size;
                }
            }
        }
        self.screen == Screen::Queue
            && (queue_replaced
                || changed && self.queue_request.is_none() && self.queue_retry.is_none())
    }

    fn displayed_track(&self) -> Option<&Track> {
        if self.screen == Screen::Lyrics {
            self.inspected_track
                .as_ref()
                .or_else(|| self.status.as_ref()?.playback.track.as_ref())
        } else if matches!(
            self.screen,
            Screen::Search | Screen::Library | Screen::Playlists | Screen::Queue
        ) {
            self.selection_on_page()
                .then(|| self.items.get(self.selected))
                .flatten()
        } else {
            self.status.as_ref()?.playback.track.as_ref()
        }
    }
    fn lyrics_preview(&self) -> bool {
        self.screen == Screen::Lyrics && self.inspected_track.is_some()
    }
    fn displayed_position(&self) -> f64 {
        if self.lyrics_preview() {
            0.0
        } else {
            self.status.as_ref().map_or(0.0, |s| s.playback.position)
        }
    }
    fn render_cover(&self, f: &mut Frame, area: Rect, p: Palette) {
        let area = Rect::new(area.x, area.y, 26, 14);
        f.render_widget(
            Block::bordered()
                .title(" ARTWORK ")
                .border_style(Style::default().fg(p.fg)),
            area,
        );
        let inner = Rect::new(area.x + 1, area.y + 1, 24, 12);
        let key = self.artwork_request(Size::new(f.area().width, f.area().height));
        let cover = self
            .cover
            .as_ref()
            .filter(|c| Some(&c.request) == key.as_ref());
        if let Some(image) = cover.and_then(|c| c.image.as_ref()) {
            f.render_widget(ratatui_image::Image::new(image), inner);
        } else {
            f.render_widget(
                Paragraph::new(
                    if let Some(error) = self.smooth_error(artwork::COVER_SIZE) {
                        error
                    } else if cover.is_some() {
                        "Artwork unavailable".into()
                    } else {
                        "Loading artwork…".into()
                    },
                )
                .wrap(Wrap { trim: false }),
                inner,
            );
        }
    }
    fn page_request(&mut self) -> Request {
        if self.screen == Screen::Queue {
            if self
                .status
                .as_ref()
                .is_some_and(|s| self.queue_offset >= s.queue_len)
            {
                self.queue_offset = 0;
                self.selected = 0;
            }
            Request::QueuePage {
                offset: self.queue_offset,
                annotated: true,
            }
        } else {
            Request::Browse {
                kind: self.kind.clone(),
                term: self.query.clone(),
                next: self
                    .album_view
                    .as_ref()
                    .filter(|_| self.kind.starts_with("open:albums:"))
                    .map(|album| format!("{}:{}:0", album.provider, album.storefront)),
            }
        }
    }
    fn refresh_diagnostics(&mut self) {
        self.diagnostics = None;
        self.diagnostics_generation = self.diagnostics_generation.wrapping_add(1);
        self.audio_info_scroll = 0;
    }
    fn go(&mut self, screen: Screen) -> Option<Request> {
        if screen == Screen::AudioInfo {
            self.refresh_diagnostics();
        }
        if screen != self.screen && screen != Screen::Lyrics && self.playlist_target.is_none() {
            self.remember_view();
        }
        if screen != Screen::Lyrics {
            self.inspected_track = None;
        }
        self.screen = screen;
        self.dialog = None;
        self.nav = screen.nav_index();
        self.list_view = Default::default();
        self.nav_top = None;
        self.detail_scroll = 0;
        self.empty_scroll = 0;
        self.help_scroll = 0;
        self.dialog_scroll = 0;
        self.queue_request = None;
        self.queue_retry = None;
        self.queue_view_revision = None;
        self.focus = Focus::Content;
        self.song_actions = None;
        self.album_actions = None;
        self.album_view = None;
        self.playlist_view = None;
        self.playlist_top = 0;
        self.playlist_bytes = 0;
        self.playlist_dialog = None;
        if screen != Screen::Playlists {
            self.playlist_target = None;
        }
        self.queue_rows.clear();
        self.selected = usize::from(screen == Screen::Settings);
        self.items.clear();
        self.next = None;
        self.previous = None;
        self.focus = Focus::Content;
        self.query.clear();
        self.browse_state = BrowseState::Idle;
        self.browse_retry = None;
        self.queue_offset = 0;
        self.catalog_offset = 0;
        self.kind = match screen {
            Screen::Library => "library",
            Screen::Playlists => "playlists",
            _ => "search:songs",
        }
        .into();
        self.input = Input::None;
        if screen == Screen::Search {
            self.search_type = 0;
            self.text.clear();
            self.note = self.start_hint();
        }
        matches!(screen, Screen::Library | Screen::Playlists | Screen::Queue)
            .then(|| self.page_request())
    }

    fn command(&mut self) -> Result<Option<Request>> {
        let words: Vec<_> = self.text.split_whitespace().collect();
        let Some(cmd) = words.first() else {
            return Ok(None);
        };
        let arg = words.get(1).copied().unwrap_or("");
        let req = match *cmd {
            "login" => {
                self.dialog_scroll = 0;
                self.token_input = Some(TokenInput::default());
                return Ok(None);
            }
            "logout" => return Ok(self.confirm(Confirmation::Logout)),
            "play" => Request::Play,
            "pause" => Request::Pause,
            "next" => Request::Next,
            "previous" => Request::Previous,
            "mute" => Request::Mute,
            "clear" => ipc::queue_action(self.revision(), ipc::QueueAction::ClearUpcoming),
            "undo" => ipc::queue_action(self.revision(), ipc::QueueAction::Undo),
            "stop" => Request::StopAudio,
            "shutdown" => Request::Shutdown,
            "retry" => Request::RetryOperation,
            "cancel" => Request::CancelOperation(
                self.status
                    .as_ref()
                    .and_then(|s| s.operation.as_ref())
                    .context("No operation")?
                    .id
                    .clone(),
            ),
            "recover-state" => Request::RecoverState,
            "status" => Request::Status,
            "sleep" => {
                anyhow::ensure!(words.len() == 2, "Use sleep 5m or sleep 30s (0 cancels)");
                ipc::SleepUnit::Minutes.parse(arg)?
            }
            "profile" => Request::Profile(match arg {
                "minimal" => PerformanceMode::Minimal,
                "balanced" => PerformanceMode::Balanced,
                "enhanced" => PerformanceMode::Enhanced,
                _ => anyhow::bail!("use :profile minimal|balanced|enhanced"),
            }),
            "theme" => {
                let mut c = self.config.clone();
                c.theme = arg.into();
                Config::parse(&toml::to_string(&c)?)?;
                self.config = c;
                Request::Theme(arg.into())
            }
            "playlists" => return Ok(self.go(Screen::Playlists)),
            "playlist-new" => {
                self.playlist_name(false);
                return Ok(None);
            }
            "playlist-save" => {
                self.playlist_name(true);
                return Ok(None);
            }
            "playlist-status" => {
                self.dialog = Some(Dialog::PlaylistStatus);
                return Ok(None);
            }
            "playlist-retry" => Request::RetryPlaylistWrite,
            "queue" => {
                return Ok(self.go(Screen::Queue));
            }
            "audio" => {
                self.go(Screen::AudioInfo);
                return Ok(None);
            }
            "help" => {
                self.go(Screen::Help);
                return Ok(None);
            }
            "recent" => {
                self.note = format!(
                    "Apple Music playback history is unavailable. {}history shows local searches.",
                    self.command_key()
                );
                return Ok(None);
            }
            "history" => self.open_history(),
            _ => anyhow::bail!(
                "Unknown command. {}help lists available commands",
                self.command_key()
            ),
        };
        Ok(Some(req))
    }
    fn accept(&mut self, r: &Request, value: serde_json::Value) -> Result<()> {
        if let Request::Equalizer(settings) = r
            && self.eq_pending.as_ref() != Some(settings)
            && self.config.equalizer != *settings
        {
            return Ok(());
        }
        match r {
            Request::Browse { kind, term, next } => {
                if kind != &self.kind || term != &self.query {
                    return Ok(());
                }
                let append = self.playlist_tracks() && next.is_some();
                if append && next != &self.next {
                    return Ok(());
                }
                let p: Page = serde_json::from_value(value)?;
                if crate::catalog::playlist::private_kind(kind) {
                    anyhow::ensure!(
                        p.account_generation.is_some()
                            && p.account_generation == self.account_generation,
                        "Account credentials changed; reopen the library"
                    );
                }
                if let Some(playlist) = &self.playlist_view
                    && p.storefront
                        .as_deref()
                        .is_some_and(|region| !region.eq_ignore_ascii_case(&playlist.storefront))
                {
                    anyhow::bail!("Account region changed; reopen the playlist list");
                }
                if self.playlist_tracks() {
                    let bytes = if append { self.playlist_bytes } else { 0 };
                    let bytes = bytes + serde_json::to_vec(&p.items)?.len();
                    let count = if append { self.items.len() } else { 0 } + p.items.len();
                    if bytes > crate::catalog::album::MAX_ALBUM_BYTES
                        || count > crate::queue::MAX_QUEUE
                    {
                        self.next = None;
                        self.browse_retry = None;
                        self.list_view.stop_append();
                        self.browse_state = BrowseState::Limited;
                        self.note = format!(
                            "Playlist viewing limit reached · {} tracks loaded",
                            self.items.len()
                        );
                        return Ok(());
                    }
                    self.trim_playlist_history(bytes);
                    self.playlist_bytes = bytes;
                }
                self.catalog_offset = next
                    .as_deref()
                    .and_then(|n| n.rsplit(':').next()?.parse().ok())
                    .unwrap_or(0);
                self.browse_state = if p.truncated {
                    BrowseState::Limited
                } else {
                    BrowseState::Ready
                };
                self.browse_retry = None;
                self.catalog_context = p.context.unwrap_or_else(|| "Apple/iTunes catalog".into());
                if append {
                    let old_len = self.items.len();
                    self.items.extend(p.items);
                    if self.finish_playlist_append(old_len) {
                        self.close_menu_after_scroll(r);
                    }
                } else {
                    self.song_actions = None;
                    self.empty_scroll = 0;
                    self.detail_scroll = 0;
                    self.items = p.items;
                    if self.playlist_tracks() {
                        self.selected = 0;
                        self.playlist_top = 0;
                        self.list_view = Default::default();
                    }
                }
                let cursor = next.clone();
                self.next = p.next;
                self.previous = p.previous;
                self.note = if p.truncated {
                    format!(
                        "Catalog result limit reached · {} results",
                        self.items.len()
                    )
                } else if self.viewport.width < 90 {
                    format!("{} results · {}", self.items.len(), self.catalog_context)
                } else {
                    format!(
                        "{} results · {} · {} actions/open · {} more",
                        self.items.len(),
                        self.catalog_context,
                        self.binding("select"),
                        self.binding("page")
                    )
                };
                if !append {
                    self.rows_revision = self.rows_revision.wrapping_add(1);
                    let next = self.next.clone();
                    self.finish_page(cursor, next.as_deref());
                }
            }
            Request::QueuePage { offset, .. } => {
                if self.screen != Screen::Queue
                    || *offset != self.queue_request.unwrap_or(self.queue_offset)
                {
                    return Ok(());
                }
                let revision = value["revision"].as_u64();
                if revision.is_some()
                    && self
                        .status
                        .as_ref()
                        .is_some_and(|status| Some(status.queue_revision) != revision)
                {
                    return Ok(());
                }
                if *offset != self.queue_offset || self.queue_view_revision != revision {
                    self.close_queue_actions();
                }
                let rows: Vec<crate::queue::QueueEntry> =
                    serde_json::from_value(value["items"].clone())?;
                let upcoming = match value.get("upcoming_ranks") {
                    Some(ranks) => ranks
                        .as_object()
                        .map(|ranks| {
                            ranks
                                .iter()
                                .filter_map(|(entry_id, rank)| {
                                    let entry_id = entry_id.parse::<u64>().ok()?;
                                    let rank = rank.as_u64()? as usize;
                                    Some((entry_id, rank))
                                })
                                .collect::<std::collections::HashMap<u64, usize>>()
                        })
                        .unwrap_or_default(),
                    None => value
                        .get("upcoming")
                        .map(|v| serde_json::from_value::<Vec<u64>>(v.clone()))
                        .transpose()?
                        .unwrap_or_default()
                        .into_iter()
                        .enumerate()
                        .map(|(position, entry_id)| (entry_id, position + 1))
                        .collect(),
                };
                let scrolling = self.list_view.scrolling();
                self.queue_view_revision = revision;
                self.queue_request = None;
                self.queue_retry = None;
                self.queue_offset = *offset;
                self.items = rows.iter().map(|entry| entry.track.clone()).collect();
                self.queue_rows = rows;
                self.queue_upcoming = upcoming;
                self.rows_revision = self.rows_revision.wrapping_add(1);
                self.finish_page(None, None);
                if scrolling {
                    self.close_menu_after_scroll(r);
                }
            }
            Request::History | Request::DeleteHistory(_) => self.accept_history(value)?,
            Request::ClearHistory => self.note = "Search history cleared".into(),
            Request::PlaylistWrite { .. } | Request::RetryPlaylistWrite => {
                // Subscription owns write progress. A delayed acknowledgement can be
                // older than a completed/uncertain event on the other socket.
                if self
                    .status
                    .as_ref()
                    .and_then(|s| s.playlist_write.as_ref())
                    .is_none_or(|w| w.phase == "preparing")
                {
                    self.note = "Account write accepted; waiting for service status".into();
                }
            }
            _ => {
                match r {
                    Request::Theme(theme) => self.config.theme = theme.clone(),
                    Request::Profile(mode) => self.config.performance = *mode,
                    Request::Artwork(enabled) => self.config.artwork = *enabled,
                    Request::ArtworkStyle(style) => self.config.artwork_style = *style,
                    Request::Lyrics(enabled) => self.config.lyrics = *enabled,
                    Request::SaveHistory(enabled) => self.config.save_history = *enabled,
                    Request::CatalogCountry(country) => {
                        self.config.catalog_country = country.clone()
                    }
                    Request::Equalizer(settings) => {
                        self.eq_confirmed = settings.clone();
                        if self.eq_pending.as_ref() == Some(settings) {
                            self.eq_pending = None;
                            self.config.equalizer = settings.clone();
                        }
                    }
                    _ => {}
                }
                if let Ok(s) = serde_json::from_value::<Status>(value) {
                    self.note = s.message.clone();
                    let superseded = self.status.as_ref().is_some_and(|old| {
                        old.pid == s.pid && old.queue_revision > s.queue_revision
                    });
                    if !superseded {
                        self.update_queue_view(&s);
                        self.status = Some(s);
                    }
                }
            }
        }
        Ok(())
    }
    pub fn render(&self, f: &mut Frame) {
        self.render_base(f);
        if !navigation::usable(f.area().as_size()) {
            return;
        }
        self.render_song_menu(f, palette(&self.config));
        self.render_album_menu(f, palette(&self.config));
        self.render_playlist_dialog(f, palette(&self.config));
        self.render_token_prompt(f, palette(&self.config));
        self.render_dialog(f, palette(&self.config));
    }

    fn token_area(area: Rect) -> Rect {
        scroll::centered(area, 70, 11)
    }

    fn token_block() -> Block<'static> {
        Block::bordered()
            .title(" LOGIN ")
            .padding(Padding::horizontal(1))
    }

    fn token_paragraph(input: &TokenInput) -> Paragraph<'static> {
        let feedback = input.feedback(32);
        scroll::paragraph(format!(
            "Paste token (hidden)\nMusic User Token\nEnter save · Esc cancel · Ctrl-U clear\n\nStorage is local; account acceptance is not verified.\n\n{feedback}"
        ))
    }

    fn render_token_prompt(&self, f: &mut Frame, p: Palette) {
        let Some(input) = &self.token_input else {
            return;
        };
        let area = Self::token_area(f.area());
        let block = Self::token_block().style(Style::default().fg(p.fg).bg(p.bg));
        let body = block.inner(area);
        f.render_widget(Clear, area);
        f.render_widget(block, area);
        let widget = Self::token_paragraph(input).style(Style::default().fg(p.fg).bg(p.bg));
        scroll::render_text(f, widget, body, self.dialog_scroll, p);
    }
    fn render_base(&self, f: &mut Frame) {
        let area = f.area();
        let p = palette(&self.config);
        f.render_widget(Block::new().style(Style::default().bg(p.bg).fg(p.fg)), area);
        if !navigation::usable(area.as_size()) {
            f.render_widget(
                Paragraph::new("Rustune\nEnlarge terminal\nCtrl-C exits"),
                area,
            );
            return;
        }
        let navigation::ShellAreas {
            top,
            nav,
            main,
            detail,
            player,
            status,
        } = navigation::layout(Size::new(area.width, area.height), self.screen);
        let mode = self
            .status
            .as_ref()
            .map_or(self.config.performance, |s| s.profile);
        let title = Line::from(vec![
            Span::styled(" RUSTUNE ", Style::default().fg(p.accent).bold()),
            Span::styled(
                format!("/ {}", self.screen.label()),
                Style::default().fg(p.fg),
            ),
            Span::styled(
                format!("    {mode:?}{}", if self.busy { " · working…" } else { "" }),
                Style::default().fg(p.muted),
            ),
        ]);
        f.render_widget(
            Paragraph::new(title).block(
                Block::new()
                    .borders(Borders::BOTTOM)
                    .border_style(Style::default().fg(p.fg)),
            ),
            top,
        );
        if let Some(nav) = nav {
            let body = navigation::nav_block().inner(nav);
            let range = self.nav_range(body);
            let start = range.start;
            let rows: Vec<_> = range
                .map(|i| {
                    let s = SCREENS[i];
                    ListItem::new(format!(
                        " {} {}",
                        if self.focus == Focus::Navigation && self.nav == i {
                            ">"
                        } else if self.screen.nav_index() == i {
                            "•"
                        } else {
                            " "
                        },
                        s
                    ))
                    .style(
                        if ((self.focus == Focus::Navigation) && self.nav == i)
                            || self.screen.nav_index() == i
                        {
                            Style::default().fg(p.accent).bg(p.panel)
                        } else {
                            Style::default().fg(p.muted)
                        },
                    )
                })
                .collect();
            f.render_widget(
                navigation::nav_block().border_style(Style::default().fg(p.fg)),
                nav,
            );
            f.render_widget(List::new(rows), body);
            scroll::indicator(
                f,
                body,
                start,
                SCREENS.len().saturating_sub(body.height as usize),
                p,
            );
        }
        let content = main;
        if self.focus == Focus::Navigation && nav.is_none() {
            f.render_widget(
                Paragraph::new(format!(
                    "Navigation: {}\n ↑/↓ choose · Enter/→ open · ←/Esc menu",
                    SCREENS[self.nav]
                ))
                .style(Style::default().fg(p.accent))
                .wrap(Wrap { trim: false }),
                content,
            );
        } else {
            self.content(f, content, p);
        }
        if let Some(detail) = detail {
            let text = self.detail_area(detail, area.height);
            if text.y > detail.y {
                self.render_cover(f, Rect::new(detail.x + 2, detail.y + 1, 26, 14), p);
            }
            let block = Self::detail_block().border_style(Style::default().fg(p.fg));
            let body = block.inner(text);
            f.render_widget(block, text);
            scroll::render_text(
                f,
                self.detail_paragraph().style(Style::default().fg(p.muted)),
                body,
                self.detail_scroll,
                p,
            );
        }
        let [trackbar, progress] =
            Layout::vertical([Constraint::Length(2), Constraint::Length(1)]).areas(player);
        let s = self.status.as_ref();
        let play = s.map(|s| &s.playback);
        let track = play.and_then(|s| s.track.as_ref());
        let label = track.map_or_else(
            || format!("Nothing playing  ·  {} Search", self.binding("search")),
            |t| {
                format!(
                    "{}  {} — {}",
                    if play.is_some_and(|s| s.playing) {
                        "▶"
                    } else {
                        "Ⅱ"
                    },
                    t.title,
                    t.artist
                )
            },
        );
        let volume = play.map_or(self.config.volume, |s| s.volume);
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(format!(" {label}"), Style::default().fg(p.fg)),
                Span::styled(
                    format!("   vol {:.0}%", volume * 100.0),
                    Style::default().fg(p.accent),
                ),
            ]))
            .block(
                Block::new()
                    .borders(Borders::TOP)
                    .border_style(Style::default().fg(p.fg)),
            ),
            trackbar,
        );
        let (position, duration) = play.map_or((0.0, 0.0), |s| (s.position, s.duration));
        let ratio = if duration > 0.0 {
            (position / duration).clamp(0.0, 1.0)
        } else {
            0.0
        };
        f.render_widget(
            Gauge::default()
                .ratio(ratio)
                .label(format!("{} / {}", time(position), time(duration)))
                .gauge_style(Style::default().fg(p.accent).bg(p.panel)),
            progress,
        );
        let text = if self.input != Input::None {
            format!(
                "{}{}{}",
                if self.input == Input::Command {
                    self.command_key()
                } else {
                    "/ "
                },
                self.text,
                if self.input == Input::Search {
                    "  [Tab type · Enter search · Esc cancel]"
                } else {
                    "  [Enter run · Esc cancel]"
                }
            )
        } else {
            let message = self.status_message();
            if message.is_empty() {
                format!(
                    " {} Help · {}history Recent searches",
                    self.binding("help"),
                    self.command_key()
                )
            } else {
                format!(" {message}")
            }
        };
        f.render_widget(
            Paragraph::new(text).style(Style::default().fg(p.accent).bg(p.panel)),
            status,
        );
    }
    fn detail_block() -> Block<'static> {
        Block::new()
            .borders(Borders::LEFT)
            .padding(Padding::new(2, 1, 1, 0))
    }

    fn detail_area(&self, area: Rect, terminal_height: u16) -> Rect {
        if self.config.artwork
            && self.config.performance != PerformanceMode::Minimal
            && terminal_height >= 28
            && self
                .displayed_track()
                .and_then(|t| t.artwork.as_ref())
                .is_some()
            && area.height > 15
        {
            Rect::new(area.x, area.y + 15, area.width, area.height - 15)
        } else {
            area
        }
    }

    fn detail_paragraph(&self) -> Paragraph<'static> {
        let s = self.status.as_ref();
        let timer = match s.and_then(|status| status.sleep_remaining) {
            Some(left) => format!(
                "Sleep in {} · {}sleep 0 cancels",
                time(left as f64),
                self.command_key()
            ),
            None => format!("{}sleep 5m or 30s (0 cancels)", self.command_key()),
        };
        let mut info = format!(
            "SESSION\n\n{}\n\nQueue: {} tracks\nRepeat: {:?}\nShuffle: {}\n\n{}\n\n{}login Save token\n{}profile Change resources\n{timer}\n\n{} Switch focus\n{} Help",
            if s.is_some_and(|s| s.playback.authorized) {
                "Apple Music authorized"
            } else {
                "Account acceptance unverified"
            },
            s.map_or(0, |s| s.queue_len),
            s.map_or(crate::model::Repeat::Off, |s| s.repeat),
            s.is_some_and(|s| s.shuffle),
            if s.is_some_and(|s| s.playback.authorized) {
                "Token accepted for native playback"
            } else if self.token_stored {
                "Token saved locally · account unverified"
            } else {
                "Music User Token missing"
            },
            self.command_key(),
            self.command_key(),
            self.binding("focus"),
            self.binding("help")
        );
        if matches!(self.screen, Screen::Search) {
            let item = self.displayed_track();
            info = format!(
                "APPLE MUSIC\n\n{}\n{}\n{}\n{}\n\n{}\n\n{} Actions / open\n{} Back\n{} / {} Pages\n\nStore link:\n{}\n\nChoose Play for native audio",
                item.map_or("", |t| &t.title),
                item.map_or("", |t| &t.artist),
                item.map_or("", |t| &t.album),
                item.filter(|t| t.duration_ms > 0)
                    .map(|t| time(t.duration_ms as f64 / 1000.))
                    .unwrap_or_default(),
                self.catalog_context,
                self.binding("select"),
                self.binding("back"),
                self.binding("page_back"),
                self.binding("page"),
                item.and_then(|t| t.url.as_deref())
                    .unwrap_or("Select a result")
            );
        }
        scroll::paragraph(info)
    }

    fn catalog_header_height(&self) -> u16 {
        if matches!(self.screen, Screen::Playlists | Screen::Queue)
            && self
                .status
                .as_ref()
                .is_some_and(|s| s.playlist_write.is_some())
        {
            3
        } else {
            2
        }
    }
    fn content(&self, f: &mut Frame, a: Rect, p: Palette) {
        if self.screen == Screen::Equalizer {
            self.render_equalizer(f, a, p);
            return;
        }
        if self.screen == Screen::Settings {
            self.render_settings(f, a, p);
            return;
        }
        if self.screen == Screen::AudioInfo {
            audio_info::render(self, f, a, p);
            return;
        }
        if self.screen == Screen::Lyrics {
            let [header, text] = player::standalone_lyrics_areas(a);
            let title = self.displayed_track().map_or_else(
                || "LYRICS".into(),
                |t| {
                    format!(
                        "LYRICS · {} — {}{}",
                        t.title,
                        t.artist,
                        if self.lyrics_preview() {
                            " · PREVIEW"
                        } else {
                            ""
                        }
                    )
                },
            );
            f.render_widget(Paragraph::new(title).wrap(Wrap { trim: false }), header);
            player::render_lyrics(self, f, text, p);
            return;
        }
        if self.screen == Screen::NowPlaying {
            player::render(self, f, a, p);
            return;
        }
        if self.catalog_screen() {
            let title = if self.screen == Screen::Queue {
                format!(
                    "QUEUE · shuffle {} · repeat {:?} · next #{}\n{} actions · {}/{} pages · {}clear upcoming · u Undo · {}stop",
                    if self.status.as_ref().is_some_and(|s| s.shuffle) {
                        "on"
                    } else {
                        "off"
                    },
                    self.status
                        .as_ref()
                        .map_or(crate::model::Repeat::Off, |s| s.repeat),
                    self.status
                        .as_ref()
                        .and_then(|s| s.next_entry_id)
                        .map_or("—".into(), |id| id.to_string()),
                    self.binding("select"),
                    self.binding("page_back"),
                    self.binding("page"),
                    self.command_key(),
                    self.command_key()
                )
            } else {
                self.catalog_heading()
            };
            let write = self
                .status
                .as_ref()
                .and_then(|s| s.playlist_write.as_ref())
                .filter(|_| matches!(self.screen, Screen::Playlists | Screen::Queue));
            let title = if let Some(write) = write {
                format!(
                    "{title}\nAccount write {} · {}playlist-status · {}",
                    write.phase,
                    self.command_key(),
                    write.message
                )
            } else {
                title
            };
            let [header, list] = self.catalog_areas(a);
            let height = usize::from(list.height);
            let range = self.list_range(height);
            let first = range.start;
            let maximum = self.items.len().saturating_sub(range.len());
            let selected = self.selection_on_page() && range.contains(&self.selected);
            let title = if self.items.is_empty() {
                title
            } else if !selected {
                format!("Selected #{} offscreen · {title}", self.selected_number())
            } else if maximum > 0 || self.row_offset() > 0 || self.next.is_some() {
                format!(
                    "{}–{} · {title}",
                    self.row_offset() + first + 1,
                    self.row_offset() + range.end
                )
            } else {
                title
            };
            f.render_widget(
                Paragraph::new(title).style(Style::default().fg(p.accent).bold()),
                header,
            );
            if self.items.is_empty() {
                scroll::render_text(
                    f,
                    self.empty_paragraph().style(Style::default().fg(p.muted)),
                    list,
                    self.empty_scroll,
                    p,
                );
                return;
            }
            let rows = range
                .map(|i| {
                    let active = selected && i == self.selected;
                    let label =
                        self.catalog_row(i, active, usize::from(list.width.saturating_sub(1)));
                    ListItem::new(label).style(if active {
                        Style::default().bg(p.panel).fg(p.accent).bold()
                    } else {
                        Style::default().fg(p.fg)
                    })
                })
                .collect::<Vec<_>>();
            f.render_widget(List::new(rows), list);
            scroll::indicator(f, list, first, maximum, p);
            return;
        }
        scroll::render_text(
            f,
            self.help_paragraph().style(Style::default().fg(p.fg)),
            a,
            self.help_scroll,
            p,
        );
    }

    fn scroll_help(&mut self, area: Rect, direction: Direction) {
        self.help_scroll =
            scroll::text_offset(self.help_paragraph(), area, self.help_scroll, direction);
    }

    fn empty_paragraph(&self) -> Paragraph<'static> {
        let login = self.binding("login");
        let private = crate::catalog::playlist::private_kind(&self.kind);
        if private
            && !self.token_stored
            && self.account_generation.is_none()
            && self.browse_state != BrowseState::Ready
        {
            return scroll::paragraph(format!(
                "No Music User Token saved. {login} Log in to open this view."
            ));
        }
        let text = match (self.screen, self.browse_state) {
            (_, BrowseState::Rejected) => {
                return scroll::paragraph(format!(
                    "Apple rejected access. {login} Update your Music User Token."
                ));
            }
            (_, BrowseState::Failed) if private => {
                "Could not reach your library. Check your connection. R retries."
            }
            (Screen::Queue, _) if self.queue_request.is_some() => "Loading queue…",
            (Screen::Queue, _) if self.queue_retry.is_some() => {
                "Could not load the queue. R retries."
            }
            (_, BrowseState::Failed) => {
                "Could not load results. R retries; previous results are preserved."
            }
            (_, BrowseState::Loading) => "Loading results…",
            (Screen::Queue, _) => "Queue is empty. Search or open your library to add songs.",
            (Screen::Library, BrowseState::Ready) => "No songs in your Apple Music library.",
            (Screen::Playlists, BrowseState::Ready) if self.playlist_tracks() => {
                "This playlist has no tracks."
            }
            (Screen::Playlists, BrowseState::Ready) => {
                "No playlists available in your Apple Music library."
            }
            (_, BrowseState::Ready) => {
                return scroll::paragraph(format!(
                    "No results for this query. {} edits your search.",
                    self.binding("search")
                ));
            }
            (Screen::Library | Screen::Playlists, _) => {
                return scroll::paragraph(format!(
                    "Music User Token saved locally. R checks access with Apple. {login} Edit token."
                ));
            }
            _ => {
                return scroll::paragraph(format!(
                    "{}\n\nTab/F2 changes songs, albums, artists or My library.",
                    self.start_hint()
                ));
            }
        };
        scroll::paragraph(text)
    }
}
fn time(s: f64) -> String {
    let n = s.max(0.0) as u64;
    format!("{}:{:02}", n / 60, n % 60)
}
pub fn render_smoke(f: &mut Frame) {
    App::new(Config::default()).render(f);
}

pub async fn run(config: Config, paths: Paths) -> Result<()> {
    anyhow::ensure!(
        std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        "TUI requires a terminal; use rustune --help for CLI commands"
    );
    let mut app = App::new(config.clone());
    app.token_stored = auth::has_user_token(&paths);
    let initial_status: Status =
        serde_json::from_value(ipc::request(&paths, &Request::Status).await?)?;
    app.account_generation = initial_status.account_generation;
    app.status = Some(initial_status);
    let (jobs, work) = mpsc::channel::<Request>(8);
    let (done, mut responses) = mpsc::channel(8);
    let worker_paths = paths.clone();
    let auth_paths = paths.clone();
    let (auth_jobs, mut auth_work) = mpsc::channel::<LocalAuth>(1);
    let (auth_done, mut auth_results) = mpsc::channel(1);
    let auth_worker = tokio::spawn(async move {
        while let Some(job) = auth_work.recv().await {
            let paths = auth_paths.clone();
            let result = tokio::task::spawn_blocking(move || {
                auth::apply(&paths, job)?;
                Ok::<_, anyhow::Error>(auth::has_user_token(&paths))
            })
            .await;
            let state = result.ok().and_then(Result::ok);
            if auth_done.send(state).await.is_err() {
                break;
            }
        }
    });
    let worker = tokio::spawn(runtime::requests(worker_paths, work, done));
    let (updates, mut status) = mpsc::channel::<Result<Status>>(1);
    let subscription = tokio::spawn(runtime::subscribe(paths.clone(), updates));
    let mut diagnostic_check = tokio::task::JoinSet::new();
    // Fullscreen pixels need their RGB foreground/background pairs, including
    // with the monochrome UI theme. Inherited NO_COLOR otherwise turns covers
    // into unrecognizable block glyphs. This only affects the TUI process.
    crossterm::style::force_color_output(true);
    let mut terminal = ratatui::init();
    let (graphics, initial_input) = graphics::Graphics::detect();
    app.graphics = graphics;
    let (artwork_jobs, mut covers, artwork_worker) = artwork::worker();
    let mut last_artwork = None;
    let (lyrics_jobs, mut lyric_results, lyrics_worker) = lyrics::worker();
    let mut last_lyrics = None;
    let result=async {
        if config.mouse { execute!(stdout(), EnableMouseCapture)?; }
        execute!(stdout(), crossterm::event::EnableBracketedPaste)?;
        let mut events=Events::with_initial(&initial_input)?;
        drop(initial_input);
        let mut resize=tokio::signal::unix::signal(tokio::signal::unix::SignalKind::window_change())?;
        let mut terminate=tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        let mut hangup=tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup())?;
        let mut dirty = true;
        let mut drawn_click_layout = None;
        let mut next_frame = tokio::time::Instant::now();
        loop {
            app.viewport=terminal.size()?;
            if app.screen == Screen::AudioInfo && app.diagnostics.is_none() && diagnostic_check.is_empty() {
                let paths = paths.clone();
                let generation = app.diagnostics_generation;
                diagnostic_check.spawn(async move { (generation, diagnostics::inspect(&paths).await) });
            }
            if let Some(job)=app.auth_job.take() && auth_jobs.try_send(job).is_err(){app.note="Token storage is busy; try login again.".into();}
            let publication = app.private_view_guard(&paths);
            let request=app.artwork_request(terminal.size()?);
            if request!=last_artwork {
                last_artwork=request.clone();
                app.graphics.clear();
                app.cover=None;
                let _=artwork_jobs.send(request);
            }
            let request=app.lyrics_request();if request!=last_lyrics {last_lyrics=request.clone();app.lyrics_result=None;app.lyric_layout.clear();if !app.restore_lyrics_scroll { app.lyrics_scroll=None; } app.restore_lyrics_scroll=false;let _=lyrics_jobs.send(request);}
            if dirty && tokio::time::Instant::now() >= next_frame {
                terminal.draw(|f| {
                    app.viewport = f.area().as_size();
                    app.render(f);
                    drawn_click_layout = Some(app.click_layout());
                })?;
                dirty = false;
                next_frame = tokio::time::Instant::now() + std::time::Duration::from_millis(16);
            }
            drop(publication);
            tokio::select! {
                _=tokio::time::sleep_until(next_frame), if dirty => {},
                _=terminate.recv()=>break,
                _=hangup.recv()=>break,
                _=resize.recv()=>{dirty=true;},
                Some(result)=lyric_results.recv()=>{dirty=true;if Some(&result.request)==last_lyrics.as_ref(){app.accept_lyrics(result);}},
                Some(result) = auth_results.recv() => {
                    dirty = true;
                    match result {
                        Some(saved) => {
                            app.token_stored = saved;
                            let generation = auth::token_stamp(&paths).map(auth::TokenStamp::generation);
                            if app.account_generation != generation {
                                app.invalidate_private_views();
                            }
                            app.refresh_diagnostics();
                            app.note = if saved { auth::SAVED_MESSAGE.into() } else {
                                "Local token removed; Apple account authorization unchanged.".into()
                            };
                        }
                        None => app.note = "Could not update the private token file; check config-directory permissions.".into(),
                    }
                }
                Some(result) = diagnostic_check.join_next(), if !diagnostic_check.is_empty() => {
                    if let Ok((generation, report)) = result && generation == app.diagnostics_generation {
                        app.diagnostics = Some(report);
                        dirty = true;
                    }
                }
                Some(cover)=covers.recv()=>{dirty=true;if Some(&cover.request)==last_artwork.as_ref(){app.accept_artwork(cover);}}
                event=events.next()=>{
                    app.viewport = terminal.size()?;
                    let Some(event)=event else{break;};let event=event?;let mut request=None;
                    if matches!(&event, Event::Mouse(m) if !app.config.mouse || !matches!(m.kind, MouseEventKind::ScrollUp | MouseEventKind::ScrollDown | MouseEventKind::Down(MouseButton::Left))) {
                        continue;
                    }
                    dirty=true;
                    let _publication = app.private_view_guard(&paths);
                    match event {
                        Event::Paste(text)=>{if let Some(Dialog::Country(code))=&mut app.dialog {
                        if crate::config::valid_country(text.trim()){*code=text.trim().to_ascii_uppercase();}
                    }else if let Some(input)=app.token_input.as_mut(){input.append(&text);app.dialog_scroll=usize::MAX;}else if app.playlist_dialog.is_some(){app.playlist_paste(&text);}else if app.input!=Input::None && app.text.len()+text.len()<=512 {app.text.extend(text.chars().filter(|c|!c.is_control()));}},
                        Event::Overflow=>{if let Some(input)=app.token_input.as_mut(){input.reject_paste();}app.note="Paste exceeds 16 KiB or is invalid. Ctrl-U clears token input.".into();},
                        Event::Key(k) if k.is_press()=>match app.key(k){Ok((quit,r))=>{if quit{break;}request=r;},Err(e)=>{app.note=e.to_string();app.input=Input::None;}},
                        Event::Mouse(m) if !matches!(m.kind, MouseEventKind::Down(_)) || drawn_click_layout.as_ref() == Some(&app.click_layout()) => {
                            let (quit,r) = app.mouse(m);
                            if quit { break; }
                            request = r;
                        },
                        _=>{}
                    }
                    if let Some(r) = request { app.dispatch(&jobs, r); }

                }
                Some((r,result))=responses.recv()=>{
                    dirty=true;
                    app.busy=false;
                    if let Request::Browse { kind, term, next } = &r
                        && (!matches!(app.screen, Screen::Search | Screen::Library | Screen::Playlists)
                            || kind != &app.kind || term != &app.query
                            || !matches!(&app.browse_retry, Some(Request::Browse {next: pending, ..}) if pending == next))
                    { continue; }
                    if let Request::QueuePage {offset,..}=&r && (app.screen!=Screen::Queue || *offset!=app.queue_request.unwrap_or(app.queue_offset)) {continue;}
                    let _publication = if result.is_ok()
                        && matches!(&r, Request::Browse { kind, .. } if crate::catalog::playlist::private_kind(kind))
                    {
                        let Ok(lock) = auth::token_publication(&paths) else {
                            app.request_failed(&r);
                            app.note = "Account credentials are changing; R retry".into();
                            continue;
                        };
                        let current = auth::token_stamp(&paths).map(auth::TokenStamp::generation);
                        if app.account_generation != current {
                            app.invalidate_private_views();
                            continue;
                        }
                        Some(lock)
                    } else {
                        None
                    };
                    match result {Ok(v)=>{
                    if let Err(e)=app.accept(&r,v) {
                        app.request_failed(&r);
                        app.note=e.to_string();
                    } else if matches!(r, Request::Browse { .. }) && let Some(prefetch) = app.playlist_page(false) {
                        app.dispatch(&jobs, prefetch);
                    }
                    if app.screen==Screen::Queue && app.queue_request.is_none() && app.queue_retry.is_none() && !matches!(r,Request::QueuePage{..}){
                        let request = app.page_request();
                        app.dispatch(&jobs, request);
                    }},Err(e)=>{
                        app.request_failed(&r);
                        if matches!(&r, Request::Browse {kind,..} if crate::catalog::playlist::private_kind(kind)) &&
                            e.to_string().contains(crate::catalog::ACCESS_REJECTED) {
                            app.browse_state=BrowseState::Rejected;
                            app.note=format!("Apple rejected access · {} Update token",app.binding("login"));
                            continue;
                        }
                        app.note = if matches!(&r, Request::Browse {kind,..} if crate::catalog::playlist::private_kind(kind)) &&
                            !app.token_stored && app.account_generation.is_none(){
                            format!("{} Log in to use Apple Music library features",app.binding("login"))
                        } else if matches!(r, Request::Browse { .. } | Request::QueuePage { .. }) {
                            format!("{e} · R retry")
                        } else {
                            e.to_string()
                        };
                    }}

                }
                Some(update) = status.recv() => match update {
                    Ok(s) => {
                        dirty |= !app.connected || app.account_generation != s.account_generation || runtime::redraw_needed(app.status.as_ref(), &s, app.screen == Screen::Equalizer);
                        let reconnect = !app.connected;
                        if reconnect {
                            app.refresh_diagnostics();
                        }
                        let refresh = app.on_status(s);
                        let refresh = if reconnect && matches!(app.screen,Screen::Queue | Screen::Library | Screen::Playlists | Screen::Search) && (app.screen != Screen::Search || !app.query.is_empty()) {
                            Some(app.page_request())
                        } else { refresh };
                        if let Some(r) = refresh { app.dispatch(&jobs, r); }
                    },
                    Err(_) => {
                        if app.connected {
                            dirty = true;
                            app.refresh_diagnostics();
                        }
                        app.connected = false;
                        app.close_queue_actions();
                        app.note = "Service disconnected; reconnecting…".into();
                    },
                }
            }
        }Ok::<(),anyhow::Error>(())
    }.await;
    worker.abort();
    subscription.abort();
    artwork_worker.abort();
    lyrics_worker.abort();
    auth_worker.abort();
    let _ = execute!(stdout(), crossterm::event::DisableBracketedPaste);
    let _ = execute!(stdout(), DisableMouseCapture);
    app.graphics.clear();
    ratatui::restore();
    result
}

#[test]
fn sleep_command_uses_minutes_unless_qualified() {
    let mut app = App::new(Config::default());
    for (input, expected) in [("5", 300), ("5m", 300), ("30s", 30), ("0", 0), ("0s", 0)] {
        app.text = format!("sleep {input}");
        assert!(matches!(app.command(), Ok(Some(Request::Sleep(n))) if n == expected));
    }
    for input in ["sleep", "sleep 5 m", "sleep 1441", "sleep 5m 10s"] {
        app.text = input.into();
        assert!(app.command().is_err(), "{input}");
    }
}

#[cfg(test)]
mod login_tests;
