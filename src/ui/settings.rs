//! Settings use a shared row model for drawing, navigation and hit testing.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Setting {
    Section(&'static str),
    Login,
    History,
    SaveHistory,
    ClearHistory,
    Country,
    Logout,
    Shuffle,
    Repeat,
    Equalizer,
    Lyrics,
    Theme,
    Profile,
    Artwork,
    CoverStyle,
    Audio,
    Help,
    Quit,
}

use Setting::*;
pub(super) const ROWS: &[Setting] = &[
    Section("Account & privacy"),
    Login,
    History,
    SaveHistory,
    ClearHistory,
    Country,
    Logout,
    Section("Playback"),
    Shuffle,
    Repeat,
    Equalizer,
    Lyrics,
    Section("Appearance"),
    Theme,
    Profile,
    Artwork,
    CoverStyle,
    Section("Diagnostics"),
    Audio,
    Help,
    Quit,
];

impl Setting {
    fn label(self, app: &App) -> String {
        let config = &app.config;
        let status = app.status.as_ref();
        let on = |value| if value { "on" } else { "off" };
        match self {
            Section(title) => title.to_owned(),
            Login => format!(
                "Music User Token: {} · {} to edit",
                if app.token_stored {
                    "saved locally"
                } else {
                    "not saved"
                },
                app.binding("select")
            ),
            History => "Search history".into(),
            SaveHistory => format!("Save public searches: {}", on(config.save_history)),
            ClearHistory => "Clear search history…".into(),
            Country => format!(
                "Public catalog country: {}",
                status.map_or(&config.catalog_country, |s| &s.catalog_country)
            ),
            Logout => "Remove saved token…".into(),
            Shuffle => format!("Queue shuffle: {}", on(status.is_some_and(|s| s.shuffle))),
            Repeat => format!(
                "Queue repeat: {:?}",
                status.map_or(crate::model::Repeat::Off, |s| s.repeat)
            ),
            Equalizer => "Equalizer".into(),
            Lyrics => format!("Lyrics via LRCLIB: {}", on(config.lyrics)),
            Theme => format!("Theme: {}", config.theme),
            Profile => format!(
                "Resources: {:?}",
                status.map_or(config.performance, |s| s.profile)
            ),
            Artwork => format!("Artwork: {}", on(config.artwork)),
            CoverStyle => format!(
                "Artwork style: {}",
                app.graphics.style_label(
                    config,
                    player::cover_size(app, app.viewport).unwrap_or(artwork::COVER_SIZE)
                )
            ),
            Audio => "Audio information".into(),
            Help => "Help".into(),
            Quit => "Quit".into(),
        }
    }
}

impl App {
    #[cfg(test)]
    pub(super) fn settings_rows(&self) -> Vec<String> {
        ROWS.iter().map(|r| r.label(self)).collect()
    }

    pub(super) fn settings_action(&mut self) -> (bool, Option<Request>) {
        let Some(row) = ROWS.get(self.selected) else {
            return (false, None);
        };
        let request = match row {
            Section(_) => None,
            Login => {
                self.dialog_scroll = 0;
                self.token_input = Some(TokenInput::default());
                None
            }
            History => Some(self.open_history()),
            SaveHistory => Some(Request::SaveHistory(!self.config.save_history)),
            ClearHistory => self.confirm(Confirmation::Clear),
            Logout => self.confirm(Confirmation::Logout),
            Country => {
                self.dialog = Some(Dialog::Country(String::new()));
                None
            }
            Shuffle => Some(Request::Shuffle),
            Repeat => Some(Request::Repeat),
            Equalizer => self.go(Screen::Equalizer),
            Lyrics if self.config.lyrics => Some(Request::Lyrics(false)),
            Lyrics => self.confirm(Confirmation::Lyrics),
            Theme => {
                let themes = [
                    "graphite",
                    "monochrome",
                    "tokyo_night",
                    "nord",
                    "gruvbox",
                    "dark",
                    "light",
                    "catppuccin_mocha",
                    "catppuccin_latte",
                    "custom",
                ];
                let i = themes
                    .iter()
                    .position(|name| *name == self.config.theme)
                    .unwrap_or(0);
                Some(Request::Theme(themes[(i + 1) % themes.len()].into()))
            }
            Profile => Some(Request::Profile(
                match self
                    .status
                    .as_ref()
                    .map_or(self.config.performance, |s| s.profile)
                {
                    PerformanceMode::Minimal => PerformanceMode::Balanced,
                    PerformanceMode::Balanced => PerformanceMode::Enhanced,
                    PerformanceMode::Enhanced => PerformanceMode::Minimal,
                },
            )),
            Artwork => Some(Request::Artwork(!self.config.artwork)),
            CoverStyle => {
                use crate::config::ArtworkStyle::*;
                Some(Request::ArtworkStyle(match self.config.artwork_style {
                    Auto => Pixelated,
                    Pixelated => Smooth,
                    Smooth => Auto,
                }))
            }
            Audio => self.go(Screen::AudioInfo),
            Help => self.go(Screen::Help),
            Quit => return (true, None),
        };
        (false, request)
    }

    pub(super) fn render_settings(&self, f: &mut Frame, area: Rect, p: Palette) {
        let [heading, body] = self.settings_areas(area);
        let hint = format!(
            "{}/{} choose · {}/{} change · {}/{} menu",
            self.binding("up"),
            self.binding("down"),
            self.binding("select"),
            if self.binding("menu_right") == "Right" {
                "→"
            } else {
                self.binding("menu_right")
            },
            self.binding("menu_left"),
            self.binding("back")
        );
        f.render_widget(
            Paragraph::new(format!(
                "SETTINGS · Rustune v{}\n{}\n{}",
                env!("CARGO_PKG_VERSION"),
                hint,
                env!("CARGO_PKG_REPOSITORY")
            )),
            heading,
        );
        let range = self.settings_range(body, ROWS.len());
        let start = range.start;
        let rows = range
            .map(|i| {
                let row = ROWS[i];
                let label = row.label(self);
                if matches!(row, Section(_)) {
                    ListItem::new(format!("─ {label}")).style(Style::default().fg(p.accent).bold())
                } else if self.selected == i {
                    ListItem::new(format!("› {label}"))
                        .style(Style::default().fg(p.fg).bg(p.panel).bold().underlined())
                } else {
                    ListItem::new(format!("  {label}")).style(Style::default().fg(p.fg))
                }
            })
            .collect::<Vec<_>>();
        f.render_widget(List::new(rows), body);
        scroll::indicator(
            f,
            body,
            start,
            ROWS.len().saturating_sub(body.height.into()),
            p,
        );
    }
}
