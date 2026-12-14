//! Geometry shared with mouse hit testing and the asynchronous artwork worker.
use super::*;
use ratatui::style::Stylize;

impl App {
    pub(super) fn tabs(&self, f: &mut Frame, shell: &navigation::ShellAreas, p: Palette) {
        let root = shell.top;
        let name = if self.busy {
            " RUSTUNE …"
        } else {
            " RUSTUNE"
        };
        f.render_widget(Line::from(name).fg(p.accent).bold(), root);
        for (i, label) in SCREENS.iter().enumerate() {
            let rect = shell.tab(i);
            let active = self.screen.nav_index() == i;
            let focus = self.focus == Focus::Navigation && self.nav == i;
            let label = if i == 4 { "Playing" } else { label };
            let text = Line::from(format!(
                "{}{} {label}",
                if focus { ">" } else { " " },
                i + 1
            ));
            f.render_widget(
                if focus {
                    text.fg(p.bg).bg(p.accent).bold()
                } else if active {
                    text.fg(p.accent).bold()
                } else {
                    text.fg(p.muted)
                },
                rect,
            );
            if active {
                let rule = Rect::new(rect.x + 1, 1, rect.width - 2, 1);
                if let Some(colors) = p.shine {
                    themes::spectrum(f, rule, colors)
                } else {
                    f.render_widget(Line::from("━".repeat(rule.width.into())).fg(p.accent), rule)
                }
            }
        }
        let profile = self
            .status
            .as_ref()
            .map_or(self.config.performance, |s| s.profile);
        f.render_widget(
            Line::from(format!("{profile:?}  "))
                .fg(p.muted)
                .right_aligned(),
            Rect::new(root.right() - 20, 0, 20, 1),
        );
    }

    fn live_track(&self) -> Option<&Track> {
        self.status.as_ref()?.playback.track.as_ref()
    }

    pub(super) fn panel_track(&self) -> Option<&Track> {
        self.live_track().or_else(|| self.displayed_track())
    }

    pub(super) fn panel_cover(&self, area: Rect) -> Option<Rect> {
        if !player::art_enabled(self) || self.panel_track()?.artwork.is_none() {
            return None;
        }
        let h = ((area.width.saturating_sub(6)) / 2)
            .min(area.height.saturating_sub(11))
            .min(24);
        (h >= 8).then(|| Rect::new(area.x + (area.width - 2 * h) / 2, area.y + 3, 2 * h, h))
    }

    pub(super) fn detail_area(&self, area: Rect) -> Rect {
        let y = self
            .panel_cover(area)
            .map_or(area.y + 3, |r| r.bottom() + 1);
        Rect::new(
            area.x + 3,
            y,
            area.width - 6,
            area.bottom().saturating_sub(y + 1),
        )
    }

