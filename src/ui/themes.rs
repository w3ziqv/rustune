//! Theme previews never change the persisted config until a selection is applied.
use super::*;
use crate::config::THEMES;
use ratatui::layout::Position;
#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub(super) bg: Color,
    pub(super) shine: Option<[Color; 4]>,
    pub(super) fg: Color,
    pub(super) muted: Color,
    pub(super) accent: Color,
    pub(super) panel: Color,
}
pub(super) fn palette(c: &Config, name: &str) -> Palette {
    let (bg, fg, muted, accent, panel) = match name {
        "prism" => (0x10141d, 0xfff1de, 0xb0bccf, 0xffc299, 0x243249),
        "aurora" => (0x081919, 0xe6fff2, 0xa0c0c1, 0x6cf0bf, 0x133833),
        "ember" => (0x211315, 0xfff2d9, 0xdeb1a2, 0xff9967, 0x452325),
        "glacier" => (0x09172d, 0xe8f7ff, 0xa1bdd9, 0x81d8ff, 0x173660),
        "dusk" => (0x1b1128, 0xffeafb, 0xc4acca, 0xf5a7df, 0x3a204c),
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
    let custom = |key: &str, n: u32| {
        c.colors
            .get(key)
            .filter(|_| name == "custom")
            .and_then(|v| u32::from_str_radix(v.trim_start_matches('#'), 16).ok())
            .map_or(rgb(n), rgb)
    };
    Palette {
        shine: match name {
            "prism" => Some([0x89bfff, 0xaff4dc, 0xffedc4, 0xff925c].map(rgb)),
            "aurora" => Some([0x698ef3, 0x74ddea, 0x6cf0bf, 0xcdef8f].map(rgb)),
            "ember" => Some([0xc26483, 0xff7956, 0xffb360, 0xffe1ad].map(rgb)),
            "glacier" => Some([0x6994ff, 0x81d8ff, 0xaffafe, 0xf4f6ff].map(rgb)),
            "dusk" => Some([0x9588ff, 0xd78fff, 0xff9ad2, 0xffc485].map(rgb)),
            _ => None,
        },
        bg: custom("background", bg),
        fg: custom("foreground", fg),
        muted: custom("muted", muted),
        accent: custom("accent", accent),
        panel: custom("panel", panel),
    }
}

pub(super) fn spectrum(f: &mut Frame, line: Rect, colors: [Color; 4]) {
    let width = line.width.saturating_sub(1).max(1);
    for x in 0..line.width {
        let t = u32::from(x) * 3 * 256 / u32::from(width);
        let i = (t / 256).min(2) as usize;
        let mix = t - i as u32 * 256;
        let blend = |a: u8, b: u8| ((u32::from(a) * (256 - mix) + u32::from(b) * mix) / 256) as u8;
        if let (Color::Rgb(r, g, b), Color::Rgb(rr, gg, bb)) = (colors[i], colors[i + 1]) {
            f.buffer_mut()[(line.x + x, line.y)]
                .set_symbol("━")
                .set_fg(Color::Rgb(blend(r, rr), blend(g, gg), blend(b, bb)));
        }
    }
}

fn areas(window: Rect) -> [Rect; 3] {
    let inner = Block::bordered().inner(scroll::centered(window, 48, THEMES.len() as u16 + 4));
    Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(inner)
}

impl App {
    pub(super) fn palette(&self) -> Palette {
        palette(
            &self.config,
            self.theme_picker
                .map_or(&self.config.theme[..], |i| THEMES[i]),
        )
    }
    pub(super) fn open_themes(&mut self) {
        let current = match self.config.theme.as_str() {
            "tokio" => "tokyo_night",
            name => name,
        };
        self.theme_picker = Some(THEMES.iter().position(|&s| s == current).unwrap_or(0));
    }
    pub(super) fn theme_key(&mut self, key: KeyCode) -> Option<Request> {
        let index = self.theme_picker?;
        self.theme_picker = match key {
            KeyCode::Esc | KeyCode::Left => None,
            KeyCode::Up | KeyCode::Char('k') => Some(index.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => Some((index + 1).min(THEMES.len() - 1)),
            KeyCode::Home => Some(0),
            KeyCode::End => Some(THEMES.len() - 1),
            KeyCode::Enter => {
                self.theme_picker = None;
                return Some(Request::Theme(THEMES[index].into()));
            }
            _ => Some(index),
        };
        None
    }
    pub(super) fn theme_mouse(
        &mut self,
        window: Rect,
        point: Position,
        kind: MouseEventKind,
    ) -> Option<Request> {
        let [_, body, footer] = areas(window);
        match kind {
            MouseEventKind::ScrollUp => self.theme_key(KeyCode::Up),
            MouseEventKind::ScrollDown => self.theme_key(KeyCode::Down),
            MouseEventKind::Down(MouseButton::Left) if body.contains(point) => {
                let range = visible_range(self.theme_picker?, THEMES.len(), body.height.into());
                let index = range.into_iter().nth((point.y - body.y) as usize)?;
                if self.theme_picker == Some(index) {
                    self.theme_key(KeyCode::Enter)
                } else {
                    self.theme_picker = Some(index);
                    None
                }
            }
            MouseEventKind::Down(MouseButton::Left) if footer.contains(point) => {
                self.theme_key(if point.x - footer.x < 12 {
                    KeyCode::Enter
                } else {
                    KeyCode::Esc
                })
            }
            _ => None,
        }
    }
    pub(super) fn render_themes(&self, f: &mut Frame) {
        let Some(index) = self.theme_picker else {
            return;
        };
        let p = self.palette();
        let area = scroll::centered(f.area(), 48, THEMES.len() as u16 + 4);
        let [title, body, hint] = areas(f.area());
        f.render_widget(Clear, area);
        f.render_widget(
            Block::bordered()
                .title(" THEMES ")
                .style(Style::default().bg(p.bg).fg(p.muted))
                .border_type(ratatui::widgets::BorderType::Rounded),
            area,
        );
        f.render_widget(
            Paragraph::new(format!(" ✦ {}   ·   preview", THEMES[index]))
                .style(Style::default().fg(p.accent).bold()),
            title,
        );
        let range = visible_range(index, THEMES.len(), body.height.into());
        let rows = range.map(|i| {
            let name = THEMES[i];
            let swatch = palette(&self.config, name);
            let active = i == index;
            let mut cells = vec![Span::raw(format!(
                "{} {name:<18}",
                if active { "›" } else { " " }
            ))];
            if body.width >= 30 {
                let colors =
                    swatch
                        .shine
                        .unwrap_or([swatch.panel, swatch.muted, swatch.accent, swatch.fg]);
                let width = if body.width >= 40 {
                    "████"
                } else {
                    "██"
                };
                cells.extend(
                    colors
                        .into_iter()
                        .map(|c| Span::styled(width, Style::default().fg(c))),
                );
            }
            ListItem::new(Line::from(cells)).style(if active {
                Style::default().fg(p.accent).bg(p.panel).bold()
            } else {
                Style::default().fg(p.fg)
            })
        });
        f.render_widget(List::new(rows), body);
        f.render_widget(
            Paragraph::new(" Enter Save  Esc Back").style(Style::default().fg(p.fg).bg(p.panel)),
            hint,
        );
    }
}
