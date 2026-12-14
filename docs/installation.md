# Installation

[Rustune v0.9.0](https://github.com/w3ziqv/rustune/releases/tag/v0.9.0) includes a Linux archive and a separate package for Arch Linux.

## Arch Linux x86_64

Use **rustune-applemusic-bin** for this Apple Music client. The similarly named
`rustune-bin` on AUR is a different application. Stop any running Rustune service
before switching versions. Download the [Arch package](https://github.com/w3ziqv/rustune/releases/download/v0.9.0/rustune-applemusic-bin-0.9.0-3-x86_64.pkg.tar.zst).
Check its SHA-256 digest and install it from the download directory.

```sh
echo '4d9796cd2048f29872874f83e61eee13efbfc8729b5d9a140162ea32b966a556  rustune-applemusic-bin-0.9.0-3-x86_64.pkg.tar.zst' | sha256sum -c - &&
  sudo pacman -U ./rustune-applemusic-bin-0.9.0-3-x86_64.pkg.tar.zst
/usr/bin/rustune --version
/usr/bin/rustune doctor
/usr/bin/rustune
```

Stop a running systemd user service with `systemctl --user stop rustune.service` before upgrading.
For a standalone daemon, use `rustune ctl shutdown` after closing your TUI.
Check the service version in `doctor` after starting the new build.
A compatible helper protocol alone does not establish that the daemon has restarted.

Use `:update` for future releases or repeat `pacman -U` with the new filename.
For a new build such as 0.9.0-2 to 0.9.0-3, use the local
package command above. A standalone package
does not register an update repository. This project has not published an AUR
entry or a pacman repository for this recipe.

Alternatively, from a checkout containing the [recipe](../packaging/arch/rustune-applemusic-bin/PKGBUILD),
install `base-devel` and run the following as a regular user from the repository root.
Review the recipe before running it.

```sh
cd packaging/arch/rustune-applemusic-bin
makepkg -si
```

The recipe checks the release archive and installs both executables under
`/usr/bin` without compiling Rust. It also installs an optional systemd user unit
without enabling it. For updates, pull the updated recipe, review it and repeat
`makepkg -si`. [Packaging notes](../packaging/arch/README.md) cover distribution.

If you previously used the home installer, check `type -a rustune` and
`systemctl --user cat rustune.service`. A previous executable or user unit
in your home directory can take precedence. Back up any old launchers before
moving them aside. After changing PATH or moving a launcher, run `hash -r`
in Bash and check `command -v rustune`. If a user unit overrides the packaged
one, check its `ExecStart` before restarting the service. Run
`systemctl --user daemon-reload` after changing a unit.
Keep your XDG data, configuration and cache. Use
`/usr/bin/rustune login` for initial setup and `/usr/bin/rustune` to launch.
Playback still needs a subscription, valid credentials and a compatible
user-supplied CDM.

## Updates inside Rustune

Press `7` and choose **Check for updates** or type `:update`. The client checks
the 20 most recent entries in the public GitHub Releases feed for
`w3ziqv/rustune`. It compares numeric `vMAJOR.MINOR.PATCH` tags, including
published GitHub prereleases. Drafts, development suffixes and downgrades
are excluded. Running an unpublished build can therefore show “up to date”.

At startup the TUI checks asynchronously. Successful checks cache a version
for 24 hours. Set `check_updates = false` in config.toml or launch with
`RUSTUNE_NO_UPDATE_CHECK=1` to skip automatic checks. The command still works.
Requests identify Rustune and its version. They send no Apple credentials,
playlist data or GitHub token. GitHub receives the connection's public IP.

When the badge appears, click it to review the update. Click **Y Update** or
press **Y** to download. Esc cancels before installation. The client
rechecks the release, limits the download to 32 MiB and compares its size and
SHA-256 with the GitHub asset metadata. This trusts GitHub and the publisher.
A digest does not replace a publisher signature. Missing data, changed versions
or a failed check leave the current installation running.

- The managed home installation uses the shared installer bundled into the
  client and `/usr/bin/python3`. It tests both programs and switches the
  active pair together. Close any other Rustune clients first.
- The Arch installation checks ownership of `/usr/bin/rustune`, the downloaded
  package name and version. It hands over to `sudo pacman -U` in your terminal.
  Review the transaction before confirming. Rustune never collects a password
  or bypasses the system signature policy. Use the local package command
  if sudo is unavailable.
- Other installations show the release and leave file replacement to the
  original package manager or a source build.

Installation stops the service, including playback for other clients.
After success Rustune opens again. If an install fails after shutdown,
reopen the previous build and run `rustune doctor`.

## Prebuilt release

On x86_64 GNU/Linux with glibc 2.39 or newer, run this command as your regular
user. It uses Bash, curl, Python 3.9 or newer, and a working HTTPS certificate
store.

```bash
bash -c 'set -eu
work=$(mktemp -d)
cleanup() { rm -f -- "$work/install.py"; rmdir -- "$work"; }
trap cleanup EXIT
curl --disable --fail --silent --show-error --location --proto "=https" --proto-redir "=https" --connect-timeout 15 --max-time 60 --max-filesize 65536 \
  https://raw.githubusercontent.com/w3ziqv/rustune/v0.9.0/scripts/install.py -o "$work/install.py"
python3 "$work/install.py"'
```

This installs `rustune` and its matching `rustune-audio` in `~/.local/bin`. The
installer downloads the archive from the v0.9.0 GitHub Release, checks its
SHA-256 against the value pinned in the installer, and tests both executables
before switching the active pair. Run `~/.local/bin/rustune doctor` after
installation. To use the short `rustune` command, put `~/.local/bin` before
any older installation on your PATH.

The prebuilt pair uses glibc (ELF symbol requirement `GLIBC_2.39`),
`libgcc_s.so.1`, `libstdc++.so.6`, ALSA `libasound.so.2`, and OpenSSL 3
(`libssl.so.3`, `libcrypto.so.3`). On Ubuntu 24.04 the corresponding packages
include `libc6`, `libgcc-s1`, `libstdc++6`, `libasound2t64` and `libssl3t64`.
Use a UTF-8 terminal, a session D-Bus for desktop controls, an ALSA-compatible
output and the playback prerequisites below. The archive supports x86_64 glibc
only. For other Linux targets, try the source build below with target-native
development libraries and verify the result with `doctor`.

### Update or migrate a manual install

Close the TUI and run `rustune ctl shutdown` if the service is running. If you
use a systemd user unit, stop it with `systemctl --user stop rustune.service`
before upgrading. The installer refuses to proceed while a Rustune process is
active for your user. It leaves process control to you.

Run the install command from the release you want. Managed installs switch
both binaries together through `~/.local/bin/.rustune-managed/current`.
Previous pairs stay in `~/.local/bin/.rustune-managed/releases`. If the
installer exits with code 2, the new pair is active and persistence after a
crash could not be confirmed. Check the filesystem and retry the same command.

If you copied the two binaries into `~/.local/bin` by hand, move both into
a backup directory before running the installer. This also applies to old
symlinks at those paths. For binaries installed elsewhere, check that
`command -v rustune` resolves to the install you intend to use.

The installer needs neither sudo nor a compiler. Your PATH, shell files,
configuration, token, queue and CDM stay as they were. Set up playback
separately using the steps below.

## Build from source

Linux only, stable Rust1.99.1 (minimum1.99), a UTF-8 terminal and D-Bus.
The source release does not contain credentials or a proprietary CDM.

On Debian/Ubuntu, install the native build dependencies:

```sh
sudo apt-get update
sudo apt-get install build-essential pkg-config python3 libasound2-dev libssl-dev libclang-dev dbus
```

On Arch Linux:

```sh
sudo pacman -S --needed base-devel python clang alsa-lib openssl dbus
```

Build from the repository root:

```sh
scripts/build-slim-audio.sh
rustune_source_bin="$HOME/.local/opt/rustune-source/bin"
install -Dm755 target/release/rustune "$rustune_source_bin/rustune"
install -Dm755 target/release/rustune-audio "$rustune_source_bin/rustune-audio"
"$rustune_source_bin/rustune" doctor
```

The source build uses a separate prefix so it can coexist with a managed
install in `~/.local/bin`. Run `"$rustune_source_bin/rustune" init`,
`"$rustune_source_bin/rustune" login` and `"$rustune_source_bin/rustune"` as
needed. Close the running TUI and daemon before switching between builds.
Both builds use the same XDG Rustune state by default.

The script downloads and verifies checksum-pinned FFmpeg 9.0.3, builds a private
AAC/MOV/HTTPS subset and both Rust executables. It requires network access for
public source/dependencies. Artifacts live under `~/.cache/rustune-build` or
`RUSTUNE_BUILD_CACHE`; system FFmpeg is unchanged. To use installed FFmpeg 9
libraries instead, install its development headers and use
`cargo build --locked --release`. Keep `rustune-audio` beside `rustune`.

Install your compatible signed `libwidevinecdm.so` at
`${XDG_CACHE_HOME:-$HOME/.cache}/rustune/drm/libwidevinecdm.so`. Set both
`rustune` and `drm` directories to `0700` and the file to `0600`. Follow
the [local CDM checks](configuration.md#local-cdm-checks) when upgrading. This proprietary
module is not redistributed or installed by the build script. Playback requires
an active Apple Music subscription and an accepted Media User Token. Application
authorization is fetched anonymously from Apple's public site and cached privately.
No browser or Music Assistant runtime is used.

Token entry shows bounded dots and a character count. Enter saves privately;
Esc cancels. Local token storage does not verify Apple account acceptance.
Run `rustune doctor` or `rustune doctor --json` to check the local installation.
Settings → Audio information displays the same checks. The protocol probe runs
before CDM loading or network access. Install a matching pair of binaries if
the helper is missing, incompatible or fails to answer within one second.
Never add tokens, private caches or the CDM to source control.

To update, close the old TUI, run `rustune ctl shutdown` if a service is running,
replace both executables in the source prefix, then reopen the intended build. Use the install command above for managed installations.
Queue/configuration/token files
remain in their XDG directories. Already running processes use their old executable
until stopped. Avoid replacing an executable during active playback.

For explicit service operation, use `rustune daemon` or install
`packaging/rustune.service` as a systemd user unit. Packaging examples are
starting points, not a published AUR package.

## Package the release

On Ubuntu 24.04 x86_64, install the build dependencies above, then use
`scripts/build-slim-audio.sh` and `scripts/package-release.sh target/release dist`.
If you set `CARGO_TARGET_DIR`, pass its `release` directory instead. The packer
checks version, ELF architecture and slim linking. It fixes tar entry order,
timestamps, ownership and modes and omits the gzip timestamp and filename.
Packaging the same binaries with the same GNU tar and gzip produces identical
archive bytes. Run `sha256sum -c` from the output directory. The binary archive's
digest must match `SHA256` in `scripts/install.py` at the release tag.

CI runs `scripts/verify-release.py --candidate` on locally built artifacts. This
mode trusts the build and computes its own archive digest. Never use it to
approve an upload or run binaries downloaded from an untrusted source.

For the release check, place the pinned FFmpeg source archive in the same
directory as the binary archive and its checksum. Use Python 3.11 or later
and a clean checkout of the exact revision to be tagged. Stop any running
Rustune processes before the installer tests. Record `build_commit=$(git rev-parse HEAD)`
in a clean tree before building. Update the version numbers before this step.
After building, change only the archive pins in the installer, Arch recipe and
generated `.SRCINFO`, plus documentation. Commit those changes before verifying.

```sh
python3 -B scripts/verify-release.py --build-commit "$build_commit" dist > dist/verification.json
```

The default check compares the three package versions, archive pin, checksum
file, Arch metadata, license and service digests, and FFmpeg source pin. It exercises the installer offline in a temporary
profile, then checks the files again. The JSON report records the verification
commit, file hashes and packages in Cargo.lock. It does not attest to the
origin of the build or identify every dynamically linked library.
Keep the three verified files unchanged. To support in-app updates on Arch,
also attach one tested [Arch binary package](../packaging/arch/README.md)
built from the same archive. Its name must be
`rustune-applemusic-bin-VERSION-PKGREL-x86_64.pkg.tar.zst`, with a positive
integer PKGREL. Check its digest separately. The updater requires GitHub
asset SHA-256 metadata on the matching package.
Run the same check on the downloaded release assets before announcing them.

The release's audio helper uses FFmpeg 9.0.3 under the LGPL (2.1 or later).
Publish the exact `ffmpeg-9.0.3.tar.xz` downloaded by the build script alongside
the binaries and checksum. The source archive includes the license. The tagged
Rustune source and `scripts/build-slim-audio.sh` contain the application source
and configure options needed to rebuild and relink with a compatible FFmpeg
build. To relink against changes, edit the unpacked FFmpeg source in a fresh
build cache after verifying and extracting the pinned source archive, then run
the build script with that cache before its FFmpeg install directory exists.
