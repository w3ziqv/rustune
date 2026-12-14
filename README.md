<div align="center">

# Rustune · Apple Music for Linux

A native terminal player built with Rust and Ratatui.

[Install](#installation) · [Set up playback](#playback) · [Keys](#keys) · [Settings](#settings) · [Changelog](CHANGELOG.md)

<img src="docs/screenshots/rustune-readme.gif" width="960" alt="Moving Space Song up in the queue, removing it, undoing the removal and previewing themes in Rustune.">

[Watch the 1080p demo](docs/screenshots/rustune-readme.mp4) · Sample queue from the public catalog · Playback stopped

**v0.9.0 prerelease candidate** · [Published builds](https://github.com/w3ziqv/rustune/releases) · [Static screenshots](#screenshots) · [MIT license](LICENSE)

</div>

**Browse without signing in.** Search the Apple Music catalog by song, album or artist and build a queue from the results.

**Play music natively.** Rustune uses a separate audio helper for AAC decoding and ALSA or PipeWire output. Playback requires an active Apple Music subscription, a valid Music User Token and a compatible Widevine CDM. No browser process is needed.

## Installation

The v0.9.0 download commands work once the [release assets](https://github.com/w3ziqv/rustune/releases) are public. Until then, use a verified local package, [build from source](docs/installation.md#build-from-source) or follow the [v0.8.0 instructions](https://github.com/w3ziqv/rustune/tree/v0.8.0#installation).

**Arch Linux x86_64** users can [install the binary package with pacman](docs/installation.md#arch-linux-x86_64).
Launch it with `/usr/bin/rustune` if an older home installation still comes first on your PATH. The package is called `rustune-applemusic-bin`. The AUR package `rustune-bin` is a different player.

The prebuilt release supports **x86_64 Linux with glibc 2.39 or newer**. Run the installer as your regular user with Bash, curl and Python 3.9+. To upgrade, quit Rustune and stop any running service with `rustune ctl shutdown`.

```bash
bash -c 'set -eu
work=$(mktemp -d)
cleanup() { rm -f -- "$work/install.py"; rmdir -- "$work"; }
trap cleanup EXIT
curl --disable --fail --silent --show-error --location --proto "=https" --proto-redir "=https" --connect-timeout 15 --max-time 60 --max-filesize 65536 \
  https://raw.githubusercontent.com/w3ziqv/rustune/v0.9.0/scripts/install.py -o "$work/install.py"
python3 "$work/install.py"'
```

The [installer](scripts/install.py) checks the archive’s SHA-256 digest and installs `rustune` and `rustune-audio` together in `~/.local/bin`. For dependencies, migration or a source build, see the [installation guide](docs/installation.md).

```sh
~/.local/bin/rustune
```

**Try the demo yourself.** Press <kbd>/</kbd> to search for songs. Use <kbd>a</kbd> on a few results to build a queue, then press <kbd>4</kbd>. Select a song and use <kbd>K</kbd> to move it up or <kbd>J</kbd> to move it down. Press <kbd>Delete</kbd> to remove it and <kbd>u</kbd> to bring it back.

Type `:themes` to preview colors over the queue. Press <kbd>Enter</kbd> to save or <kbd>Esc</kbd> to keep your original theme.

## Updates

Type `:update` or click the **Update** badge. Review the version, then press
**Y** to download and verify the package. Managed home installs switch both
programs together. Arch packages use pacman and still require your approval.
The client checks GitHub Releases in the background on startup, caches successful
checks for a day and includes prereleases. [Update options and privacy](docs/installation.md#updates-inside-rustune).

## Playback

For the Arch package use `/usr/bin/rustune` in the following commands. For the home installer use the paths shown below.

1. Place your compatible, signed `libwidevinecdm.so` in `${XDG_CACHE_HOME:-$HOME/.cache}/rustune/drm/`. Use real directories owned by your user (`0700` for both `rustune` and `drm`) and a regular file (`0600`). See [migration instructions](docs/configuration.md#local-cdm-checks). The proprietary CDM is distributed separately.
2. Run `~/.local/bin/rustune login` and enter your Music User Token at the masked prompt. You can also press <kbd>L</kbd> in the app.
3. Run `~/.local/bin/rustune doctor` to check the local setup. Open Rustune, select a song, press <kbd>Enter</kbd> and choose **Play song** to replace the current queue.

**After an upgrade**, run `rustune doctor`. If the service version is older or unreported, close the TUI and stop the old daemon before reopening Rustune. [See how to switch installations](docs/installation.md#arch-linux-x86_64).

**If playback fails**, type `:audio` to inspect the helper and CDM checks. Saving a token only confirms local storage. Apple checks authorization when you request playback. If a local requirement is missing, Rustune keeps your queue and selection intact.

## Keys

Press <kbd>?</kbd> for your current bindings. Use the number keys to switch views.

<kbd>1</kbd> Search · <kbd>2</kbd> Library · <kbd>3</kbd> Playlists · <kbd>4</kbd> Queue · <kbd>5</kbd> Now Playing · <kbd>6</kbd> Lyrics · <kbd>7</kbd> Settings

| Action | Keys |
|---|---|
| Start a search | `/` |
| Change search category while typing | `Tab` or `F2` |
| Move up or down | `↑` `↓` or `k` `j` |
| Change pages | `PgUp` `PgDn` |
| Open or confirm | `Enter` or `→` |
| Go back | `Esc` or `←` |
| Cycle focus | `Tab` |
| Play or pause | `Space` |
| Next or previous track | `n` or `p` |
| Seek backward or forward | `Alt+←` or `Alt+→` |
| Adjust volume or mute | `+` `-` or `m` |
| Append a song result or play it next | `a` or `A` |
| Open search history | `:history` |
| Move a queued track | `J` `K` |
| Remove a queued track | `Delete` |
| Undo the last move, removal, replacement or clear | `u` |
| Preview lyrics, follow the verse or retry | `l`, `f` or `R` |
| Open equalizer or settings | `e` or `,` |
| Quit | `q` or `Ctrl+C` |

<details>
<summary>Queue, playlists and mouse controls</summary>

Press **a** on a song result to append it or **A** to play it next. **Enter** opens the menu. Inside an album or playlist, **a** opens actions for the whole collection.

**Play next** inserts a track after the current song and any earlier Play next requests. **Append to end** adds it at the back. Duplicate tracks stay independent, so you can move or delete one copy. Restoring a saved queue leaves playback stopped.

Library and playlist access require Apple authorization. The interface asks for confirmation before writing to your Apple Music account. Use `rustune playlist save 'Mix' --dry-run` to preview a queue export without sending it. Check the latest result with `:playlist-status` or `rustune playlist status`. If the result is uncertain, check Apple Music before starting another write. See [playlist controls](docs/playlists.md) and [queue details](docs/queue.md).

Scroll the panel under the pointer. Click a song to open its actions, then scroll inside the menu to choose an option. Scrolling over the exposed list closes the menu and moves the list without changing the selection. If the selection is off screen, press Enter to bring it back, then Enter again to open its actions. Set `mouse = false` to disable mouse input.

</details>

### Sleep timer

Use `:sleep 5m` in the player or `rustune ctl sleep 5m` in another
terminal. Both pause playback after five minutes. Use `30s` for thirty
seconds or `0` to cancel. The limit is 24 hours. Bare numbers still mean
minutes in the player and seconds in the CLI.

## Screenshots

<details>
<summary>Wide queue, compact queue and settings in v0.9.0</summary>

At 130 columns and 28 rows or more, the player stays visible while you browse. The bar marks the selected row. The diamond marks the current song while stopped, and the chevron marks the next song.

![Queue with album artwork, track titles, artists and durations](docs/screenshots/rustune-queue.png)

In an 80 × 24 terminal the list gets the full width. Press Esc to reach navigation from the list.

![Compact queue at 80 columns and 24 rows](docs/screenshots/rustune-compact.png)

![Settings with account, playback, appearance and diagnostic controls](docs/screenshots/rustune-settings.png)

These captures use Prism with playback stopped. Graphite is the default. The layout takes inspiration from [Yami](https://github.com/Trendorin/yami).

</details>

## Settings

Open Settings with `7`. New installs use Graphite. Upgrades preserve explicit theme choices, credentials and queue data.

- **Themes** opens with `:themes`. Preview Prism, Aurora, Ember, Glacier and Dusk with the arrow keys. Press Enter to save or Esc to go back. You can also click a palette to preview it and click it again to apply.
- **Account & privacy** includes [search history](docs/configuration.md#local-search-history). Type `:history` to reuse or remove a query. Turn off **Save public searches** to keep existing entries without recording new ones.
- [**Artwork style**](docs/configuration.md#album-covers) defaults to **Auto** for new profiles. It uses smooth covers in compatible terminals and Unicode half blocks elsewhere. Upgrades keep your previous style.
- **Lyrics** follow the current verse when timing is available. You can scroll manually or preview another song without interrupting playback. [Lyrics lookup](docs/lyrics.md) distinguishes instrumental tracks, missing lyrics and failed requests.
- **Equalizer** offers ten bands, a preamp and presets. Bypass keeps your gains. **Audio information** reports codec, sample rate and channel count from the decoder. A target bitrate does not establish source quality. Source bit depth is unknown, and Rustune makes no lossless or gapless playback guarantee.

See [configuration](docs/configuration.md) for themes, key remapping, resource profiles, artwork protocols and XDG paths.

## Now playing in a terminal

With Rustune running, try these commands in another terminal. They assume `~/.local/bin` is on your `PATH`.

```sh
rustune now                 # Print the current song once
rustune queue list          # Read the first page with queue entry IDs
rustune queue list 25       # Start at the 26th entry
rustune now --json          # Read a snapshot for a script
rustune now --watch         # Follow changes until disconnect
rustune now --json --watch  # Emit one JSON object per update
```

A paused track looks like `Paused: Björk - Jóga`. An empty player prints `Stopped`. Use `rustune now --json` for a single snapshot.

```json
{"phase":"paused","entry_id":42,"artist":"Björk","title":"Jóga","album":"Homogenic"}
```

<details>
<summary>Update behavior and desktop playback controls</summary>

`--watch` prints immediately, then updates on changes to playback state, queue entry or track details. Two copies of a song get separate updates. Clock ticks alone do not produce new lines.

The phase is `stopped`, `preparing`, `playing`, `paused`, `ended` or `failed`. Entry IDs and track fields can be `null`. A stopped player can still have a selected track. Use `rustune status` for position and duration. The `now` command never starts the service. By default it exits with an error if its connection is unavailable or breaks.

### Waybar

Add `custom/rustune` to your modules list and include this entry in the
Waybar configuration. Make sure Waybar can find `rustune` on its PATH.

```json
{
  "custom/rustune": {
    "exec": "rustune now --watch --reconnect",
    "escape": true,
    "max-length": 48
  }
}
```

With `--watch --reconnect`, Rustune prints `Disconnected` once while the
service is offline, then retries every two seconds. On reconnect the first
update always includes the current state, even for the same song. In JSON
mode the offline update has `"phase":"disconnected"` and all four other
fields are `null`.

### Desktop playback controls

MPRIS Stop releases the audio helper. Play restarts the selected song at zero. Next and Previous preserve paused or stopped state. In the terminal, Previous restarts the current song after three seconds. MPRIS Seeked reports the position confirmed by the helper. SetPosition uses the queue entry ID in Metadata.

</details>

## Privacy

- Rustune fetches public application authorization anonymously from Apple. It stores your Music User Token privately on this machine. Use `rustune logout` to remove the local copy. Never share credentials, private caches or the CDM.
- Lyrics lookup sends the title, artist and available album and duration to `lrclib.net` over HTTPS without Apple credentials. Set `lyrics = false` in your [configuration](docs/configuration.md) to disable it.
- MPRIS exposes current song metadata to applications on your local D-Bus session.

## Resource usage

<details>
<summary>Memory measurements on the Balanced profile</summary>

These figures include the terminal UI, service and audio helper. Proportional set size (PSS) divides shared memory among the processes that use it. The terminal renderer is measured separately for regular images.

| Balanced profile, three runs | Pre-redesign mean PSS | v0.3 mean PSS |
|---|---:|---:|
| Idle, Search open | 7.87 MiB | 8.39 MiB |
| Playback, pixelated cover with repeated resizes | 133.77 MiB | 132.20 MiB |
| Playback, artwork off | 131.52 MiB | 131.27 MiB |

Regular images in Kitty averaged 136.37 MiB native PSS on this machine. The terminal process adds its own memory cost.

See the [v0.3 before/after measurements](docs/validation/2026-11-15-clean-tui.md) and [methodology and historical results](docs/benchmarking.md). These figures describe one test machine. Measure active playback separately from idle memory use.

</details>

## Development

Follow the [build instructions](docs/installation.md#build-from-source) for the Rust toolchain, native dependencies and FFmpeg. With FFmpeg 9 development libraries available through `pkg-config`, run the local checks below.

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release --workspace
```

Unit tests, public network tests, PTY checks and subscribed live playback are reported separately. See [validation](docs/validation.md), [architecture](docs/architecture.md) and [contributing](CONTRIBUTING.md). See the [security policy](SECURITY.md) before reporting a vulnerability.
