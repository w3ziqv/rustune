#![cfg_attr(not(target_os = "linux"), allow(unused))]
#[cfg(not(target_os = "linux"))]
compile_error!("Rustune supports Linux exclusively");
mod now;
mod playlist_cli;
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use rustune::{
    config::{Config, Paths},
    ipc::{self, Request},
    service::Status,
};
use std::{
    process::Stdio,
    time::{Duration, Instant},
};

#[derive(Parser)]
#[command(
    version,
    about = "A native Linux terminal controller for Apple Music (experimental)"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}
#[derive(Subcommand)]
enum Commands {
    #[command(hide = true)]
    AudioWorker,
    /// Check local token storage and playback prerequisites
    Doctor {
        /// Print the diagnostic report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Measure application RSS, PSS and sampled CPU as JSON
    Stats {
        #[arg(long, default_value_t = 1)]
        seconds: u64,
    },
    /// Measure process launch, row formatting, and a live service interval
    Benchmark {
        #[arg(long, default_value_t = 5)]
        seconds: u64,
    },
    /// Run the private playback service in the foreground
    Daemon,
    /// Enter a Music User Token with masked feedback and store it privately
    Login,
    /// Remove the saved local Music User Token
    Logout,
    /// Show the selected track and playback state without starting the service
    Now {
        /// Print one JSON object per update
        #[arg(long)]
        json: bool,
        /// Follow track and playback state changes until disconnected
        #[arg(long)]
        watch: bool,
        /// Clear stale metadata and retry every two seconds when the service is offline
        #[arg(long, requires = "watch")]
        reconnect: bool,
    },
    /// Print current service state as JSON
    Status,
    /// Send a terminal/SSH control: play, pause, toggle, next, previous, mute, seek, volume, shuffle, repeat, sleep, clear, stop, shutdown, cancel, retry, recover-state
    Ctl {
        action: String,
        /// For sleep, use 5m or 30s. Bare numbers are seconds. Zero cancels.
        value: Option<String>,
    },
    /// Complete album operation: play, shuffle, next or append (play replaces queue)
    Album {
        id: String,
        #[arg(long, default_value = "play")]
        action: String,
        #[arg(long, default_value = "music")]
        provider: String,
        #[arg(long)]
        storefront: Option<String>,
        #[arg(long)]
        key: Option<String>,
        #[arg(long)]
        revision: Option<u64>,
        #[arg(long)]
        start_song: Option<String>,
    },
    /// Browse, play and explicitly write Apple Music library playlists
    Playlist {
        #[command(subcommand)]
        command: playlist_cli::PlaylistCommand,
    },
    /// Queue occurrence operation: list, play, remove, up, down, clear-upcoming, undo
    Queue {
        action: String,
        /// Queue entry ID, or a zero-based offset for list
        entry_id: Option<u64>,
        #[arg(long)]
        revision: Option<u64>,
        #[arg(long)]
        key: Option<String>,
    },
    /// Single catalog song: play (replaces queue), next or append
    Song {
        id: String,
        #[arg(long, default_value = "play")]
        action: String,
        #[arg(long)]
        key: Option<String>,
        #[arg(long)]
        revision: Option<u64>,
    },
    /// Search the public Apple catalog (songs, albums or artists; no token required)
    Search {
        term: String,
        #[arg(long, default_value = "songs")]
        kind: String,
    },
    /// Browse library, albums, artists, playlists or recent
    Browse {
        #[arg(default_value = "library")]
        kind: String,
    },
    /// Write a default config if none exists
    Init,
    /// Render a real UI screen to plain text (for documentation/terminal checks)
    Render {
        #[arg(long, default_value_t = 100)]
        width: u16,
        #[arg(long, default_value_t = 30)]
        height: u16,
        #[arg(long, default_value_t = 0)]
        screen: usize,
    },
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let paths = Paths::discover()?;
    let command = match cli.command {
        Some(Commands::Now {
            json,
            watch,
            reconnect,
        }) => return now::run(&paths, json, watch, reconnect).await,
        Some(Commands::Doctor { json }) => return doctor(&paths, json).await,
        Some(Commands::Logout) => {
            rustune::auth::remove_user_token(&paths)?;
            println!(
                "Local Music User Token removed. Apple account authorization was not changed."
            );
            return Ok(());
        }
        other => other,
    };
    let config = Config::load(&paths)?;
    match command {
        Some(Commands::AudioWorker) => rustune::backend::worker::run(&paths).await?,
        Some(Commands::Login) => rustune::auth::prompt_login(&paths)?,
        Some(Commands::Stats { seconds }) => {
            anyhow::ensure!((1..=60).contains(&seconds), "seconds must be 1..60");
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &rustune::metrics::sample(&paths, Duration::from_secs(seconds)).await
                )?
            );
        }
        Some(Commands::Benchmark { seconds }) => benchmark(&paths, seconds).await?,
        Some(Commands::Daemon) => {
            if config.logging {
                tracing_subscriber::fmt()
                    .with_target(false)
                    .with_writer(std::io::stderr)
                    .init();
            }
            rustune::service::run(config, paths).await?;
        }
        Some(Commands::Init) => {
            paths.init()?;
            let p = paths.config.join("config.toml");
            anyhow::ensure!(!p.exists(), "config already exists; preserved");
            config.save(&paths)?;
            println!("Created {}", p.display());
        }
        Some(Commands::Render {
            width,
            height,
            screen,
        }) => {
            anyhow::ensure!(
                width <= 500 && height <= 200,
                "render size limit is 500x200"
            );
            let mut app = rustune::ui::App::new(config);
            app.screen = rustune::ui::Screen::MAIN[screen.min(rustune::ui::SCREENS.len() - 1)];
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height))?;
            terminal.draw(|f| app.render(f))?;
            let b = terminal.backend().buffer();
            for y in 0..height {
                let line: String = (0..width).map(|x| b[(x, y)].symbol()).collect();
                println!("{}", line.trim_end());
            }
        }
        command => {
            let mut child = ensure_service(&paths).await?;
            if let Some(command) = command {
                let request = match command {
                    Commands::Status => Request::Status,
                    Commands::Album {
                        id,
                        action,
                        provider,
                        storefront,
                        key,
                        revision,
                        start_song,
                    } => {
                        let revision = match revision {
                            Some(r) => r,
                            None => {
                                serde_json::from_value::<Status>(
                                    ipc::request(&paths, &Request::Status).await?,
                                )?
                                .queue_revision
                            }
                        };
                        let action = match action.as_str() {
                            "play" => ipc::AlbumAction::Play {
                                start_song,
                                shuffle: false,
                            },
                            "shuffle" => ipc::AlbumAction::Play {
                                start_song,
                                shuffle: true,
                            },
                            "next" => ipc::AlbumAction::PlayNext,
                            "append" => ipc::AlbumAction::Append,
                            _ => anyhow::bail!("Use play, shuffle, next or append"),
                        };
                        Request::Album {
                            key: key.unwrap_or_else(ipc::operation_key),
                            revision,
                            album: rustune::catalog::album::AlbumRef {
                                id,
                                provider,
                                storefront: storefront
                                    .unwrap_or(config.catalog_country.to_ascii_lowercase()),
                                title: "Album".into(),
                            },
                            action,
                        }
                    }
                    Commands::Playlist { command } => {
                        let status: Status =
                            serde_json::from_value(ipc::request(&paths, &Request::Status).await?)?;
                        let request = command.request(
                            status.queue_revision,
                            &config.catalog_country,
                            status.account_generation,
                        )?;
                        if matches!(request, Request::Status) {
                            println!("{}", serde_json::to_string_pretty(&status.playlist_write)?);
                            return Ok(());
                        }
                        request
                    }
                    Commands::Queue {
                        action,
                        entry_id,
                        revision,
                        key,
                    } => {
                        let revision = match revision {
                            Some(r) => r,
                            None => {
                                serde_json::from_value::<Status>(
                                    ipc::request(&paths, &Request::Status).await?,
                                )?
                                .queue_revision
                            }
                        };
                        let id = || {
                            entry_id.context(
                                "This action requires a queue entry ID (run rustune queue list)",
                            )
                        };
                        let action = match action.as_str() {
                            "play" => ipc::QueueAction::PlayEntry { entry_id: id()? },
                            "remove" => ipc::QueueAction::RemoveAndAdvance { entry_id: id()? },
                            "up" => ipc::QueueAction::MoveBy {
                                entry_id: id()?,
                                delta: -1,
                            },
                            "down" => ipc::QueueAction::MoveBy {
                                entry_id: id()?,
                                delta: 1,
                            },
                            "clear-upcoming" => ipc::QueueAction::ClearUpcoming,
                            "undo" => ipc::QueueAction::Undo,
                            "list" => {
                                println!(
                                    "{}",
                                    serde_json::to_string_pretty(
                                        &ipc::request(
                                            &paths,
                                            &Request::QueuePage {
                                                offset: entry_id.unwrap_or(0) as usize,
                                                annotated: false,
                                            }
                                        )
                                        .await?
                                    )?
                                );
                                return Ok(());
                            }
                            _ => anyhow::bail!(
                                "Use list, play, remove, up, down, clear-upcoming or undo"
                            ),
                        };
                        Request::QueueAction {
                            key: key.unwrap_or_else(ipc::operation_key),
                            revision,
                            action,
                        }
                    }
                    Commands::Song {
                        id,
                        action,
                        key,
                        revision,
                    } => {
                        let revision = match revision {
                            Some(r) => r,
                            None => {
                                serde_json::from_value::<Status>(
                                    ipc::request(&paths, &Request::Status).await?,
                                )?
                                .queue_revision
                            }
                        };
                        let track = rustune::model::Track {
                            id,
                            kind: "songs".into(),
                            ..rustune::model::Track::default()
                        };
                        let context = rustune::queue::QueueContext::single();
                        let action = match action.as_str() {
                            "play" => ipc::QueueAction::PlayContext {
                                tracks: vec![track],
                                context,
                                start: 0,
                                shuffle: false,
                            },
                            "next" => ipc::QueueAction::PlayNext {
                                tracks: vec![track],
                                context,
                            },
                            "append" => ipc::QueueAction::Append {
                                tracks: vec![track],
                                context,
                            },
                            _ => anyhow::bail!("Use play, next or append"),
                        };
                        Request::QueueAction {
                            key: key.unwrap_or_else(ipc::operation_key),
                            revision,
                            action,
                        }
                    }
                    Commands::Ctl { action, value } => control(&action, value.as_deref())?,
                    Commands::Search { term, kind } => Request::Browse {
                        kind: format!("search:{kind}"),
                        term,
                        next: None,
                    },
                    Commands::Browse { kind } => Request::Browse {
                        kind,
                        term: String::new(),
                        next: None,
                    },
                    _ => unreachable!("handled above"),
                };
                println!(
                    "{}",
                    serde_json::to_string_pretty(&ipc::request(&paths, &request).await?)?
                );
            } else {
                let result = rustune::ui::run(config.clone(), paths.clone()).await;
                let updating = matches!(&result, Ok(Some(_)));
                if updating || (child.is_some() && !config.daemon) {
                    let _ = ipc::request(&paths, &Request::Stop).await;
                    if let Some(c) = child.as_mut() {
                        let _ = tokio::time::timeout(Duration::from_secs(5), c.wait()).await;
                    }
                }
                if let Some(package) = result? {
                    // Also wait for a separately started service to release its socket.
                    for _ in 0..100 {
                        if !paths.socket().exists() {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                    anyhow::ensure!(
                        !paths.socket().exists(),
                        "Stop the Rustune service and retry"
                    );
                    package.activate()?;
                }
            }
        }
    }
    Ok(())
}
fn control(action: &str, value: Option<&str>) -> Result<Request> {
    let number = || {
        value
            .context("this action needs a numeric value")?
            .parse::<f64>()
            .context("invalid number")
    };
    Ok(match action {
        "play" => Request::Play,
        "pause" => Request::Pause,
        "toggle" => Request::Toggle,
        "next" => Request::Next,
        "previous" => Request::Previous,
        "mute" => Request::Mute,
        "shuffle" => Request::Shuffle,
        "repeat" => Request::Repeat,
        "stop" => Request::StopAudio,
        "shutdown" => Request::Shutdown,
        "cancel" => Request::CancelOperation(value.context("cancel requires operation ID")?.into()),
        "retry" => Request::RetryOperation,
        "playlist-retry" => Request::RetryPlaylistWrite,
        "recover-state" => Request::RecoverState,
        "clear" => Request::Clear,
        "seek" => Request::Seek(number()?),
        "volume" => Request::Volume(number()?),
        "sleep" => ipc::SleepUnit::Seconds.parse(value.unwrap_or_default())?,
        _ => anyhow::bail!("unknown control action; see rustune ctl --help"),
    })
}
async fn ensure_service(paths: &Paths) -> Result<Option<tokio::process::Child>> {
    if ipc::request(paths, &Request::Status).await.is_ok() {
        return Ok(None);
    }
    paths.init()?;
    let mut child = tokio::process::Command::new(std::env::current_exe()?)
        .arg("daemon")
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    for _ in 0..40 {
        if ipc::request(paths, &Request::Status).await.is_ok() {
            return Ok(Some(child));
        }
        if let Some(s) = child.try_wait()? {
            anyhow::bail!("service exited ({s}); run rustune daemon to see the error");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let _ = child.kill().await;
    anyhow::bail!("service failed to start; run rustune daemon for diagnostics")
}
async fn doctor(paths: &Paths, json: bool) -> Result<()> {
    let report = rustune::diagnostics::inspect(paths).await;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    println!(
        "Rustune {} · Linux {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH
    );
    for line in report.checks() {
        println!("{line}");
    }
    println!("{}", report.source_quality());
    for step in report.next_steps() {
        println!("• {step}");
    }
    Ok(())
}
async fn benchmark(paths: &Paths, seconds: u64) -> Result<()> {
    anyhow::ensure!((1..=3600).contains(&seconds), "seconds must be 1..3600");
    let binary = std::env::current_exe()?;
    let mut launches = Vec::new();
    for _ in 0..11 {
        let t = Instant::now();
        let s = tokio::process::Command::new(&binary)
            .arg("--version")
            .stdout(Stdio::null())
            .status()
            .await?;
        anyhow::ensure!(s.success(), "launch benchmark failed");
        launches.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let tracks: Vec<_> = (0..10_000)
        .map(|i| format!("Track {i} — Artist {i}"))
        .collect();
    let mut measured = Vec::new();
    for visible in [false, true] {
        let t = Instant::now();
        for _ in 0..1000 {
            let range = if visible {
                rustune::ui::visible_range(9000, tracks.len(), 20)
            } else {
                0..tracks.len()
            };
            let rows: Vec<_> = range.map(|i| format!("{} {}", i, tracks[i])).collect();
            std::hint::black_box(rows);
        }
        measured.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let before = rustune::metrics::sample(paths, Duration::from_millis(250)).await;
    let report = rustune::metrics::sample(paths, Duration::from_secs(seconds)).await;
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "launch_first_ms":launches[0],"launch_warm_mean_ms":launches[1..].iter().sum::<f64>()/10.0,
            "cold_start_note":"first launch does not evict Linux page cache; true cold startup is not established",
            "row_formatting_1000_iterations_all_10000_ms":measured[0],"row_formatting_1000_iterations_visible_20_ms":measured[1],
            "row_formatting_note":"synthetic list formatting comparison; not streaming latency or end-to-end navigation latency",
            "initial_total_pss_kib":before.total.pss_kib,"final_measurement":report,
            "playback_verified":false,"active_playback_ram":"unavailable unless you start real playback before benchmarking",
            "long_session_note":"use --seconds 3600 during actual playback; authentication/DRM requires a signed-in subscribed account"
        }))?
    );
    Ok(())
}

