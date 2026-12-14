# Configuration

`rustune init` writes defaults and preserves an existing file. Configuration is
`$XDG_CONFIG_HOME/rustune/config.toml` (normally `~/.config/rustune/config.toml`).
Queue/history use XDG data; artwork/lyrics use bounded caches. Service IPC lives
under XDG runtime, with a private data-directory fallback.

```toml
performance = "balanced"
catalog_country = "PL"
theme = "graphite"
check_updates = true
artwork = true
lyrics = true
artwork_protocol = "auto"
artwork_style = "auto"
volume = 0.7
daemon = false
notifications = false
mouse = true
logging = false
restore_queue = true
save_history = true
max_queue = 10000
```

Retired `backend`, `browser`, `headless` and `bridge_port` settings are discarded
when an old valid configuration is loaded; other preferences are preserved and
the sanitized configuration is saved atomically with mode 0600. Unrecognized
keys, invalid values, files over 64 KiB and invalid TOML remain errors and are
not overwritten. Token and queue files are not changed by migration.

Themes: `graphite` (default), `monochrome` (pure black/white), `tokyo_night` (`tokio` alias),
`dark`, `light`, `catppuccin_mocha`, `catppuccin_latte`, `gruvbox`, `nord`, `custom`.
Custom `[colors]` accepts background, foreground, muted, accent and panel RGB hex
values. `[keybindings]` maps Help action names to keys such as `ctrl-x`, `Space`,
`PageDown` or an arrow. Unknown/duplicate bindings fail validation.

| Profile | Queue items/page | Cached lyrics | Covers | Source image limit |
|---|---:|---:|---:|---:|
| minimal | 15 | 1 | 0 | disabled |
| balanced | 25 | 8 | 1 | 256×256 |
| enhanced | 50 | 32 | 1 | 512×512 |

## Search, queue and privacy

Open **Settings** with
`7`. Arrow keys skip section headings. Click a row or press Enter to use it.

| Section | Controls |
| --- | --- |
| Account & privacy | Edit the local token, review or clear search history, pause recording, set the public catalog country or confirm token removal |
| Playback | Shuffle, repeat, equalizer and lyrics |
| Appearance | Theme, resource profile, artwork and artwork style |
| Diagnostics | Audio information, Help and Quit |

### Queue shortcuts

On an ordinary song result in Search or Library, press `a` to append it or
`A` to play it next. Both keep the current track. Enter opens Song Actions.
When a selected row is off screen, the first press brings it back into view.
Inside an album or playlist, `a` opens actions for the entire collection.
Use Enter → Append to end for just one song. On the playlist list, `A`
asks for confirmation before adding the current queue to an editable playlist.
Change `enqueue` and `play_next` under `[keybindings]` to remap the shortcuts.

### Local search history

Open **Search history** or type `:history`. Rustune keeps up to 50 distinct
successful public searches, newest first. Library searches stay out of this
list. Use the arrows, mouse wheel, Page Up/Down, Home or End. Enter or a
click copies a query into the song search editor. Edit it or change the
category with Tab before pressing Enter to search. Delete removes one query.

Turn **Save public searches** off or set `save_history = false` to pause
recording while keeping earlier entries. **Clear search history** asks for
confirmation and clears the list in both the current state and the previous
queue backup. It leaves the queue and the playlist write journal intact.
`restore_queue` controls queue restoration independently. Clearing local
history cannot remove copies in external backups or requests already sent
to a provider.

**Public catalog country** takes two ASCII letters. Changing it does not
change the Apple account region. Both **Remove saved token** and `:logout`
ask for confirmation. The shell command `rustune logout` stays noninteractive.
The legacy `notifications` key is accepted but inactive.

## Album covers

Press **7** and select **Artwork style**. Press
**Enter** to cycle through the styles. Settings shows the result for this
terminal, for example `Auto → Kitty`.

| `artwork_style` | What you see |
| --- | --- |
| `"auto"` (new profiles) | A regular image on compatible Kitty or iTerm2 terminals, Unicode half blocks elsewhere. |
| `"pixelated"` | Unicode half blocks in every terminal. |
| `"smooth"` | A regular image or a message explaining why it is unavailable and how to switch to Auto. |

Rustune checks the terminal at each launch and saves only your preference.
Auto uses half blocks if the terminal does not finish responding within
150 ms, cell dimensions are missing or the image would exceed two million
pixels. It also uses half blocks inside tmux and GNU Screen. Sixel is unsupported.
Turn **Artwork** off or select the **Minimal** profile to skip cover downloads.

Upgrading from v0.7.1 preserves your style. For older files without
`artwork_style`, a missing, `auto` or `halfblocks` protocol keeps pixelated
covers. Old `kitty` and `iterm2` settings select smooth covers. An explicit
style takes precedence. A protocol pinned to `kitty` or `iterm2` restricts
smooth rendering to that protocol. Leave `artwork_protocol = "auto"` when
switching terminals.

Covers load on demand from public Apple image hosts over HTTPS. Downloads
are limited to 2 MiB and five seconds. Decoding has an allocation limit and
rendering is capped at 96×48 cells.

The worker retains one bounded decoded source and the UI one encoded cover.
Resize reuses the source. Leaving artwork views or disabling artwork releases
the source and rendered resources.

The fullscreen TUI explicitly enables RGB output even when `NO_COLOR` is inherited.
Half-block covers require both foreground and background colors to remain images;
the monochrome theme still uses black/white text and borders. CLI output is unaffected.

