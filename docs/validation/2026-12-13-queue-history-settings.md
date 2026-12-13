# Queue shortcuts, search history and settings · 13 December 2026

Local development branch based on `495abab`. The package version remains
0.7.1. All tests used temporary profiles.

## What changed for users

- On a song in Search or Library, `a` appends one occurrence and `A` adds it
  to Play next. Neither starts playback. The song menu identifies the
  recording by title, artist and album when space permits. Inside an album
  or playlist, `a` still opens collection actions while the first page loads.
- `:history` lists public searches. Enter edits a query, Delete removes it,
  and Settings lets you pause recording or confirm clearing the list.
- Settings now groups account and privacy controls, playback, appearance
  and diagnostics. Enter a two-letter public country code directly.
  The account region is independent. Local token removal in the TUI
  requires confirmation. The CLI remains noninteractive.
- Turning lyrics on displays the metadata sent to LRCLIB. Turning them off
  cancels the lookup. MPRIS metadata remains visible to local D-Bus clients.

## Evidence

The locked workspace passed formatting, Clippy with warnings denied,
260 Rust tests and a release build with `rustune-audio/slim-ffmpeg`.
Three optional tests were skipped during the main run. Separate public
artwork and LRCLIB checks both passed. The optional player layout export
was outside the scope of this change.

A restart test confirmed that disabling search recording persists, that
a deleted query stays deleted, and that clearing history leaves the queue,
its revision, operation receipts and the playlist write journal intact.
Separate tests covered an invalid state file, editing history with queue
restoration disabled and removing queries from the previous state backup.

A local HTTP server reproduced a second lyrics request after the first
lookup returned 404. After cancellation was added, the server received
no fallback request during the 650 ms observation window.

A monochrome terminal buffer test covered all settings sections at 60×15,
98×24 and 142×39. Other checks exercised remapped actions, long titles,
Polish and double-width characters, keyboard input and mouse hit testing.

The release binary passed 67 keyboard checks using public catalog data,
137 mouse checks on synthetic fixtures, 3 playlist checks with zero account
POSTs, 14 artwork probe cases and the cover display test. The compact
queue test preserved the title, artist, rank and occurrence ID at 60 columns.

Idle TUI and service together used 14,812 KiB RSS and 8,730 KiB PSS.
During the 5.00-second sample the processes used 0.2% of one core.
No audio engine or browser process was running.

## Scope

Public catalog checks used anonymous access. Tests of playlist changes used
synthetic data. No Apple account was authenticated, no real playlist was
modified and no audio playback was tested. The five-person usability
exercise and hands-on screen reader test remain open. No release was made.
