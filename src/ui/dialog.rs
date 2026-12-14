//! Local dialogs never put search terms or credentials in status messages.
use super::*;
use ratatui::layout::{Margin, Position};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Confirmation {
    Logout,
    Clear,
    Lyrics,
}

pub(super) enum Dialog {
    PlaylistStatus,
    Country(String),
    Confirm(Confirmation),
    History {
        entries: Vec<String>,
        selected: usize,
        pending: bool,
    },
}

impl Dialog {
    fn layout(&self, window: Rect) -> [Rect; 3] {
        let history = matches!(self, Self::History { .. });
        let area = scroll::centered(window, 74, if history { 22 } else { 10 });
        let inner = area.inner(Margin::new(1, 1));
        let height = if history {
            inner.height.saturating_sub(1).min(2)
        } else {
            1
        };
        let [body, footer] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(height)]).areas(inner);
        [area, body, footer]
    }
    fn buttons(footer: Rect) -> [Rect; 2] {
        Layout::horizontal([Constraint::Percentage(50), Constraint::Fill(1)]).areas(footer)
    }
}

impl App {
    pub(super) fn open_history(&mut self) -> Request {
        self.dialog = Some(Dialog::History {
            entries: vec![],
            selected: 0,
            pending: true,
        });
        Request::History
    }
    pub(super) fn confirm(&mut self, operation: Confirmation) -> Option<Request> {
        self.dialog = Some(Dialog::Confirm(operation));
        None
    }
    pub(super) fn accept_history(&mut self, value: serde_json::Value) -> Result<()> {
        let terms: Vec<String> = serde_json::from_value(value)?;
        anyhow::ensure!(
            terms.len() <= 50
                && terms
                    .iter()
                    .all(|s| s.len() <= 512 && !s.chars().any(char::is_control)),
            "Invalid history response"
        );
        if let Some(Dialog::History {
            entries,
            selected,
            pending,
        }) = &mut self.dialog
        {
            *entries = terms;
            *selected = (*selected).min(entries.len().saturating_sub(1));
            *pending = false;
        }
        Ok(())
    }
    pub(super) fn dialog_key(&mut self, key: KeyCode) -> Option<Request> {
        let dialog = self.dialog.as_mut()?;
        if key == KeyCode::Esc {
            self.dialog = None;
            return None;
        }
        match dialog {
            Dialog::PlaylistStatus => {
                if key == KeyCode::Enter {
                    self.dialog = None;
                }
                None
            }
            Dialog::Confirm(op) => {
                let op = *op;
                if matches!(key, KeyCode::Char('n' | 'N')) {
                    self.dialog = None;
                }
                if !matches!(key, KeyCode::Char('y' | 'Y')) {
                    return None;
                }
                self.dialog = None;
                match op {
                    Confirmation::Logout => {
                        self.auth_job = Some(LocalAuth::Remove);
                        None
                    }
                    Confirmation::Clear => Some(Request::ClearHistory),
                    Confirmation::Lyrics => Some(Request::Lyrics(true)),
                }
            }
            Dialog::Country(code) => {
                match key {
                    KeyCode::Char(c) if c.is_ascii_alphabetic() && code.len() < 2 => {
                        code.push(c.to_ascii_uppercase())
                    }
                    KeyCode::Backspace => {
                        code.pop();
                    }
                    KeyCode::Enter if crate::config::valid_country(code) => {
                        let country = code.clone();
                        self.dialog = None;
                        return Some(Request::CatalogCountry(country));
                    }
                    _ => {}
                }
                None
            }
            Dialog::History {
                entries,
                selected,
                pending,
            } => {
                if *pending || entries.is_empty() {
                    return None;
                }
                let last = entries.len() - 1;
                match key {
                    KeyCode::Up => *selected = selected.saturating_sub(1),
                    KeyCode::Down => *selected = (*selected + 1).min(last),
                    KeyCode::Home => *selected = 0,
                    KeyCode::End => *selected = last,
                    KeyCode::PageUp => *selected = selected.saturating_sub(10),
                    KeyCode::PageDown => *selected = (*selected + 10).min(last),
                    KeyCode::Enter => {
                        self.text = entries[*selected].clone();
                        self.dialog = None;
                        self.input = Input::Search;
                        self.search_type = 0;
                        self.focus = Focus::Content;
                    }
                    KeyCode::Delete => {
                        *pending = true;
                        return Some(Request::DeleteHistory(entries[*selected].clone()));
                    }
                    _ => {}
                }
                None
            }
        }
    }

