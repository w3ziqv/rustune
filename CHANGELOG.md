# Changelog

## v0.9.0

- Keep the player and cover visible while browsing in wide terminals.
  Numbered tabs work with the mouse. Smaller terminals give the list more room.
- Follow a song across queue pages with `J` and `K`. Press `u` to undo
  the last move or removal without restarting the current song.
- Keep only the data needed to reverse a single edit, read saved queues
  through a bounded buffer and avoid duplicating tracks in the list view.
- Preview five new themes with `:themes`. Try Prism, Aurora, Ember, Glacier
  or Dusk. Enter saves the selection and Esc restores the previous palette.
- Click the Update badge or type `:update` to review GitHub Releases.
  Managed home and Arch installations can verify and install a matching
  download. Arch asks for pacman approval. Automatic startup checks can be
  disabled with `check_updates = false`.
- Preview a playlist change with `rustune playlist save 'Mix' --dry-run`.
  Check the last result with `:playlist-status` or `rustune playlist status`.
  If a response was lost, check Apple Music before starting another write.
- Click an album or playlist action directly. Appending to an Apple playlist
  opens a separate review, and only Enter sends the change.
- Scroll large queues faster. Shuffled entries and duplicate songs retain
  their individual positions, including after going back through history.
- Detect old background services after upgrading. The player, audio helper
  and `doctor` now share [local CDM checks](docs/configuration.md#local-cdm-checks).
  Review private directory permissions if your previous installation used links.
- Install a local Arch x86_64 package with `pacman -U`. The package installs
  both executables under `/usr/bin` and an optional systemd user service.
- Update the audio build to FFmpeg 9.0.3. Check dependency advisories weekly
  and test offline upgrades against the exact release archive.

The maintainer tested v0.9.0 on Arch Linux. The last documented end-to-end
playback test with a subscribed account used v0.6.1.

## v0.8.0

- Press `a` to append a song from search results or `A` to play it next.
  Enter opens the song menu. Album and playlist actions still use `a`.
- Browse public search history with `:history`. Edit a query, remove one
  entry, pause recording or confirm clearing the list.
- Group Settings into four sections. Click rows, enter a two-letter public
  catalog country and confirm local token removal. Help uses one shortcut
  per line and omits the inactive visualizer.
- Explain what goes to LRCLIB when enabling lyrics. Cancel pending lookups
  when lyrics are disabled, including fallback searches.
- Choose Auto, Pixelated or Smooth under Settings → Artwork style. New
  profiles use Auto. Existing profiles keep their style. Settings shows
  which graphics protocol the current terminal can use.
- Keep typing during startup without late Kitty replies triggering shortcuts.
  Resizing while a cover loads reuses the downloaded image.
- Use `:sleep 5m` or `rustune ctl sleep 30s` in either time unit. Zero cancels.
  Bare values keep their old units, minutes in the TUI and seconds in the CLI.
- Show a sleep countdown in Session. Keep a pending queue start paused when
  the timer expires and report a rejected pause request.
- Run `rustune now --watch --reconnect` in a status bar. It clears the song
  when the service disconnects and retries every two seconds. Existing
  watchers still exit on disconnect by default.

## v0.7.1

- Keep the current queue, selection and Undo history when local playback
  requirements are missing. Check again after loading an album or playlist.
  Append and Play next still work without starting audio.
- Show a short playback error with a shortcut to audio diagnostics. Esc returns
  to the previous view. If audio fails after a queue replacement, the footer
  offers Undo while that replacement is still the latest queue change.
- Allow `rustune logout` to remove the local token even when `config.toml`
  cannot be parsed.

## v0.7.0

- Run `rustune now` to see the current song and playback state in another terminal.
- Add `--watch` to follow changes over one local connection. Use `--json` with
  either mode to read the phase, queue entry ID, artist, title and album.
- Update `serde_json` to 1.0.157 to fix three security issues in JSON parsing.
- Let the installer proceed when a Rustune process has exited but its parent
  has yet to collect its exit status. A running player still blocks the upgrade.

## v0.6.1

- Create Rustune's private directories and service socket with owner-only permissions.
- Check the locked Rust dependencies for known vulnerabilities in CI.
- Document which song metadata lyrics lookup sends to LRCLIB and which
  metadata desktop apps can read over the local D-Bus session.

## v0.6.0

- Scroll lists, text and dialogs under the pointer, including across result and
  queue pages. Long views keep their scroll position separate from the selection.
- Queue pages and catalog pages are fetched on a bounded metadata lane, so a slow
  queue page never delays transport control. One page fetch stays pending per
  context and superseded pages never apply.
- Click a song to open its actions. Scroll inside the menu to choose an action,
  or over the exposed song list to close the menu and scroll there. When the
  wheel waits for the next page, the menu stays open until the rows actually
  move, survives a failed fetch and `R` retry, and a late reply never closes a
  freshly opened menu.
- Queue responses for paged scrolling carry per-row upcoming ranks instead of
  the whole upcoming id list, bounding the wire at 10000 entries. `queue list`
  keeps the legacy full response.
- Access clipped panels and menu actions in short terminals. Paged navigation
  retains the previous rows if a load fails and can be retried with `R`.

## v0.5.1

- One-command, checksum-verified installation for x86_64 GNU/Linux with glibc 2.39 or newer.
- Managed updates switch the matching Rustune and audio helper executables together and retain the previous pair.

## v0.5.0

- Apple Music and iTunes allow two concurrent reads each. Identical requests share a read, and disconnecting the last caller cancels the fetch.
- Private page cursors expire when the account token changes.
- Playlists scroll continuously through a 25-track window. The next page loads in advance, with source order, duplicate occurrences and retry preserved.

## v0.4.0

- Confirmed native seeks, occurrence-checked MPRIS SetPosition and navigation that preserves pause and stop.
- Shared local diagnostics in Settings, `doctor` and `doctor --json`. The private helper protocol requires a matching pair of executables.
- Independent socket limits for incoming frames, controls, catalog requests and subscribers, with bounded response writes.

See the [v0.4 validation report](docs/validation/2026-11-19-transport.md) for offline, public network and subscribed playback results.

## v0.3.0 — 2026-11-17

- Start in Search and switch between seven views. Albums and artists are search categories. Escape restores the previous view and selection.
- Preview lyrics independently of playback. Choose pixelated covers or regular images in compatible terminals from Settings.
- Graphite is the default theme. Equalizer and decoder information are available in Settings.
- Reconnect to the service after disconnects and retry failed catalog pages. Preserve the final playback position after the last song.
- Mean playback PSS with pixelated artwork fell from 133.77 to 132.20 MiB in three resize runs. Idle PSS rose from 7.87 to 8.39 MiB.

See the [validation report](docs/validation/2026-11-15-clean-tui.md) for the complete-song and hour-long playback checks.

## v0.1.0 — 2026-11-10

First experimental source release for Linux.

- Native Apple Music playback using a locally supplied Media User Token and a
  compatible local CDM, with AAC decoding and ALSA/PipeWire output.
- Separate lightweight UI/service and audio helper, with a reproducible minimal
  FFmpeg build. Paired active playback measurements reduced total PSS by20–22%.
- Ten-band stereo equalizer, preamp, Flat/Bass/Vocal/Treble presets, persistent
  settings, boost headroom, live smoothing and bypass.
- Apple Music catalog search with account region, combined title/artist ranking
  and private-library search. Provider/region-pinned pagination and explicit fallback.
- Black/white default theme, optional themes, real bounded artwork, free LRCLIB
  lyrics, keyboard navigation, persistent queue, transport controls and MPRIS.
- Bounded masked token entry; no browser playback, extensions or Music Assistant.

Validation:105 Rust tests, format/Clippy/release checks,67 actual native control/search
checks,52 keyboard and65 general PTY checks. A complete359.75-second subscribed
song played with EQ enabled; source/helper hashes and measurements are recorded
in the validation reports. Credentials and the proprietary CDM are not distributed.

Build both executables with `scripts/build-slim-audio.sh`; see
[installation](docs/installation.md). This source release requires a separately
installed compatible CDM and active subscription for playback. Playlist browsing,
noncatalog uploads, lossless/Atmos, visualizer and crossfade are unavailable.
