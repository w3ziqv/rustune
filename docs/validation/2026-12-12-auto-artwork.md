# Automatic cover rendering on Linux · 12 December 2026

Development build based on `80572c9`, with `ratatui-image` 11.1.0.
The binary still reports 0.7.1. No Apple account, CDM or audio playback
was involved.

## Startup and keyboard input

A raw PTY harness sent one `x` during the graphics query and another
immediately after the call returned. It sent a final wake-up byte 35 ms
later. The table shows elapsed milliseconds and the number of the two
keystrokes available to the application. A partial reply contained cell
dimensions only. A late reply arrived after the probe returned.

| Probe | Complete | Silent | Partial | Late |
| --- | --- | --- | --- | --- |
| `Picker::from_query_stdio()` | <1 ms · 1/2 | 2002 ms · 0/2 | 2001 ms · 0/2 | 2002 ms · 0/2 |
| `Picker::from_query_stdio_with_options()`, 150 ms | <1 ms · 1/2 | 151 ms · 0/2 | 150 ms · 0/2 | 150 ms · 0/2 |
| Rustune with `Parser::query` and `Parser::push` | <1 ms · 2/2 | 149 ms · 2/2 | 149 ms · 2/2 | 149 ms · 2/2 |

Both Picker calls left a second thread present at timeout in the test
process. Rustune kept one thread throughout the probe. Its reader polls
stdin with one deadline, preserves typed bytes and returns before keyboard
handling starts. The input parser consumes late Kitty replies through
their terminator, including long errors.

## Display and persistence

- Two complete runs under Xvfb used the same profile and service across
  Kitty → Xfce Terminal → Kitty. Settings showed Kitty → Halfblocks → Kitty.
  Both Kitty screenshots matched the v0.7.1 Smooth reference byte for byte.
  An earlier cold Kitty launch selected Halfblocks once. The cause was
  not isolated. A fallback never overwrites the saved style.
- A profile created by v0.7.1 kept Pixelated on a simulated Kitty terminal.
  Its configuration stayed byte-for-byte identical. The new profile
  defaulted to Auto. Each of the three choices survived a service restart.
- The PTY suite passed 14 cases including a split reply, a missing status
  report, tmux, GNU Screen and simulated iTerm2 capability detection.
  The iTerm2 encoder was tested separately. No physical iTerm2 session
  was available. The first frame took 151–162 ms in timeout cases,
  including work after the probe.
- A PTY fixture changed the track while the first cover was loading,
  opened Settings, returned to Now Playing and resized the terminal
  three times. The final 48×24 cover matched a clean run of the second
  track in all cell symbols and colors. A separate deterministic worker
  test held the first load until the last resize, rejected stale output
  and verified that resizing reused the decoded source.

## Background work

The library's [thread example](https://github.com/ratatui/ratatui-image/blob/d8f08379465ed8e174c1d25cd60cbcfcbcbb39f1/examples/thread.rs)
moves a stateful protocol through ResizeRequest and ResizeResponse.
The Picker can be cloned without querying stdin again. Its resize protocol
generates its own Kitty image ID. Rustune needs a known ID to delete the
image when leaving a view. ThreadProtocol also takes an unbounded sender.
Keeping one pending request in a watch channel lets Rustune discard
intermediate sizes and keep one decoded source. Fetching, decoding and
encoding run outside the UI loop.

## Checks

Formatting, Clippy with warnings denied and the optimized workspace build
passed with the locked dependencies and `rustune-audio/slim-ffmpeg`.
The Rust suite passed 248 tests with three opt-in tests skipped. Separate
online runs passed the public artwork and lyrics tests. The PTY keyboard
and mouse scripts passed 52 and 137 checks respectively. The display test
preserved cover colors with `NO_COLOR` set.

In a five-second Balanced idle sample the TUI and service together used
14,564 KiB RSS, 8,370 KiB PSS and about 0.2% of one core. No browser or
audio helper was running.

To repeat the offline startup and persistence checks with Python 3.11+
and `pyte` installed, run the following from the repository root.

```sh
cargo build --locked --release --workspace --features rustune-audio/slim-ffmpeg
python3 scripts/verify-artwork-probe.py target/release/rustune
```
