use anyhow::{Context, Result};
use rustune::{
    config::Paths,
    ipc::{self, Request},
    model::{PlaybackPhase, Track},
    service::Reply,
};
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::time::Duration;
use tokio::{
    net::UnixStream,
    time::{sleep, timeout},
};

#[derive(Deserialize)]
struct Snapshot {
    current_entry_id: Option<u64>,
    playback: Player,
}

#[derive(Deserialize)]
struct Player {
    phase: PlaybackPhase,
    track: Option<Track>,
}

#[derive(Serialize, PartialEq)]
struct Now {
    phase: PlaybackPhase,
    entry_id: Option<u64>,
    artist: Option<String>,
    title: Option<String>,
    album: Option<String>,
}

impl From<Snapshot> for Now {
    fn from(snapshot: Snapshot) -> Self {
        let (artist, title, album) = match snapshot.playback.track {
            Some(track) => (Some(track.artist), Some(track.title), Some(track.album)),
            None => (None, None, None),
        };
        Self {
            phase: snapshot.playback.phase,
            entry_id: snapshot.current_entry_id,
            artist,
            title,
            album,
        }
    }
}

impl Now {
    fn line(&self, json: bool) -> Result<String> {
        if json {
            return Ok(serde_json::to_string(self)?);
        }
        let mut line = format!("{:?}", self.phase);
        let mut separator = ": ";
        for field in [&self.artist, &self.title].into_iter().flatten() {
            let clean = field.replace(
                |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'),
                " ",
            );
            if !clean.trim().is_empty() {
                line.push_str(separator);
                line.push_str(clean.trim());
                separator = " - ";
            }
        }
        Ok(line)
    }
}

async fn read_update(stream: &mut UnixStream) -> Result<Now> {
    let frame = ipc::read_frame(stream)
        .await
        .context("Rustune service disconnected")?;
    let reply: Reply = serde_json::from_slice(&frame)?;
    Ok(Now::from(serde_json::from_value::<Snapshot>(
        reply.value()?,
    )?))
}

async fn connect(paths: &Paths, watch: bool) -> Result<(UnixStream, Now)> {
    let mut stream = UnixStream::connect(paths.socket())
        .await
        .context("Rustune service is not running or is unreachable. Start rustune first")?;
    let request = if watch {
        Request::Subscribe
    } else {
        Request::Status
    };
    ipc::write_frame(&mut stream, &request).await?;
    let first = read_update(&mut stream).await?;
    Ok((stream, first))
}

async fn next_update(paths: &Paths, stream: &mut Option<UnixStream>, watch: bool) -> Result<Now> {
    if let Some(client) = stream {
        return read_update(client).await;
    }
    // Only the handshake has a deadline. Idle sessions may be silent indefinitely.
    let (client, first) = timeout(Duration::from_secs(5), connect(paths, watch))
        .await
        .context("No status from Rustune within five seconds")??;
    *stream = Some(client);
    Ok(first)
}

fn disconnected(json: bool) -> String {
    if json {
        serde_json::json!({
            "phase":"disconnected", "entry_id":null, "artist":null, "title":null, "album":null
        })
        .to_string()
    } else {
        "Disconnected".into()
    }
}

pub async fn run(paths: &Paths, json: bool, watch: bool, reconnect: bool) -> Result<()> {
    let mut stream = None;
    let mut previous = None;
    let mut offline = false;
    loop {
        if offline {
            sleep(Duration::from_secs(2)).await;
        }
        let line = match next_update(paths, &mut stream, watch).await {
            Ok(current) => {
                if previous.as_ref() == Some(&current) {
                    continue;
                }
                let line = current.line(json)?;
                previous = Some(current);
                offline = false;
                line
            }
            Err(_) if reconnect => {
                stream = None;
                previous = None;
                if offline {
                    continue;
                }
                offline = true;
                disconnected(json)
            }
            Err(error) => return Err(error),
        };
        if let Err(error) = writeln!(io::stdout().lock(), "{line}") {
            if error.kind() == io::ErrorKind::BrokenPipe {
                return Ok(());
            }
            return Err(error.into());
        }
        if !watch {
            return Ok(());
        }
    }
}