    pub(super) fn dialog_mouse(
        &mut self,
        window: Rect,
        point: Position,
        kind: MouseEventKind,
    ) -> Option<Request> {
        let dialog = self.dialog.as_mut()?;
        let [_, body, footer] = dialog.layout(window);
        let click = kind == MouseEventKind::Down(MouseButton::Left);
        if let Dialog::History {
            entries, selected, ..
        } = dialog
        {
            if body.contains(point) {
                match kind {
                    MouseEventKind::ScrollUp => return self.dialog_key(KeyCode::Up),
                    MouseEventKind::ScrollDown => return self.dialog_key(KeyCode::Down),
                    _ if click && point.x + 1 < body.right() => {
                        *selected = visible_range(*selected, entries.len(), body.height.into())
                            .nth((point.y - body.y).into())?;
                        return self.dialog_key(KeyCode::Enter);
                    }
                    _ => {}
                }
            } else if click && footer.contains(point) {
                self.dialog = None;
            }
        } else if click && footer.contains(point) {
            let cancel = Dialog::buttons(footer)[0].contains(point);
            let key = if cancel || matches!(dialog, Dialog::PlaylistStatus) {
                KeyCode::Esc
            } else if matches!(dialog, Dialog::Country(_)) {
                KeyCode::Enter
            } else {
                KeyCode::Char('y')
            };
            return self.dialog_key(key);
        }
        None
    }
    pub(super) fn render_dialog(&self, f: &mut Frame, p: Palette) {
        let Some(dialog) = &self.dialog else { return };
        let [area, body, footer] = dialog.layout(f.area());
        let (title,message,accept)=match dialog {
            Dialog::PlaylistStatus => {
                let message = match self.status.as_ref().and_then(|s| s.playlist_write.as_ref()) {
                    None => "No playlist write recorded for this account.".to_string(),
                    Some(write) => {
                        let mut text = format!("{}\n{}", write.phase, write.message);
                        if let Some(result) = &write.result {
                            text.push_str(&format!("\nConfirmed tracks: {}", result.tracks));
                        }
                        if write.can_retry {
                            text.push_str(&format!("\n{}playlist-retry to retry", self.command_key()));
                        }
                        text
                    }
                };
                (" PLAYLIST WRITE ", message, "Enter Close")
            }
            Dialog::History{..}=>(" SEARCH HISTORY ",String::new(),""),
            Dialog::Country(code)=>(" PUBLIC CATALOG COUNTRY ",format!("Enter two letters, e.g. PL or US.\nYour Apple account region stays unchanged.\n\nCountry: {code}▏"),"Enter Save"),
            Dialog::Confirm(Confirmation::Clear)=>(" CLEAR SEARCH HISTORY? ","Remove all local searches? Your queue and Apple playlists stay unchanged.".into(),"Y Clear"),
            Dialog::Confirm(Confirmation::Logout)=>(" REMOVE SAVED TOKEN? ","Remove the local Music User Token? This signs Rustune out locally. Your Apple subscription stays active.".into(),"Y Remove"),
            Dialog::Confirm(Confirmation::Lyrics)=>(" ENABLE LYRICS? ","LRCLIB receives the song title, artist, duration and, when available, album. Local media apps can also see track metadata via MPRIS, independently of lyrics.".into(),"Y Enable"),
        };
        f.render_widget(Clear, area);
        f.render_widget(
            Block::bordered()
                .title(title)
                .style(Style::default().fg(p.fg).bg(p.bg)),
            area,
        );
        if let Dialog::History {
            entries,
            selected,
            pending,
        } = dialog
        {
            if entries.is_empty() {
                f.render_widget(
                    Paragraph::new(if *pending {
                        "Loading…"
                    } else {
                        "No saved public searches."
                    }),
                    body,
                );
            } else {
                let range = visible_range(*selected, entries.len(), body.height.into());
                let start = range.start;
                let rows = range
                    .map(|i| {
                        ListItem::new(format!(
                            "{} {}",
                            if i == *selected { "›" } else { " " },
                            entries[i]
                        ))
                        .style(if i == *selected {
                            Style::default().fg(p.accent).bg(p.panel).bold()
                        } else {
                            Style::default().fg(p.fg)
                        })
                    })
                    .collect::<Vec<_>>();
                f.render_widget(List::new(rows), body);
                scroll::indicator(
                    f,
                    body,
                    start,
                    entries.len().saturating_sub(body.height.into()),
                    p,
                );
            }
            let hint = format!(
                "{} Edit · {} Remove · {} Close\nSaving searches: {}",
                self.binding("select"),
                self.binding("remove"),
                self.binding("back"),
                if self.config.save_history {
                    "on"
                } else {
                    "off"
                }
            );
            f.render_widget(
                Paragraph::new(hint).style(Style::default().fg(p.accent)),
                footer,
            );
        } else {
            f.render_widget(scroll::paragraph(message), body);
            let [cancel, ok] = Dialog::buttons(footer);
            f.render_widget(
                Paragraph::new(if matches!(dialog, Dialog::PlaylistStatus) {
                    "Esc Close"
                } else {
                    "Esc Cancel"
                })
                .centered()
                .style(Style::default().bg(p.panel)),
                cancel,
            );
            f.render_widget(
                Paragraph::new(accept)
                    .centered()
                    .style(Style::default().fg(p.accent).bold()),
                ok,
            );
        }
    }
}
