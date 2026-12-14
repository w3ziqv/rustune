//! Destinations and keyboard focus are independent of menu ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Search,
    Library,
    Playlists,
    Queue,
    NowPlaying,
    Lyrics,
    Settings,
    Equalizer,
    AudioInfo,
    Help,
}
impl Screen {
    pub const MAIN: [Self; 7] = [
        Self::Search,
        Self::Library,
        Self::Playlists,
        Self::Queue,
        Self::NowPlaying,
        Self::Lyrics,
        Self::Settings,
    ];
    pub fn nav_index(self) -> usize {
        Self::MAIN.iter().position(|s| *s == self).unwrap_or(6)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Search => "Search",
            Self::Library => "Library",
            Self::Playlists => "Playlists",
            Self::Queue => "Queue",
            Self::NowPlaying => "Now Playing",
            Self::Lyrics => "Lyrics",
            Self::Settings => "Settings",
            Self::Equalizer => "Settings / Equalizer",
            Self::AudioInfo => "Settings / Audio information",
            Self::Help => "Help",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Focus {
    #[default]
    Content,
    Navigation,
    Player(usize),
}

use ratatui::{
    layout::{Rect, Size},
    widgets::{Block, Borders, Padding},
};

pub(super) fn usable(size: Size) -> bool {
    size.width >= 20 && size.height >= 5
}

pub(super) fn nav_block() -> Block<'static> {
    Block::new()
        .borders(Borders::RIGHT)
        .padding(Padding::top(1))
}
pub(super) struct ShellAreas {
    pub top: Rect,
    pub nav: Option<Rect>,
    pub main: Rect,
    pub detail: Option<Rect>,
    pub player: Rect,
    pub status: Rect,
}
pub(super) fn layout(size: Size, screen: Screen) -> ShellAreas {
    // No constraint solver or layout cache is needed for fixed cell budgets.
    let top = Rect::new(0, 0, size.width, 2.min(size.height));
    let status = Rect::new(
        0,
        size.height.saturating_sub(1),
        size.width,
        u16::from(size.height > 2),
    );
    let rows = if screen == Screen::NowPlaying || size.height < 10 {
        0
    } else {
        3
    };
    let player = Rect::new(0, status.y.saturating_sub(rows), size.width, rows);
    let mut main = Rect::new(
        0,
        top.bottom(),
        size.width,
        player.y.saturating_sub(top.bottom()),
    );
    let mut left = |width| {
        let column = Rect::new(0, main.y, width, main.height);
        main.x = width;
        main.width -= width;
        column
    };
    let nav = (100..130).contains(&size.width).then(|| left(18));
    let detail = (size.width >= 130
        && size.height >= 28
        && matches!(
            screen,
            Screen::Search | Screen::Library | Screen::Playlists | Screen::Queue
        ))
    .then(|| left((size.width / 3).clamp(42, 54)));
    ShellAreas {
        top,
        nav,
        main: main.inner(ratatui::layout::Margin::new(2, u16::from(main.height > 3))),
        detail,
        player,
        status,
    }
}

impl ShellAreas {
    pub fn tabs(&self) -> bool {
        self.top.width >= 130
    }
    pub fn has_navigation(&self) -> bool {
        self.nav.is_some() || self.tabs()
    }
    pub fn tab(&self, index: usize) -> Rect {
        // Leave the last 21 columns free for the update button.
        let width = (self.top.width - 35) / 7;
        Rect::new(14 + index as u16 * width, self.top.y, width, 1)
    }
}