## Login and playback

`L` / `:login` and `rustune login` show bounded dots/count and save a Music User
Token privately. Backspace edits, Ctrl-U clears, Esc cancels, Enter saves.
`:logout` / `rustune logout` removes only the local token. Local storage does not
verify Apple account acceptance. No browser login or native messaging remains.

Native playback requires the sibling `rustune-audio` helper, private token and
compatible CDM. Run `rustune doctor` for local checks and repair steps, or
`rustune doctor --json` for the same report as JSON. Settings → Audio information
shows the checks in the TUI. Use ↑/↓ to scroll and R to refresh. The checks
check local token storage and CDM permissions, negotiate with the helper beside the
frontend and probe the local service and session D-Bus. A running service reports
the helper protocol it expects. If that version differs or is unreported,
restart the service with a matching pair of binaries. The checks run without
Apple requests or a playback attempt. Source quality is unknown until the decoder reports it. Accepted
account tokens enable Library, Search → My library and Playlists. Explicit account
writes, confirmations and journal limits are described in [playlists](playlists.md).
Queue edits do not auto-play music. The service publishes changes through private
IPC; it does not poll a browser or keep an idle playback refresh timer.

Enabling lyrics in Settings asks for confirmation. Lyrics lookup sends
the title, artist and any available album and duration to
`lrclib.net` over HTTPS. Set `lyrics = false` to disable these requests.
Set `artwork = false` to disable cover fetching. See [Privacy](../README.md#privacy)
for how MPRIS shares song metadata on the session D-Bus.

Keyboard navigation: ↑/↓ selects, Enter/→ opens/confirms, ← returns from album
tracks, Settings or a lyrics preview to previous results; Esc does the same and
opens navigation when there is no previous view. Tab cycles
focus; player buttons use ←/→ and Enter. `/` opens the search field; Tab/F2
changes songs/albums/artists/My library. PgUp/PgDn changes pages (public queries cap at 200
results). Settings exposes token entry/removal, themes, resource profiles,
artwork visibility/style, lyrics, public catalog country, queue shuffle/repeat,
Equalizer, Audio information, Help and Quit. Audio information is read-only: the
backend selects stream quality. `e` opens Settings → Equalizer directly.

The seven numeric routes are Search (1), Library (2), Playlists (3), Queue (4),
Now Playing (5), Lyrics (6), Settings (7). Albums and Artists are Search categories.
`l` previews selected-song lyrics without playback; `6` follows the playing song.
On lyrics, scroll manually with arrows or the wheel, then press `f` (or click the
footer) to follow the current verse again. `R` reloads the lyrics. Lyrics has no
cover request or player-button focus.

`catalog_country` is a two-letter storefront code, normalized to uppercase.
Public requests use fixed HTTPS Apple Music catalog endpoints, anonymous
application authorization, no user token and no redirects, bounded 2 MiB
responses, at most 200 results, eight-second request timeouts and a 20-per-minute
request budget. Account region from me/storefront overrides this fallback country.
Private library requests send the token only to fixed Apple account endpoints.
The iTunes metadata fallback has a 512 KiB bound. Cached requests avoid network calls;
HTTP Retry-After is honored. A store link accompanies public result metadata.
Page cursors retain the original provider and storefront; retry a failed page
or start a new query to select a source again.

```toml
[equalizer]
enabled = false
preamp_db = 0.0
bands_db = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
```

Bands are 31 Hz, 63 Hz, 125 Hz, 250 Hz, 500 Hz, 1 kHz, 2 kHz, 4 kHz,
8 kHz and 16 kHz. All gains/preamp accept finite −12…+12 dB. Press `e`: ↑/↓
selects, ←/→ edits by 0.5 dB or cycles presets, Enter toggles/resets a row,
`b` bypasses and `r` restores Flat. Edits persist. Automatic headroom can lower
overall level for boosted bands; the UI reports the applied value. Bypass
preserves configured gains and source quality fields never change with EQ.

### Local CDM checks

Set `cache="${XDG_CACHE_HOME:-$HOME/.cache}/rustune"` in your shell. Inspect
`ls -ld "$cache" "$cache/drm" "$cache/drm/libwidevinecdm.so"` locally.
All three entries must belong to your user. Rustune rejects symbolic links
at these three locations. If you previously used links, back up your files,
move the links aside and recreate the directories before copying a trusted,
compatible module. Never run chmod through a link or change permissions
recursively. For real directories and a regular file you own, run

```sh
chmod 700 "$cache" "$cache/drm"
chmod 600 "$cache/drm/libwidevinecdm.so"
rustune doctor
```

The audio helper uses Linux `/proc/self/fd` to load the checked file.
In `doctor --json`, `cdm_present` only indicates file presence. A
`cdm_state` of `ready_to_try` confirms local checks. Compatibility, account
acceptance and playback still need a playback attempt. Review the report
before sharing it. Missing session D-Bus affects desktop integration only.

## Theme gallery

Use `:themes` or select **Theme** in Settings. Scroll or press the arrow keys
to preview a palette. Enter applies it and Esc cancels. Click a row to preview
it, then click the selected row to save. For direct selection use
`:theme prism`, `:theme aurora`, `:theme ember`, `:theme glacier` or `:theme dusk`.
Older names and custom colors remain available. Graphite stays the default.

## Update checks

Set `check_updates = false` to disable the startup GitHub Releases request.
Use `:update` for a manual check. See [installation](installation.md#updates-inside-rustune)
for platform requirements and the confirmation steps.
