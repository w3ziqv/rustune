# Validation

## Rustune 0.9.0 candidate

[Arch revision 3 and the terminal layout](validation/2026-12-14-terminal-ui.md)
cover the latest UI tests, queue edits and memory comparison.

### Earlier candidate checks

The x86_64 Linux build passed formatting, Clippy with warnings denied and
287 automated Rust tests. Five optional tests ran separately, covering
the public GitHub release feed,
public Apple artwork, public lyrics, a player layout with synthetic lyrics
and a 10,000-entry queue. RustSec reported no known vulnerabilities in 343
locked dependencies on 14 December 2026. This scan excludes yanked packages
and does not cover native libraries. The build used FFmpeg 9.0.3 after
checking its upstream PGP signature and SHA-256 digest.

The PTY checks covered 70 keyboard and 137 mouse checks, 14 artwork probes,
cover colors, playlist confirmation, signals, masked login at three widths,
queue edits and restart. All 96 checks in the functional smoke passed on the
installed package, including explicit confirmation for logout. The account
data was synthetic. Public artwork and lyrics were fetched independently.

The release archive repacked identically. Six release verification tests and
18 offline installer tests passed. An isolated pacman 7 database upgraded
`rustune-applemusic-bin` from 0.8.0-1 to 0.9.0-1 and then 0.9.0-2. All 12 package entries
passed `pacman -Qkk` and both executables matched the verified archive.
The package was made on Debian with dependency checks skipped in makepkg.
Dependencies were resolved separately against Arch core and extra databases.
The upgrade used fakeroot and assumed the runtime packages were installed.
In a separate check, the Arch loader and extracted Arch libraries ran the
daemon, a duplicate queue, a playlist preview and the audio helper handshake.
These checks do not cover a full Arch desktop or a physical sound device.

The gallery and updater build passed PTY checks. A subsequent change moved
release DNS off the Tokio blocking pool to avoid delaying exit on a machine
with failed DNS. The 14 artwork probes passed again with that fix and
automatic release checks enabled. A private profile used a synthetic cached
0.9.1 notice to test the click target and explicit confirmation. The real
public feed rejected the stale hint before installation. A local fixture
tested the embedded home installer separately. It activated two synthetic
0.9.1 executables and relaunched the fixture. A bad digest or mismatched
binary version left the old pair in place. No actual 0.9.1 was published
or installed. A live update from a newer release and interactive sudo on a
physical Arch system are still unverified.