    pub(super) fn detail_paragraph(&self) -> Paragraph<'_> {
        let Some(t) = self.panel_track() else {
            return Paragraph::new(format!(
                "Search Apple Music\n\n{}  Find songs, albums or artists\n{}  Keyboard shortcuts",
                self.binding("search"),
                self.binding("help")
            ))
            .wrap(Wrap { trim: true });
        };
        let muted = self.palette().muted;
        let mut lines = vec![
            Line::from(t.title.as_str()).bold(),
            Line::from(t.artist.as_str()),
            Line::from(t.album.as_str()).fg(muted),
        ];
        if t.duration_ms > 0 {
            lines.push(Line::from(time(t.duration_ms as f64 / 1000.)).fg(muted));
        }
        if self.screen == Screen::Queue
            && self.selection_on_page()
            && let Some(row) = self.queue_rows.get(self.selected)
        {
            lines.push(Line::default());
            let rank = self
                .queue_upcoming
                .get(&row.entry_id)
                .map_or_else(String::new, |v| format!("  ·  Next {v}"));
            lines.push(Line::from(format!("Selected #{}{rank}", row.entry_id)).fg(muted));
            if !row.context.title.is_empty() {
                lines.push(Line::from(row.context.title.as_str()).fg(muted));
            }
        } else if self.screen == Screen::Search && self.live_track().is_none() {
            lines.push(Line::default());
            lines.push(Line::from(self.catalog_context.as_str()).fg(muted));
            if let Some(url) = &t.url {
                lines.push(Line::from(url.as_str()));
            }
        }
        Paragraph::new(lines).wrap(Wrap { trim: true })
    }

    pub(super) fn render_panel(&self, f: &mut Frame, area: Rect, p: Palette) {
        let caption = if self.live_track().is_some() {
            if self.status.as_ref().is_some_and(|s| s.playback.playing) {
                "NOW PLAYING"
            } else {
                "PLAYER"
            }
        } else if self.panel_track().is_some() {
            "SELECTION"
        } else {
            "APPLE MUSIC"
        };
        f.render_widget(
            Block::new()
                .borders(Borders::RIGHT)
                .border_style(Style::new().fg(p.panel)),
            area,
        );
        f.render_widget(
            Line::from(caption).fg(p.accent).bold(),
            Rect::new(area.x + 3, area.y + 1, area.width - 6, 1),
        );
        if let Some(cover) = self.panel_cover(area) {
            self.render_cover(f, cover);
        }
        scroll::render_text(
            f,
            self.detail_paragraph(),
            self.detail_area(area),
            self.detail_scroll,
            p,
        );
    }

    pub(super) fn render_transport(&self, f: &mut Frame, area: Rect, p: Palette) {
        if area.height < 3 {
            return;
        }
        let play = self.status.as_ref().map(|s| &s.playback);
        let volume = play.map_or(self.config.volume, |s| s.volume);
        let track = self.live_track();
        use crate::model::PlaybackPhase;
        let state = match play.map(|s| s.phase).unwrap_or_default() {
            PlaybackPhase::Stopped => "Stopped",
            PlaybackPhase::Preparing => "Loading",
            PlaybackPhase::Failed => "Unavailable",
            PlaybackPhase::Ended => "Ended",
            PlaybackPhase::Paused => "Paused",
            PlaybackPhase::Playing => "▶",
        };
        let label = match track {
            Some(t) => format!(" {state}  {} — {}", t.title, t.artist),
            None => format!(" {} Search   ·   Nothing playing", self.binding("search")),
        };
        let width = area.width.saturating_sub(12);
        f.render_widget(
            Line::from(label).bold(),
            Rect::new(area.x, area.y + 1, width, 1),
        );
        f.render_widget(
            Line::from(format!("Vol {:.0}% ", volume * 100.))
                .right_aligned()
                .fg(p.muted),
            Rect::new(area.x + width, area.y + 1, 12, 1),
        );
        let y = area.y;
        let ratio = play
            .filter(|s| s.duration > 0.)
            .map_or(0., |s| (s.position / s.duration).clamp(0., 1.));
        let width = (ratio * f64::from(area.width)) as u16;
        f.render_widget(
            Line::from("─".repeat(area.width.into())).fg(p.panel),
            Rect::new(area.x, y, area.width, 1),
        );
        if width > 0 {
            let r = Rect::new(area.x, y, width, 1);
            if let Some(colors) = p.shine {
                themes::spectrum(f, r, colors)
            } else {
                f.render_widget(Line::from("━".repeat(width.into())).fg(p.accent), r)
            }
        }
        if let Some(play) = play.filter(|_| track.is_some()) {
            let duration = if play.duration > 0. {
                play.duration
            } else {
                track.map_or(0., |t| t.duration_ms as f64 / 1000.)
            };
            let text = if duration > 0. {
                format!(" {} / {}", time(play.position), time(duration))
            } else {
                " — / —".into()
            };
            f.render_widget(
                Line::from(text).fg(p.muted),
                Rect::new(area.x, area.y + 2, area.width, 1),
            );
            if area.width >= 70 {
                let hints = format!(
                    "{} Play/pause   {} Previous   {} Next ",
                    self.binding("toggle"),
                    self.binding("previous"),
                    self.binding("next")
                );
                f.render_widget(
                    Line::from(hints).right_aligned().fg(p.muted),
                    Rect::new(area.x + 22, area.y + 2, area.width - 22, 1),
                );
            }
        }
    }
}

/// A terminal row is drawn directly into the frame. Do not copy song strings
/// into a second collection just to truncate them at cell boundaries.
pub(super) fn columns(
    f: &mut Frame,
    rect: Rect,
    p: Palette,
    app: &App,
    index: Option<usize>,
    active: bool,
) {
    let x = rect.x;
    let y = rect.y;
    let end = rect.right() - 2;
    let start = x + 10;
    let artist = start + ((end - start - 8) / 5) * 3;
    let mut style = Style::new().fg(p.muted);
    let Some(i) = index else {
        let buf = f.buffer_mut();
        for (x, label) in [
            (start - 3, "#"),
            (start, "TITLE"),
            (artist, "ARTIST"),
            (end - 5, "TIME"),
        ] {
            buf.set_string(x, y, label, style);
        }
        return;
    };
    let t = &app.items[i];
    let row = app
        .queue_rows
        .get(i)
        .filter(|_| app.screen == Screen::Queue);
    let current = row
        .is_some_and(|r| app.status.as_ref().and_then(|s| s.current_entry_id) == Some(r.entry_id));
    let live = app.status.as_ref().is_some_and(|s| s.playback.playing);
    let next = row.is_some_and(|r| app.queue_upcoming.get(&r.entry_id) == Some(&1));
    let buf = f.buffer_mut();
    let mut title = Style::new().fg(p.fg);
    if active {
        buf.set_style(rect, Style::new().bg(p.panel));
        style = style.fg(p.accent);
        title = title.bold();
        buf.set_string(x, y, "▌", style);
    }
    if current {
        let color = p.shine.map_or(p.accent, |s| s[1]);
        title = title.fg(color).bold();
        buf.set_string(x + 1, y, if live { "▶" } else { "◆" }, title);
    } else if next {
        buf.set_string(x + 1, y, "›", style.fg(p.accent));
    }
    let number = app.row_offset() + i + 1;
    let digits = number.to_string();
    buf.set_string(start - 2 - digits.len() as u16, y, digits, style);
    buf.set_stringn(start, y, &t.title, (artist - start - 2) as usize, title);
    buf.set_stringn(
        artist,
        y,
        &t.artist,
        (end - artist - 8) as usize,
        Style::new().fg(if active { p.fg } else { p.muted }),
    );
    if t.duration_ms > 0 {
        let duration = time(t.duration_ms as f64 / 1000.);
        let w = duration.len().min(7);
        buf.set_stringn(end - w as u16, y, duration, w, style);
    }
}
