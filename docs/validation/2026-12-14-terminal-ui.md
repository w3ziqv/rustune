# Rustune 0.9.0 · terminal layout and queue edits

The x86_64 Linux candidate uses build `b2ebdba` (Arch package revision 3).
Commit `5099045` pins the archive digest in the installers.

## What changed on screen

In the old queue, long titles, context and entry IDs competed with artist
names and durations for space on each line. The new table keeps titles,
artists and durations aligned. The wide view puts details about the selection
under the cover. The selection, current song and next song use distinct marks.

1. Open [Queue at 134 × 36](../screenshots/rustune-queue.png). Select a song
   other than the current one. The cover stays with the current song.
2. Use K or J across a page boundary. Follow the selected entry after the
   service acknowledges the move. Delete it and press u to restore it.
3. Preview themes with `:themes`. Escape cancels the preview. Switch to
   [Settings](../screenshots/rustune-settings.png) with 7.
4. At [80 × 24](../screenshots/rustune-compact.png), check the list at full
   width and use Esc to reach navigation.

The README demo uses terminal output captured from the release executable
in a pseudo-terminal, including the Kitty artwork stream. It uses public
catalog metadata in a sample queue. Playback stayed stopped throughout.
This build has no fresh account-based playback result.

## Memory comparison

Five runs per build on the same host, alternating order between pairs.
Each run used a fresh profile, a 142 × 38 pseudo-terminal, Prism, Balanced
and 1,000 queue entries with unique IDs made from 25 catalog records.
Artwork, lyrics and update checks were off. No audio helper was running.

Each value is the median sum of proportional set size (PSS) in MiB for
the TUI and its service, sampled from Linux `/proc/PID/smaps_rollup`.
PSS accounts for each process's share of shared pages.

| Sample | Revision 2 (7c88b4c) | Revision 3 (b2ebdba) |
| --- | ---: | ---: |
| On opening Queue | 10.115 | 10.182 |
| After 40 j/k presses, 45 ms apart | 10.119 | 10.186 |
| After another 600 ms idle | 10.119 | 10.186 |
| 700 ms after one J move | 12.874 | 11.288 |

A move now retains a small undo record. The service still stages a change
before committing it. The post-move sample fell by 1.59 MiB, while the
idle sample rose by 0.07 MiB. The median sampled CPU time for the move
interval rose from 0.02 to 0.05 seconds. These short runs do not establish
a speedup, a peak memory bound or a budget for live playback with covers.

## Checks

- Formatting and Clippy with warnings denied passed. The locked workspace
  suite with `rustune-audio/slim-ffmpeg` passed 293 tests and skipped five.
- The artwork probe, artwork display, keyboard, mouse, functional and
  playlist PTY suites passed.
- An isolated pacman install under fakeroot reported 12 files and none
  missing. Both installed binaries matched the release build byte for byte
  and reported 0.9.0. This test skipped dependency resolution and scriptlets.
  It does not cover an upgrade on a running Arch desktop.