#[cfg(test)]
mod playlist_cli_tests {
    use super::*;
    #[test]
    fn playlist_cli_has_explicit_account_writes_and_source_positions() {
        let parse = |args: &[&str]| {
            let cli = Cli::try_parse_from(args).unwrap();
            let Some(Commands::Playlist { command }) = cli.command else {
                panic!("playlist command")
            };
            command.request(42, "PL", Some(42)).unwrap()
        };
        for args in [
            vec!["create", "Mix", "--dry-run"],
            vec!["save", "Mix", "--dry-run"],
            vec!["add", "p.fixture", "--song", "123", "--dry-run"],
            vec!["add", "p.fixture", "--entry-id", "7", "--dry-run"],
        ] {
            let args = [&["rustune", "playlist"][..], &args].concat();
            assert!(matches!(parse(&args), Request::PreviewPlaylistWrite { .. }));
        }
        assert!(matches!(
            parse(&["rustune", "playlist", "status"]),
            Request::Status
        ));
        assert!(matches!(
            parse(&["rustune", "playlist", "create", "Synthetic"]),
            Request::PlaylistWrite {
                source: ipc::PlaylistWriteSource::Empty,
                account_generation: Some(42),
                ..
            }
        ));
        assert!(matches!(
            parse(&["rustune", "playlist", "save", "Synthetic"]),
            Request::PlaylistWrite {
                source: ipc::PlaylistWriteSource::Queue { revision: 42 },
                ..
            }
        ));
        assert!(matches!(
            parse(&[
                "rustune",
                "playlist",
                "play",
                "p.fixture",
                "--from-position",
                "26"
            ]),
            Request::Playlist {
                action: ipc::ContextAction::PlayFromPosition {
                    source_index: 26,
                    ..
                },
                ..
            }
        ));
        assert!(
            Cli::try_parse_from([
                "rustune",
                "playlist",
                "add",
                "p.fixture",
                "--song",
                "1",
                "--entry-id",
                "2"
            ])
            .is_err()
        );
    }
}

#[test]
fn sleep_control_uses_seconds_unless_qualified() {
    for (input, expected) in [
        ("5", 5),
        ("5m", 300),
        ("30s", 30),
        ("0m", 0),
        ("1440m", 86400),
    ] {
        assert!(matches!(control("sleep",Some(input)), Ok(Request::Sleep(n)) if n == expected));
    }
    for input in [
        "",
        "m",
        "1.5m",
        "5ms",
        "-1",
        "1441m",
        "86401s",
        "18446744073709551615m",
    ] {
        assert!(control("sleep", Some(input)).is_err(), "{input}");
    }
}
