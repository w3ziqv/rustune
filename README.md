<div align="center">

# Rustune

**Apple Music, in your terminal.**

A native Linux player written in Rust. Graphite panels, one accent, and a small set of views that stay out of the way of your music.

[Install](#installation) · [Screenshots](#screenshots) · [Settings](docs/configuration.md) · [Keys](#keys) · [Resource usage](#resource-usage) · [Changelog](CHANGELOG.md)

</div>

## Features

- **Native playback.** A separate audio helper handles the local CDM, AAC decoding and ALSA/PipeWire output. No browser process or Music Assistant runtime.
- **Find your music.** Search songs, albums and artists, open complete albums, and browse your library and playlists. Search is the starting view.
- **A useful queue.** Play next, append, reorder, remove, shuffle, repeat and undo. Duplicate songs retain distinct queue identities; saved queues do not start playing by themselves.
- **Lyrics on their own.** Open a dedicated Lyrics view, follow the current verse or scroll at your own pace. Preview another song's lyrics without interrupting playback.
- **Your choice of cover.** Keep the pixelated terminal look or switch to a regular image in a compatible Kitty/iTerm2 terminal. One setting applies everywhere. Unsupported terminals explain the limitation; they do not silently substitute pixels.
- **Settings that do something.** Themes, artwork, lyrics, resource profiles, local token storage and a real ten-band equalizer. Audio information describes the actual backend; unavailable quality modes are not pretend controls.
- **Keyboard and mouse.** Scroll the panel under the pointer. Click a song to open Song Actions and scroll over the menu to choose an option. Scroll over the exposed song list to close the menu and move the list in one step. The selection stays put. If it scrolls out of view, press Enter to bring it back, then Enter again for actions. Set `mouse = false` in the config to disable mouse input. Help shows your current bindings.
- **Bounded background work.** Lazy artwork, one source image and one rendered cover, cached lyric wrapping, bounded result pages and redraws when visible state changes.

Rustune is experimental. A saved token means **saved locally**, not authenticated. Playback requires an active Apple Music subscription, accepted user credentials and a compatible proprietary CDM installed privately. A Music User Token alone is not a playback engine.

## Screenshots

![Now Playing with a smooth cover in Kitty](docs/screenshots/smooth-now-playing.png)

![Search in a live Kitty terminal](docs/screenshots/search.png)

<details><summary>Settings</summary>

![Settings during native playback](docs/screenshots/settings.png)

</details>

Screenshots and their validation context are recorded in the [v0.3 screenshot report](docs/validation/2026-11-15-clean-tui.md). The layout is inspired by [Yami](https://github.com/Trendorin/yami); Rustune remains a terminal application.

## Installation

Install the v0.7.0 release on x86_64 GNU/Linux with glibc 2.39 or newer.
The command needs Bash, curl and Python 3.

```bash
bash -c 'set -eu
work=$(mktemp -d)
cleanup() { rm -f -- "$work/install.py"; rmdir -- "$work"; }
trap cleanup EXIT
curl --disable --fail --silent --show-error --location --proto "=https" --proto-redir "=https" --connect-timeout 15 --max-time 60 --max-filesize 65536 \
  https://raw.githubusercontent.com/w3ziqv/rustune/v0.7.0/scripts/install.py -o "$work/install.py"
python3 "$work/install.py"'
```

The installer verifies the release archive and installs both executables in
`~/.local/bin`. Run `~/.local/bin/rustune doctor` to check the installed pair.
For runtime dependencies, manual-install migration and builds from source, see
the [installation guide](docs/installation.md). Source builds use a separate
prefix so they can coexist with the managed pair.

Place your compatible signed CDM at `~/.cache/rustune/drm/libwidevinecdm.so`, with directory mode `0700` and file mode `0600`. It is not redistributed. Enter your own Media User Token through the masked local prompt. Public application authorization is retrieved anonymously from Apple and cached privately; no signed-in browser session is read.

Upgrades preserve existing explicit theme preferences, credentials and queue data. New installations use Graphite. See [configuration](docs/configuration.md) for artwork migration and XDG paths.

## Keys

| Key | Action |
|---|---|
| `1`–`7` | Search, Library, Playlists, Queue, Now Playing, Lyrics, Settings |
| `/` | Edit a search; Tab/F2 changes category while typing |
| ↑ / ↓, `j` / `k` | Move through the focused list or scroll lyrics |
| Enter / → | Open a result or action; confirm a setting |
| Esc / ← | Return to the previous view, then navigation |
| Tab | Switch navigation/content/player focus |
| Space, `n`, `p` | Play/pause, next, previous |
| `+`, `-`, `m` | Volume up/down, mute |
| Alt-← / Alt-→ | Seek when supported by the active backend |
| `l`, `f`, `R` | Preview lyrics, follow current verse, reload lyrics/retry a failed page |
| `e`, `,`, `?` | Equalizer in Settings, Settings, Help |
| `L` / `:login` | Save a token with masked feedback |
| PgUp / PgDn | Change result or queue page |
| `J` / `K`, Delete | Move/remove a queue occurrence |
| `u` / `:undo` | Undo the last supported queue replacement/clear |
| `q`, Ctrl-C | Quit |

These are defaults; Help reflects remapped keys. Numeric destinations changed from earlier versions: Queue is now `4`, Now Playing `5`, and Lyrics `6`. Playlist account writes still require explicit actions and confirmation: see [playlist controls](docs/playlists.md).

## Now playing in a terminal

With Rustune running, type `rustune now` in another terminal. A paused track
looks like `Paused: Björk - Jóga`. An empty player prints `Stopped`.

Use `rustune now --watch` for a status bar. It prints the current line right
away, then updates when the playback state, queue entry or track details
change. Two copies of the same song get separate updates. The playback clock
can tick without printing another line.

For scripts, `rustune now --json` prints one object. Combine both flags for
one JSON object per update.

```json
{"phase":"paused","entry_id":42,"artist":"Björk","title":"Jóga","album":"Homogenic"}
```

The phase is `stopped`, `preparing`, `playing`, `paused`, `ended` or `failed`.
The entry ID and track fields can be `null`. A stopped player can still have
a selected song. Use `rustune status` for position and duration.

`now` never starts the service. It exits with an error if the service is
unavailable or the subscription breaks.

## Desktop playback controls

MPRIS Stop releases the audio helper. Play restarts the selected song at zero.
Next and Previous keep the player paused or stopped when changing songs.
In the TUI, Previous still restarts the current song after three seconds.
MPRIS Seeked reports the position confirmed by the active helper, including
short and paused seeks. SetPosition uses the queue occurrence ID in Metadata.

## Settings

**Settings → Pixelated artwork** switches between halfblocks and regular images. **Show artwork** disables images entirely. Minimal mode also disables cover loading. Regular images require a supported terminal protocol and detected cell geometry; Sixel and unverified multiplexer passthrough are unavailable.

**Settings → Equalizer** contains presets, preamp and ten frequency bands. Bypass preserves gains; requested and applied settings are distinguished. **Audio information** (`:audio`) reports decoder-provided codec, sample rate and channels. A target bitrate is labeled as reported. Source bit depth remains unknown; lossless, crossfade and gapless guarantees are unavailable.

Missing, instrumental and failed lyric lookups have separate states. Coverage varies.

## Privacy

When lyrics are enabled, Rustune sends the song title, artist, and, when
available, album and duration to `lrclib.net` over HTTPS. These requests
carry no Apple credentials. Set `lyrics = false` in the [configuration](docs/configuration.md)
to disable them.

Desktop controls use MPRIS, which exposes metadata for the current song to
clients on your local D-Bus session.

## Resource usage

Measurements include the TUI, service and audio/CDM helper; the terminal renderer is accounted for separately when testing regular images. RSS counts shared mappings more than once; PSS is the primary physical-memory comparison.

| Balanced profile, three runs | Pre-redesign mean PSS | v0.3 mean PSS |
|---|---:|---:|
| Idle, Search open | 7.87 MiB | 8.39 MiB |
| Playback, pixelated cover with repeated resizes | 133.77 MiB | 132.20 MiB |
| Playback, artwork off | 131.52 MiB | 131.27 MiB |

Regular images in Kitty averaged 136.37 MiB native PSS on this machine. The terminal process adds its own memory cost.

See the [v0.3 before/after measurements](docs/validation/2026-11-15-clean-tui.md) and [methodology and historical results](docs/benchmarking.md). Measurements are observations on one machine, not a promised memory ceiling. An idle TUI figure does not describe active DRM playback.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Unit tests, public network tests, PTY checks and subscribed live playback are reported separately. See [validation](docs/validation.md), [architecture](docs/architecture.md) and [contributing](CONTRIBUTING.md).

MIT licensed. Credentials, private caches and the proprietary CDM stay local.