A profile created by the verified 0.8.0 release retained both occurrences
of a song, order and volume 0.37 without starting playback. Five playlist
previews left no write journal. No Apple account writes were performed.
Full-song playback with a subscription remains unverified on this version.
The last documented [complete-song check](https://github.com/w3ziqv/rustune/releases/tag/v0.6.1)
used v0.6.1.

In a [five-second idle sample](validation/2026-12-14-idle-090.json), the
TUI and service used 18,964 KiB RSS, 11,155 KiB PSS and about 0.2% of one
core. No browser or audio helper was running. On a 10,000-entry synthetic
queue, 241 annotated page replies totaled 2,375,692 bytes. The legacy format
used 14,089,828 bytes for the same requests. These are two wire formats on
this build, not a comparison with an older release.

## Rustune 0.8.0

The Linux x86_64 candidate passed formatting, Clippy with warnings denied
and 269 Rust tests. Three optional checks ran separately and passed. They
fetched public artwork and lyrics and exported the player layout with
synthetic lyrics. The terminal checks covered 67 keyboard actions, 137
mouse checks, 14 artwork probe cases, cover colors, three synthetic
playlist checks, SIGTERM and SIGHUP. No account writes were performed.

The release archive contains only `rustune` and `rustune-audio`. Repacking
the same binaries produced identical bytes. All 17 installer tests passed
twice in isolation with the pinned SHA-256. Run these tests with Rustune
closed, including other terminal checks that launch the player.

An isolated upgrade used the official v0.7.1 archive and both versions'
installers with local downloads. It preserved pixelated artwork, a synthetic
28-song queue and the selection at position 26. The page at offset 25
matched before and after the upgrade. A JSON watcher started while offline,
reported the selected track, cleared it on shutdown and showed it again
after a real service restart. Sleep timer tests used a controlled worker.

In a [five-second idle sample](validation/2026-12-13-idle-080.json) the TUI
and service used 14,724 KiB RSS, 8,580 KiB PSS and about 0.4% of one core.
No browser or audio helper ran. The last subscribed [full-song test](https://github.com/w3ziqv/rustune/releases/tag/v0.6.1)
used v0.6.1. Subscribed playback on v0.8.0 remains unverified.

[Queue, search history and settings](validation/2026-12-13-queue-history-settings.md)
documents the development build, persistence checks and terminal tests.

[Automatic cover rendering](validation/2026-12-12-auto-artwork.md) covers
startup timing, keyboard input, terminal changes and style persistence.

## Rustune 0.7.1

The release passed 240 Rust tests and 17 installer tests using the archive
pinned in `scripts/install.py`. Separate online checks fetched public lyrics
and artwork. In isolated CLI sessions, removing one playback requirement at
a time (token, CDM or helper) left the queue intact after a refused Play
and a service restart. The tests used synthetic data. Full-song playback
remains unverified on this version.

The [idle sample](validation/2026-12-11-idle-071.json) covered the TUI and service
for five seconds without playback. Combined memory was 14,628 KiB RSS and
8,612 KiB PSS. CPU use was about 0.2% of one core.

## Rustune 0.7.0

The Linux x86_64 build passed 234 Rust tests and 17 installer tests.
The installer tests used the release archive and the SHA-256 pinned in
`scripts/install.py`. Separate online checks fetched public artwork and lyrics.

In a [five-second idle sample](validation/2026-12-11-idle.json), the TUI and
service used 14,628 KiB RSS and 8,644 KiB PSS combined. Neither process
accumulated a CPU tick during the sample. No browser or audio helper ran.

The [v0.6.1 playback test](https://github.com/w3ziqv/rustune/releases/tag/v0.6.1)
covered a full song. Playback on v0.7.0 remains unverified.

[v0.4 transport, diagnostics and IPC validation](validation/2026-11-19-transport.md)

[Clean TUI, artwork and native playback](validation/2026-11-15-clean-tui.md)

## Albums, queue and playlists — v0.2.0, 2026-11-10

The release adds complete ordered album/playlist playback, stable queue occurrences,
transactional queue migration and private playlist creation/export/append. It also
fixes RGB artwork when the terminal inherits NO_COLOR. See the detailed
[queue](validation/2026-11-10-albums-queue.md),
[artwork](validation/2026-11-10-artwork-display.md) and
[playlist](validation/2026-11-10-playlists.md) validation reports.

The final feature suite passed 172 tests (3 explicit network/visual opt-ins),
format, Clippy and release build. Separate online artwork/lyrics and isolated
PTY checks passed; queue integration traversed every controlled EOF of a 45-track
context, with additional 225-track paging fixtures. Real-account playlist listing
and track browsing were verified read-only, and the user accepted the test version.
Create/append account writes were fixture-tested; no automated real-account POST
was performed. The subscribed complete-song evidence below belongs to the earlier
native-backend revision and is not a new full-song claim for v0.2.0.

## RAM, native equalizer and account search — 2026-11-10

Current workspace checks passed on stable Rust1.99.1: format, Clippy with warnings
denied,105 Rust tests (3 network/visual tests remain opt-in), standard workspace
release and separately built slim audio release. A fresh independent review found four navigation/pagination issues; all received
failing-then-passing regressions and the whole suite passed afterward. Final
[67 real native control checks](validation/2026-11-10-eq-search-controls.json) also
verify EQ-enabled paused seek/resume, Alt-arrows within EQ and pinned-page return.
The final helper matches the complete-song helper exactly.

The genuine subscribed native [full-song test](validation/2026-11-10-eq-search-full-song.json)
passed58 checks:359.746757s output versus359.72787s manifest,15493 protected
packets/decoded frames, no preview or browser, real artwork/source fields and
Vocal EQ applied to a fresh full-song worker. It also exercised actual A&W playback,
Bass preset, rapid arrows, PCM attenuation, bypass and persistent config.

Real Apple Music catalog searches `A&W`, `A&W lana del rey` and `A&W lana del ray`
found the original1655349125 among the first five results. The user token was
accepted for account region and private song-library listing/search (25 rows in
the sampled page). Private song names are not recorded. A successful no-match
response returns an empty page; a local HTTP fixture verifies that catalog calls
omit the user token/cookies while account calls carry the private token.

Separate artificial-token PTY runs passed [52 keyboard](validation/2026-11-10-eq-search-keyboard.json) and [65 general checks](validation/2026-11-10-eq-search-functional.json) for
navigation, public searches, lyrics/artwork, themes, queue and masked login. They
do not prove account acceptance or audio; genuine playback evidence is separate.

Paired30s real EQ-off playback samples including all three processes showed
PSS141.23→110.46 MiB (−21.79%; prior run −20.04%). See [measurements](benchmarking.md). Validation was completed locally before the user authorized publication of
`v0.1.0`. Supplied credentials and proprietary CDM binaries remain private.

The [installed pair](validation/2026-11-10-eq-search-installed.json) matches the
verified release hashes. The real user token (inode/mtime/mode/content), configuration
bytes and all39 queue records were preserved. Existing audio was inactive at
installation, and no playback was started. The new real service separately
accepted account-region search for the typo query and private-library listing.
Reopen an already-running older TUI to load the new interface.

## Native subscribed playback verified — earlier revision

The real native CDM/AAC/ALSA backend played the complete subscribed catalog song
“Simple Man”: 359.746757 seconds against a 359.72787-second full manifest,
15,493 encrypted packets decrypted and AAC frames decoded, and 31,517,516
nonzero output samples. This was full-stream audio, not a preview, with no owned
browser or Music Assistant runtime. The release service/TUI test passed 30 checks
including keyboard Play, pause/resume, volume/mute, seeking both directions,
Next/Previous, post-logout controls, real artwork and displayed source format.
It also fetched public application authorization anonymously from an empty cache.

[Full-song report](validation/2026-11-08-native-release-live.json) identifies that
release binary by SHA-256. Two final edge fixes subsequently corrected MPRIS
capabilities after queue clear/EOF and timer scheduling at capacity. The final
installed build separately passed 34 real native [control checks](validation/2026-11-08-native-controls.json),
including private-session D-Bus properties, post-logout transport, near-end
pause/resume and verified EOF. That control run seeks and explicitly does not
claim a second complete-song test. The [installation report](validation/2026-11-08-native-installed.json)
confirms the installed binary matches the final release, and preserves the real
user token (including inode/mtime), configuration and all 11 queue records.

During complete-song playback, all three owned processes (service, TUI, audio
worker) peaked at summed RSS 223,584 KiB and PSS 142,343 KiB. Sampled CPU was
2.816% of one core over the recorded interval. The CDM is included in these
figures; browser process count is zero. These are active measurements, distinct
from earlier idle numbers. Source AAC, 44.1 kHz and stereo come from the native
decoder; 256 kb/s is labeled as a reported target. Source bit depth/lossless
remain unknown/unavailable. Personal library and playlists are not implemented.

Final format, Clippy with warnings denied, 84 Rust tests, release build and
RustSec audit passed. Three public-network/visual tests remain intentionally
opt-in. The source-built CDM host has a separate passing C++ timer test, including
monotonic deadlines and reentrant scheduling at the 128-timer bound. An
independent reviewer found the PCM, EOF, logout, drain, queue identity and timer
issues; fixes have failing-then-passing regression coverage. Credential matching
found no supplied user/public application token in repository files.

No push, PR, tag or release was made for this work. Credentials and the proprietary
CDM binary remain outside the repository.

The installed final binary also passed all 52 [keyboard-only checks](validation/2026-11-08-native-keyboard.json)
and 65 [general functional checks](validation/2026-11-08-native-functional.json).
These two use artificial tokens and establish catalog/UI/lyrics/artwork behavior;
they are separate from the genuine subscribed playback evidence above.

## Catalog and keyboard revision

All 71 Rust tests, format, Clippy with warnings denied and release build passed.
The installed binary passed 52 keyboard-only online PTY checks (actual Apple/iTunes
song/album/artist search and lookup before/after artificial token storage, queue,
lyrics, actionable settings and quit) and 70 general PTY checks. The checks use
private XDG/D-Bus and artificial tokens; no Apple account authentication or audio
is established. Reports: [keyboard](validation/2026-11-08-catalog-keyboard.json),
[general](validation/2026-11-08-catalog-functional.json),
[idle](validation/2026-11-08-catalog-idle.json).

New queue edits verify revision and identity; delayed pages require the current
screen/offset/revision. Independent review findings on focus, stale queries and
queue-page provenance were fixed with failing-then-passing regressions. The user's
actual queue and token file were preserved during installation/service restart.

The records below describe earlier revisions before native playback was added.

## Earlier token-storage-only revision

Browser controllers, Firefox extension/native-host assets, setup commands and
browser authorization have been removed. Recognized old browser configuration
migrates atomically while preferences, the queue and the token file remain intact.
Token entry in CLI/TUI shows at most 32 dots plus an accurate count; Backspace,
Ctrl-U, paste, save and cancel have real PTY coverage. Local storage remains
unverified by Apple; **native Apple Music playback is not implemented**.

Final local checks on stable Rust 1.99.1 passed: formatting, Clippy with warnings
denied, all 54 tests and release build. Three public-network/visual tests remain
opt-in; obsolete browser tests were removed with the feature. The installed binary
matches the release SHA-256 in the [native-only functional report](validation/2026-11-08-native-only-functional.json).
All 70 actual TUI checks passed, including real public LRCLIB/Apple artwork,
masked typing/paste/editing, cancellation, queue changes and service restart.
This includes expected unsupported playback errors and verifies no Apple account
acceptance, subscription entitlement or actual audio.

`verify-login-display.py` first reproduced CLI wrapping at 80 columns. The fix
uses static instructions and one width-bounded redraw row. The enhanced regression
then reproduced an incorrect initial dot count; the final version passes visible
1→2→1→0 dots and long input at 80, 40 and 20 columns. The CLI/TUI login helper also
passed hidden input, private save, editing, cancel and no leftover test service.
These scripts use artificial credentials and retain no plaintext secret captures.
Independent review found no remaining substantive issue after these fixes.

The installed user's idle old service was replaced with the native-only service.
The verified Rustune native-host registration, generated bridge assets and unused
bridge lock were removed. The user's queue hash and token inode/mtime/size/mode
were unchanged. Firefox profiles were not touched. The updated isolated idle
[sample](validation/2026-11-08-native-only-idle.json) recorded RSS 17,272 KiB,
PSS 5,878 KiB, zero sampled CPU ticks over 5 seconds and zero owned browsers.
These are idle measurements, not active playback measurements.

Everything below records earlier revisions and historical browser work; it does
not describe current functionality or provide supported browser setup steps.


## Earlier revision records (before browser removal)

Native Apple Music playback without a browser is **not implemented or verified**.
The default disables playback with an explicit explanation. It does not start a
browser or integrate Music Assistant. The user's supplied token remains private
outside the repository; it is not an audio engine. No release tag is created.

Local validation on Arch Linux x86_64, stable Rust 1.99.1:

- `cargo fmt --all -- --check`: passed.
- `cargo clippy --all-targets -- -D warnings`: passed.
- `cargo test`: 56 tests passed; six opt-in browser/network/visual tests are
  excluded from the normal suite.
- `cargo build --release`: passed; `cargo build --profile compact`: passed.
- `cargo audit`: no reported vulnerabilities or advisory warnings in this lockfile.
- `rustup check`: stable 1.99.1 up to date; `cargo update --dry-run`: zero updates
  within current stable-compatible dependency requirements.
- `node tests/extension.mjs` and `node tests/musickit.mjs`: passed. These use
  controlled SDK/extension fixtures and establish no live authentication/audio.
- `cargo test --test artwork -- --ignored`: passed separately; downloads an actual
  public Apple cover, decodes/encodes and renders it. No browser, credentials or
  audio are involved.
- `python3 scripts/measure-idle.py target/release/rustune`: real isolated Linux
  PTY rendered, opened Help, resized four times and quit with exit 0. Repeated
  successfully with the compact build. No playback controls were sent.

Coverage includes queue identity and bounds, atomic private state, config
validation, framed IPC/native messaging, startup cleanup, failed-playback queue
rollback, cache invalidation, real isolated D-Bus integration, layout resizing,
monochrome colors, lazy/stale artwork, unknown source quality, and disabled
engine commands/MPRIS capabilities. Sixel is rejected until terminal pixel
geometry is verified; it is not advertised as supported.

An independent review found Sixel geometry overflow and misleading disabled-mode
capabilities. Both were fixed with failing-then-passing regressions and reviewed
again. Source/history checks found no supplied-token or private-key matches.

The token/lyrics/layout update adds real CLI and TUI PTY tests using artificial
tokens in isolated XDG directories: hidden input, terminal echo disabled before
the prompt, private storage, cancellation and no token in screen buffers/IPC.
An independent review identified an echo race, upstream unbounded paste buffering
and obsolete login hints. Fixes use Rustune's bounded raw-input parser/private
wakeup pipe, enable raw mode before the prompt and distinguish local token storage
from browser connection. A one-million-byte/unterminated paste test verifies the
16 KiB parser bound and rejects partial credentials. Ctrl-C cancels incomplete
sequences. Source has no unsafe application code.

Lyrics tests cover multiple timestamps, offsets, safe text, plain/instrumental
states, real HTTP contracts, matching, response limits and Retry-After. A separate
real LRCLIB lookup returned 37 synchronized lines for the user-referenced song;
its text was withheld from output. Wrapping/scrolling and stale lyrics/cover
rendering have regression coverage. A 142×39 actual Ratatui buffer was visually
inspected with public Apple artwork, synthetic lyrics and an explicit no-audio
preview label. A missing artwork upscale found by visual inspection was fixed
with a RED→GREEN encoded-cell-size regression.

## Earlier interactive browser verification

Before the requirement changed to browser-free native playback, a subscribed
Firefox 159.0.1 session on Arch Linux played a complete 113-second song through
the scoped WebExtension/native-messaging/MusicKit controller. Actual snapshots
showed progress through the end, preview false, then MusicKit completed state 10.
This was observed twice. Real TUI Space pause/resume and real catalog/personal
library, albums, artists, playlists and recently-played reads were observed.
Seek-to-start and a volume change were exercised. No passwords or page tokens
were extracted.

This evidence applies to that earlier browser-backed build, not native decoding
or the updated binary. A broader live-control script stopped at a queue-index
assumption while the user was editing the queue. It did **not** establish all
next/previous/mute/MPRIS/sleep controls end-to-end. Remaining coverage for those
features is automated protocol/state/D-Bus validation. No further automatic sound
tests are run while the user is listening.

The three real Chromium smoke tests were run separately in the earlier phase:
private pipe transport, official MusicKit host/token rejection, and official web
player/controller/catalog availability. They do not establish a subscribed
Chromium playback path. No long-duration listening/memory-growth guarantee,
lossless path, native DRM integration, live logout, cross-platform or permanent
Mozilla add-on signing validation is claimed.

A further regression verifies that a selected saved queue song opens the Lyrics
view without a backend or any playback command. Preview metadata/artwork is
separate from actual playback status; another song's clock is never used to sync
it. The GitHub CI matrix for the main token/lyrics/layout update passed on stable
and pinned 1.99.1.

## Installed binary functional check

The final installed release binary and `target/release/rustune` have identical
SHA-256 hashes, recorded in the [functional report](validation/2026-11-08-functional.json).
The optional `scripts/verify-functional.py` exercised the actual PTY input/output
through a pyte screen emulator with isolated XDG paths, a private D-Bus session
and an artificial local token. All 66 checks passed. It downloaded real public
LRCLIB lyrics and Apple artwork, but did not authenticate an Apple account or
play audio. Expected unsupported-control errors count among these checks;
passing this scenario does **not** establish a working native music player.

It checked black/white terminal colors, six mouse transport controls, queue
keyboard reordering, silent selected-song lyrics/cover preview, manual scrolling,
profiles, live theme changes, hidden token paste/cancellation/logout, four real
resizes, external queue additions/reorders/shrink after PgDn, mouse quit, service
lifetime, persistence across restart, and persistent clear. Native playback and
MPRIS capabilities correctly remained unavailable, with no browser fallback.

Real interaction found two defects: the first manual scroll did not move visible
lyrics, and external edits left the open queue stale. Failing-then-passing
regressions accompany both fixes. Independent review found two related edge
cases, now also covered: the first upward scroll after viewport growth and an
invalid page offset after queue shrink. Re-review found no remaining substantive
issue in these changes. Format, Clippy with warnings denied, all 56 tests and
the release build passed after the final source changes.

To repeat the optional online check, install pyte in a test-only virtualenv and
run its Python interpreter with `scripts/verify-functional.py /absolute/path/to/rustune`.
It requires `dbus-daemon`, `busctl` and access to LRCLIB/Apple artwork. It prints
only check names/outcomes; no lyric text, credentials or raw terminal capture
are retained. The ordinary unit suite does not require this network check.

An updated installed-binary idle measurement is recorded in the
[idle report](validation/2026-11-08-idle.json). It is a no-audio sample, not an
active-playback resource measurement. The legacy real browser smoke tests were
not rerun for this native-mode check. Apple acceptance of the user's token,
native decoding, live source quality and complete-song playback remain unverified
and unavailable in the default backend.

The earlier login-only PTY helper was also corrected to use `daemon = false`
and stop its private service in failure cleanup. Repeating it under
`dbus-run-session` passed hidden CLI/TUI input, private storage, cancellation and
the new no-leftover-service assertion. Eight abandoned login-test services from
already-deleted temporary directories were terminated after checking their UID,
command and isolated XDG path. The user's existing service was preserved; it
still runs an older executable until restarted.
