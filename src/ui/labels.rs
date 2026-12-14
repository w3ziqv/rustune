//! Terminal-width labels and shortcuts shared by the different views.
use super::*;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

fn clipped(s: &str, width: usize) -> String {
    if s.width() <= width {
        return s.to_owned();
    }
    if width == 0 {
        return String::new();
    }
    let mut remaining = width - 1;
    let mut out = String::new();
    for ch in s.chars() {
        let w = ch.width().unwrap_or(0);
        if w > remaining {
            break;
        }
        remaining -= w;
        out.push(ch);
    }
    out.push('…');
    out
}

pub(super) fn track_summary(t: &Track, width: usize) -> String {
    let dur = if t.duration_ms > 0 {
        time(t.duration_ms as f64 / 1000.)
    } else {
        String::new()
    };
    let mut columns = vec![t.title.as_str()];
    if !t.artist.is_empty() {
        columns.push(&t.artist);
    }
    if !t.album.is_empty() && width >= 54 {
        columns.push(&t.album);
    }
    let mut room = width.saturating_sub((columns.len() - 1) * 3);
    let mut result = Vec::new();
    for (i, s) in columns.iter().enumerate() {
        let after = columns.len() - i - 1;
        let reserve = columns[i + 1..]
            .iter()
            .map(|s| s.width())
            .sum::<usize>()
            .min(if after > 0 {
                room * after / (after + 1)
            } else {
                0
            });
        let col = clipped(s, room - reserve);
        room -= col.width();
        result.push(col);
    }
    let mut text = result.join(" · ");
    if !dur.is_empty() && text.width() + dur.len() + 2 <= width {
        text.push_str("  ");
        text.push_str(&dur);
    }
    clipped(&text, width)
}

impl App {
    pub(super) fn binding(&self, action: &str) -> &str {
        self.config
            .keybindings
            .get(action)
            .map(String::as_str)
            .or_else(|| {
                keys::DEFAULTS
                    .iter()
                    .find(|(a, _)| *a == action)
                    .map(|(_, key)| *key)
            })
            .unwrap_or("")
    }
    pub(super) fn catalog_row(&self, i: usize, selected: bool, width: usize) -> String {
        let track = &self.items[i];
        let entry = if self.screen == Screen::Queue {
            self.queue_rows.get(i)
        } else {
            None
        };
        let current = entry.is_some_and(|row| {
            self.status.as_ref().and_then(|s| s.current_entry_id) == Some(row.entry_id)
        });
        let marker = if selected {
            "›"
        } else if current {
            "▶"
        } else {
            " "
        };
        let mut prefix = format!("{marker} {:>3}  ", i + 1 + self.row_offset());
        let mut suffix = String::new();
        if let Some(row) = entry {
            if current {
                prefix.push_str("[now] ");
            } else if let Some(rank) = self.queue_upcoming.get(&row.entry_id) {
                prefix.push_str(&format!("[next {rank}] "));
            } else {
                prefix.push_str("[past] ");
            }
            suffix = format!(" #{}", row.entry_id);
            let room = width.saturating_sub(prefix.width() + suffix.width() + 44);
            if room >= 18 {
                let c = &row.context;
                let context = clipped(
                    &format!("{} {} {}", c.provider, c.storefront, c.title),
                    room - 4,
                );
                suffix = format!(" · [{context}]{suffix}");
            }
        } else if track.kind == "library-playlists" {
            suffix = if track.can_edit == Some(true) {
                " [editable]"
            } else {
                " [read-only]"
            }
            .into();
        }
        let room = width.saturating_sub(prefix.width() + suffix.width());
        let text = track_summary(track, room);
        format!("{prefix}{text}{suffix}")
    }

    pub(super) fn catalog_heading(&self) -> String {
        let add = self.binding("enqueue");
        let next = self.binding("play_next");
        let select = self.binding("select");
        let title = if self.playlist_tracks() {
            "PLAYLIST TRACKS".into()
        } else if self.screen == Screen::Playlists {
            if self.playlist_target.is_some() {
                return format!(
                    "CHOOSE EDITABLE DESTINATION\n{select} Choose · {} Back",
                    self.binding("back")
                );
            }
            "MY PLAYLISTS · N New · S Save queue · F5 Refresh".into()
        } else if self.album_view.is_some() {
            "ALBUM TRACKS".into()
        } else if self.screen == Screen::Library {
            "LIBRARY".into()
        } else if self.kind.starts_with("open:artists:") {
            "ARTIST ALBUMS".into()
        } else if self.query.is_empty() {
            format!(
                "SEARCH  {}",
                ["songs", "albums", "artists", "My library"][self.search_type]
            )
        } else {
            format!(
                "SEARCH  {}  ·  {}",
                ["songs", "albums", "artists", "My library"][self.search_type],
                self.query
            )
        };
        let open = if self
            .items
            .get(self.selected)
            .is_some_and(|t| matches!(t.kind.as_str(), "songs" | "library-songs"))
        {
            "Actions"
        } else {
            "Open"
        };
        if let Some(primary) = self.shortcut("enqueue") {
            if let Some(secondary) = self.shortcut("play_next") {
                format!(
                    "{title}\n{add} {} · {next} {} · {select} {open}",
                    primary.label(),
                    secondary.label()
                )
            } else {
                format!("{title}\n{add} {}", primary.label())
            }
        } else if !self.items.is_empty() {
            format!("{title}\n{select} {open}")
        } else {
            title
        }
    }
    pub(super) fn start_hint(&self) -> String {
        format!(
            "{} Search · Enter Show results · {}audio Playback setup",
            self.binding("search"),
            self.command_key()
        )
    }
    pub(super) fn help_paragraph(&self) -> Paragraph<'static> {
        let mut text = String::from("HELP · YOUR BINDINGS\n\n");
        for (action, _) in keys::DEFAULTS {
            if *action == "visualizer" {
                continue;
            }
            let key = self.binding(action);
            let name = match *action {
                "enqueue" => "Append song / collection actions".into(),
                "play_next" => "Play next / add queue to playlist".into(),
                "remove" => "Remove queue or history entry".into(),
                _ => action.replace('_', " "),
            };
            text.push_str(&format!(
                "{key}{}{name}\n",
                " ".repeat(14usize.saturating_sub(key.width()).max(1))
            ));
        }
        let cmd = self.command_key();
        text.push_str(&format!("\n{} opens song actions. {} opens actions for the whole album or playlist.\nWheel scrolls the panel under the pointer. Click a song for Song Actions.\nSearch input uses Tab or F2 to change the search type.\nQueue: u Undo · {cmd}clear upcoming · {cmd}stop\n{cmd}themes Theme gallery · {cmd}update Check for updates\n{cmd}playlist-status Last account write\n{cmd}history Search history · {cmd}audio Playback setup\n{cmd}login · {cmd}logout · {cmd}profile MODE · {cmd}theme NAME\n{cmd}sleep 5m or 30s (bare numbers are minutes, 0 cancels)\n{cmd}undo · {cmd}retry · {cmd}cancel\nCtrl-C always exits. ~/.config/rustune/config.toml customizes bindings.",self.binding("select"),self.binding("enqueue")));
        scroll::paragraph(text)
    }
}
