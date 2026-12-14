//! Release checks and downloads never run on the key or drawing path.
use super::*;
use crate::update::{self, Channel, Download};
use ratatui::layout::Position;
use tokio::task::JoinSet;

#[derive(Default)]
pub(super) enum Phase {
    #[default]
    Idle,
    Checking,
    Current,
    Available(String),
    Downloading,
    Failed(&'static str),
}
enum Job {
    Check(bool),
    Download(String),
    Cancel,
}
pub(super) enum Response {
    Checked(Option<String>),
    Ready(Download),
}
pub(super) type Jobs = JoinSet<(u64, Result<Response>)>;
#[derive(Default)]
pub(super) struct Updates {
    pub(super) open: bool,
    phase: Phase,
    next: Option<Job>,
    generation: u64,
    channel: Option<Channel>,
}
impl Updates {
    pub(super) fn check(&mut self, force: bool) {
        self.phase = Phase::Checking;
        self.next = Some(Job::Check(force));
    }
    pub(super) fn show(&mut self) {
        self.open = true;
        if !matches!(
            self.phase,
            Phase::Available(_) | Phase::Checking | Phase::Downloading
        ) {
            self.check(true);
        }
    }
    pub(super) fn start(&mut self, paths: &Paths, jobs: &mut Jobs) {
        let Some(job) = self.next.take() else { return };
        jobs.abort_all();
        self.generation = self.generation.wrapping_add(1);
        let id = self.generation;
        let paths = paths.clone();
        let channel = self.channel.unwrap_or(Channel::Manual);
        if matches!(job, Job::Cancel) {
            return;
        }
        jobs.spawn(async move {
            let result = match job {
                Job::Check(force) => update::check(&paths, force).await.map(Response::Checked),
                Job::Download(version) => update::download(channel, &version)
                    .await
                    .map(Response::Ready),
                Job::Cancel => unreachable!(),
            };
            (id, result)
        });
    }
    pub(super) fn complete(&mut self, id: u64, result: Result<Response>) -> Option<Download> {
        if self.generation != id {
            return None;
        }
        self.phase = match result {
            Ok(Response::Checked(Some(v))) => {
                self.channel = Some(Channel::detect());
                Phase::Available(v)
            }
            Ok(Response::Checked(None)) => Phase::Current,
            Ok(Response::Ready(package)) => return Some(package),
            Err(_) if matches!(self.phase, Phase::Downloading) => {
                Phase::Failed("Package missing, changed or unverifiable. No changes made.")
            }
            Err(_) => Phase::Failed("GitHub unavailable. Check your connection or try later."),
        };
        None
    }
    pub(super) fn hit_state(&self) -> (bool, std::mem::Discriminant<Phase>) {
        (self.open, std::mem::discriminant(&self.phase))
    }
    fn can_install(&self) -> bool {
        matches!(self.phase, Phase::Available(_))
            && matches!(self.channel, Some(Channel::Home | Channel::Arch))
    }
    pub(super) fn key(&mut self, key: KeyCode) {
        match key {
            KeyCode::Esc | KeyCode::Char('n' | 'N') => {
                if matches!(self.phase, Phase::Downloading) {
                    self.phase = Phase::Idle;
                    self.next = Some(Job::Cancel);
                }
                self.open = false;
            }
            KeyCode::Char('y' | 'Y') if self.can_install() => {
                if let Phase::Available(v) = &self.phase {
                    self.next = Some(Job::Download(v.clone()));
                    self.phase = Phase::Downloading;
                }
            }
            KeyCode::Char('r' | 'R')
                if !matches!(self.phase, Phase::Checking | Phase::Downloading) =>
            {
                self.check(true)
            }
            _ => {}
        }
    }
    fn badge(&self, window: Rect) -> Option<(Rect, String)> {
        let Phase::Available(v) = &self.phase else {
            return None;
        };
        let label = format!(" ↑ Update v{v} ");
        let label = if window.width >= label.len() as u16 + 24 {
            label
        } else {
            " ↑ Update ".into()
        };
        let width = label.chars().count() as u16;
        Some((
            Rect::new(window.right().saturating_sub(width), window.y, width, 1),
            label,
        ))
    }
    pub(super) fn draw_badge(&self, f: &mut Frame, p: Palette) {
        if let Some((rect, label)) = self.badge(f.area()) {
            f.render_widget(
                Paragraph::new(label).style(Style::default().fg(p.bg).bg(p.accent).bold()),
                rect,
            );
        }
    }
    pub(super) fn mouse(
        &mut self,
        window: Rect,
        point: Position,
        kind: MouseEventKind,
        blocked: bool,
    ) -> bool {
        if kind != MouseEventKind::Down(MouseButton::Left) {
            return self.open;
        }
        if self.open {
            let [_, yes, no] = areas(window);
            if no.contains(point) {
                self.key(KeyCode::Esc);
            } else if yes.contains(point) {
                if self.can_install() && large_enough(window) {
                    self.key(KeyCode::Char('y'));
                } else {
                    self.key(KeyCode::Char('r'));
                }
            }
            true
        } else if !blocked && self.badge(window).is_some_and(|(r, _)| r.contains(point)) {
            self.show();
            true
        } else {
            false
        }
    }
    pub(super) fn draw(&self, f: &mut Frame, p: Palette) {
        if !self.open {
            return;
        }
        let area = scroll::centered(f.area(), 64, 12);
        f.render_widget(Clear, area);
        f.render_widget(
            Block::bordered()
                .title(" RUSTUNE UPDATE ")
                .border_type(ratatui::widgets::BorderType::Rounded)
                .style(Style::default().bg(p.bg).fg(p.accent)),
            area,
        );
        let [body, yes, no] = areas(f.area());
        let installed = env!("CARGO_PKG_VERSION");
        let (text, button) = match &self.phase {
            Phase::Idle | Phase::Checking => ("Checking GitHub Releases…".into(), ""),
            Phase::Current => (
                format!(
                    "Rustune {installed} is up to date.\n\nSource  github.com/w3ziqv/rustune\nIncludes published prereleases."
                ),
                "R Check again",
            ),
            Phase::Available(version) => {
                let (method, button) = match self.channel {
                    Some(Channel::Arch) => (
                        "Arch Linux · pacman will ask for approval.\nUpdates /usr/bin. Playback will stop.",
                        "Y Update",
                    ),
                    Some(Channel::Home) => (
                        "Home install · replaces both programs.\nPlayback will stop. Rustune will reopen.",
                        "Y Update",
                    ),
                    _ => (
                        "Manual build. Use your original installer.\ngithub.com/w3ziqv/rustune/releases",
                        "R Check again",
                    ),
                };
                (
                    format!(
                        "{installed}  →  {version}\nGitHub · w3ziqv/rustune · includes prereleases\n\n{method}"
                    ),
                    button,
                )
            }
            Phase::Downloading => (
                "Downloading and verifying SHA-256…\n\nEsc cancels before installation.".into(),
                "",
            ),
            Phase::Failed(msg) => (msg.to_string(), "R Retry"),
        };
        if !large_enough(f.area()) {
            f.render_widget(Paragraph::new("Enlarge terminal\nEsc closes"), body);
            return;
        }
        f.render_widget(
            Paragraph::new(text)
                .wrap(Wrap { trim: false })
                .style(Style::default().fg(p.fg)),
            body,
        );
        if !button.is_empty() {
            f.render_widget(
                Paragraph::new(button)
                    .centered()
                    .style(Style::default().bg(p.accent).fg(p.bg).bold()),
                yes,
            );
        }
        f.render_widget(
            Paragraph::new(if matches!(self.phase, Phase::Downloading) {
                "Esc Cancel"
            } else {
                "Esc Close"
            })
            .centered()
            .style(Style::default().bg(p.panel).fg(p.fg)),
            no,
        );
    }
}
pub(super) fn large_enough(r: Rect) -> bool {
    r.width >= 50 && r.height >= 12
}
fn areas(window: Rect) -> [Rect; 3] {
    let area = scroll::centered(window, 64, 12).inner(ratatui::layout::Margin::new(2, 2));
    let [body, buttons] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    let [yes, _, no] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(buttons);
    [body, yes, no]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_visible_confirmed_offer_downloads_and_cancel_invalidates_late_replies() {
        let mut u = Updates {
            phase: Phase::Available("0.9.1".into()),
            channel: Some(Channel::Arch),
            ..Default::default()
        };
        let window = Rect::new(0, 0, 84, 24);
        let (badge, _) = u.badge(window).unwrap();
        let click = MouseEventKind::Down(MouseButton::Left);
        let point = Position::new(badge.x, badge.y);
        assert!(!u.mouse(window, point, click, true));
        assert!(u.mouse(window, point, click, false));
        assert!(u.open);
        u.key(KeyCode::Enter);
        assert!(u.next.is_none());
        let [_, yes, _] = areas(window);
        u.mouse(window, Position::new(yes.x, yes.y), click, false);
        assert!(matches!(u.next, Some(Job::Download(_))));
        u.key(KeyCode::Esc);
        let mut jobs = Jobs::new();
        let paths = Paths::discover().unwrap();
        u.start(&paths, &mut jobs);
        u.complete(0, Ok(Response::Checked(Some("1.0.0".into()))));
        assert!(!u.open && matches!(u.phase, Phase::Idle));
    }
    #[test]
    fn manual_install_never_offers_system_or_home_replacement() {
        let mut u = Updates {
            open: true,
            phase: Phase::Available("0.9.1".into()),
            channel: Some(Channel::Manual),
            ..Default::default()
        };
        u.key(KeyCode::Char('Y'));
        assert!(u.next.is_none());
    }
}
