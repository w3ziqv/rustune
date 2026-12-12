//! One bounded terminal probe, before the input reader is started.
//! No detached reader may survive a timeout and consume keyboard input.
use crate::{
    artwork,
    config::{ArtworkStyle, Config, PerformanceMode},
};
use nix::poll::{PollFd, PollFlags, poll};
use ratatui::layout::Size;
use ratatui_image::picker::{
    ProtocolType,
    cap_parser::{Parser, QueryStdioOptions, Response},
};
use std::{
    io::{Read, Write},
    os::fd::AsFd,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

#[derive(Default)]
pub(super) struct Graphics {
    protocol: Option<ProtocolType>,
    pub cell: (u16, u16),
    pub image_id: u32,
}
impl Graphics {
    /// The style is persisted by the service. Only this terminal knows
    /// which protocol and pixel geometry can be used in the current view.
    pub(super) fn resolve(
        &self,
        config: &Config,
        size: Size,
    ) -> Result<ProtocolType, &'static str> {
        use ProtocolType::{Halfblocks, Iterm2, Kitty};
        if config.artwork_style == ArtworkStyle::Pixelated {
            return Ok(Halfblocks);
        }
        let smooth = match self.protocol {
            Some(Kitty | Iterm2) if !artwork::fits_canvas(size, self.cell) => {
                Err("Invalid or oversized image area.")
            }
            Some(Kitty) if config.artwork_protocol != "iterm2" => Ok(Kitty),
            Some(Iterm2) if config.artwork_protocol != "kitty" => Ok(Iterm2),
            Some(Kitty | Iterm2) => Err("Protocol blocked by config."),
            _ => Err("Need Kitty/iTerm2 and cell size."),
        };
        match config.artwork_style {
            ArtworkStyle::Auto => Ok(smooth.unwrap_or(Halfblocks)),
            _ => smooth,
        }
    }

    pub(super) fn style_label(&self, config: &Config, size: Size) -> String {
        let style = config.artwork_style;
        let effective = if !config.artwork {
            "off"
        } else if config.performance == PerformanceMode::Minimal {
            "off (Minimal)"
        } else {
            match self.resolve(config, size) {
                Ok(ProtocolType::Kitty) => "Kitty",
                Ok(ProtocolType::Iterm2) => "iTerm2",
                Ok(ProtocolType::Halfblocks) if style == ArtworkStyle::Pixelated => {
                    return "Pixelated".into();
                }
                Ok(ProtocolType::Halfblocks) => "Halfblocks",
                _ => "unavailable",
            }
        };
        format!("{style:?} → {effective}")
    }

    fn response(&mut self, response: Response) -> bool {
        match response {
            Response::Kitty => self.protocol = Some(ProtocolType::Kitty),
            Response::CellSize(Some((w, h))) if (1..=64).contains(&w) && (1..=128).contains(&h) => {
                self.cell = (w, h)
            }
            Response::Status => return true,
            _ => {}
        }
        false
    }
    // Forward typing (including escape sequences) to the normal input parser.
    // Only the three kinds of reply requested below belong to this probe.
    fn probe_byte(&mut self, byte: u8, reply: &mut Vec<u8>, keys: &mut Vec<u8>) -> bool {
        if byte == 27 && !reply.starts_with(b"\x1b_Gi=31;") {
            keys.append(reply);
        }
        if reply.is_empty() && byte != 27 {
            keys.push(byte);
            return false;
        }
        reply.push(byte);
        let kitty = reply.starts_with(b"\x1b_Gi=31;");
        let cell = reply.starts_with(b"\x1b[6;");
        if (kitty && reply.ends_with(b"\x1b\\")) || (cell && byte == b't') || reply == b"\x1b[0n" {
            let mut parser = Parser::new();
            for byte in reply.drain(..) {
                for response in parser.push(char::from(byte)) {
                    if self.response(response) {
                        return true;
                    }
                }
            }
        } else if reply.len() >= 128
            || !(kitty
                || (cell && (byte.is_ascii_digit() || byte == b';'))
                || b"\x1b_Gi=31;".starts_with(reply)
                || b"\x1b[6;".starts_with(reply)
                || b"\x1b[0n".starts_with(reply))
        {
            keys.append(reply);
        }
        false
    }
    pub fn detect() -> (Self, Zeroizing<Vec<u8>>) {
        let mut graphics = Self {
            image_id: fastrand::u32(1..=u32::MAX),
            ..Self::default()
        };
        let mut keys = Zeroizing::new(Vec::new());
        // Multiplexer passthrough is deliberately not advertised without verification.
        if std::env::var_os("TMUX").is_some() || std::env::var_os("STY").is_some() {
            return (graphics, keys);
        }
        // WezTerm and Konsole may answer Kitty queries without supporting
        // the Unicode placeholders used by ratatui-image.
        let iterm = std::env::var("TERM_PROGRAM")
            .is_ok_and(|s| matches!(s.as_str(), "WezTerm" | "iTerm.app"))
            || std::env::var_os("KONSOLE_VERSION").is_some()
            || std::env::var_os("WEZTERM_EXECUTABLE").is_some();
        let mut blacklist_protocols = vec![ProtocolType::Sixel];
        if iterm {
            blacklist_protocols.push(ProtocolType::Kitty);
        }
        // Picker::from_query_stdio in 11.1.0 can leave a reader behind on
        // timeout. Use the same query/parser with one owner of stdin instead.
        let query = Parser::query(
            false,
            QueryStdioOptions {
                blacklist_protocols,
                ..Default::default()
            },
        );
        let mut output = std::io::stdout();
        if output
            .write_all(query.as_bytes())
            .and_then(|_| output.flush())
            .is_err()
        {
            return (graphics, keys);
        }
        let Ok(fd) = std::io::stdin().as_fd().try_clone_to_owned() else {
            return (graphics, keys);
        };
        // Poll and read the same unbuffered descriptor, leaving no bytes in Stdin.
        let mut input = std::fs::File::from(fd);
        let deadline = Instant::now() + Duration::from_millis(150);
        let mut reply = Zeroizing::new(Vec::new());
        let mut done = false;
        let mut bytes = Zeroizing::new([0; 512]);
        let mut remaining = 4096;
        while !done && Instant::now() < deadline && remaining > 0 {
            let mut fds = [PollFd::new(input.as_fd(), PollFlags::POLLIN)];
            let timeout = deadline
                .saturating_duration_since(Instant::now())
                .as_millis() as u16;
            if !matches!(poll(&mut fds, timeout), Ok(n) if n > 0) {
                break;
            }
            let limit = remaining.min(bytes.len());
            let Ok(n @ 1..) = input.read(&mut bytes[..limit]) else {
                break;
            };
            remaining -= n;
            for &byte in &bytes[..n] {
                if done {
                    keys.push(byte);
                } else {
                    done = graphics.probe_byte(byte, &mut reply, &mut keys);
                }
            }
        }
        keys.extend_from_slice(&reply);
        if !done || graphics.cell == (0, 0) {
            graphics.protocol = None;
        } else if iterm {
            graphics.protocol = Some(ProtocolType::Iterm2);
        }
        (graphics, keys)
    }
    pub fn clear(&self) {
        if self.protocol == Some(ProtocolType::Kitty) {
            let mut output = std::io::stdout();
            let _ = write!(output, "\x1b_Ga=d,d=I,i={},q=2;\x1b\\", self.image_id);
            let _ = output.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_image::picker::ProtocolType::{Halfblocks, Iterm2, Kitty};
    #[test]
    fn only_probe_replies_are_consumed() {
        let mut graphics = Graphics::default();
        let mut keys = vec![];
        let mut reply = vec![];
        let mut done = false;
        for &byte in b"7\x1b[A\x1b\x1b_Gi=31;OK\x1b\\a\x1b[6;20;10t\x1b[0n" {
            done = graphics.probe_byte(byte, &mut reply, &mut keys);
        }
        assert!(done);
        assert!(reply.is_empty());
        assert_eq!(keys, b"7\x1b[A\x1ba");
        assert_eq!(graphics.protocol, Some(ProtocolType::Kitty));
        assert_eq!(graphics.cell, (10, 20));
    }
    #[test]
    fn geometry_is_required_and_bounded() {
        let mut g = Graphics::default();
        g.response(Response::CellSize(Some((0, 20))));
        assert_eq!(g.cell, (0, 0));
        g.response(Response::CellSize(Some((10, 20))));
        g.response(Response::Kitty);
        assert_eq!(g.cell, (10, 20));
        assert_eq!(g.protocol, Some(ProtocolType::Kitty));
        g.response(Response::CellSize(Some((1000, 2000))));
        assert_eq!(g.cell, (10, 20));
    }

    #[test]
    fn auto_is_session_local_and_respects_limits_and_explicit_choices() {
        let size = Size::new(40, 20);
        let mut cfg = Config::default();
        for protocol in [Some(Kitty), None, Some(Iterm2), Some(Kitty)] {
            let g = Graphics {
                protocol,
                cell: (10, 20),
                ..Default::default()
            };
            assert_eq!(g.resolve(&cfg, size), Ok(protocol.unwrap_or(Halfblocks)));
        }
        let mut g = Graphics {
            protocol: Some(Kitty),
            ..Default::default()
        };
        assert_eq!(g.resolve(&cfg, size), Ok(Halfblocks));
        g.cell = (64, 128);
        assert_eq!(g.resolve(&cfg, size), Ok(Halfblocks));
        g.cell = (10, 20);
        cfg.artwork_protocol = "iterm2".into();
        assert_eq!(g.resolve(&cfg, size), Ok(Halfblocks));
        cfg.artwork_style = ArtworkStyle::Smooth;
        assert!(g.resolve(&cfg, size).is_err());
        cfg.artwork_protocol = "auto".into();
        assert_eq!(g.resolve(&cfg, size), Ok(Kitty));
        cfg.artwork_style = ArtworkStyle::Pixelated;
        assert_eq!(g.resolve(&cfg, size), Ok(Halfblocks));
    }
}
