#!/usr/bin/env python3
"""Offline release checks. No upload, credentials, or GitHub API access."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib

import install

ROOT = Path(__file__).resolve().parents[1]


def require(condition, reason):
    if not condition:
        raise SystemExit(reason)


def digest(path):
    require(path.is_file() and not path.is_symlink(), f"Expected regular file {path.name}")
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def inspect(directory, *, candidate, root=ROOT):
    for manifest in ("Cargo.toml", "audio/Cargo.toml", "crates/core/Cargo.toml"):
        package = tomllib.loads((root / manifest).read_text())["package"]
        require(package["version"] == install.VERSION, f"Version mismatch in {manifest}")
    archive = directory / install.ASSET
    checksum = directory / (install.ASSET + ".sha256")
    actual = digest(archive)
    if not candidate:
        require(actual == install.SHA256, "Archive differs from installer pin")
    sidecar_hash = digest(checksum)
    expected = f"{actual}  {install.ASSET}\n".encode()
    require(checksum.stat().st_size == len(expected) and checksum.read_bytes() == expected,
            "Checksum file must name and verify this archive only")

    build = (root / "scripts/build-slim-audio.sh").read_text()
    versions = re.findall(r"^rustune_version=([0-9.]+)$", build, re.M)
    pins = re.findall(r"^expected='([0-9a-f]{64})'$", build, re.M)
    require(len(versions) == len(pins) == 1, "Cannot identify FFmpeg version and pin")
    source = directory / f"ffmpeg-{versions[0]}.tar.xz"
    require(digest(source) == pins[0], "FFmpeg source differs from build pin")
    return {archive.name: actual, checksum.name: sidecar_hash, source.name: pins[0]}


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--candidate", action="store_true",
                        help="CI only: test a trusted local build before the installer pin is set")
    args = parser.parse_args()
    directory = args.directory.resolve()
    commit = git("rev-parse", "HEAD")
    require(not git("status", "--porcelain", "--untracked-files=no"),
            "Commit tracked changes before verifying release files")
    hashes = inspect(directory, candidate=args.candidate)
    env = dict(os.environ, RUSTUNE_TEST_RELEASE_ARCHIVE=str(directory / install.ASSET),
               RUSTUNE_TEST_PINNED_SHA="0" if args.candidate else "1")
    subprocess.run([sys.executable, "-B", "scripts/test-install.py"],
                   cwd=ROOT, env=env, check=True, stdout=sys.stderr)
    require(hashes == inspect(directory, candidate=args.candidate),
            "Artifacts changed during verification")
    require(git("rev-parse", "HEAD") == commit and
            not git("status", "--porcelain", "--untracked-files=no"),
            "Checkout changed during verification")
    packages = tomllib.loads((ROOT / "Cargo.lock").read_text())["package"]
    print(json.dumps({
        "verification_commit": commit, "version": install.VERSION,
        "mode": "candidate" if args.candidate else "installer_pin",
        "sha256": hashes, "executables": install.PROGRAMS,
        "locked_packages": sorted(f'{p["name"]} {p["version"]}' for p in packages),
    }, indent=2))


if __name__ == "__main__":
    main()
