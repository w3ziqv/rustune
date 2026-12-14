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


ARCH = "packaging/arch/rustune-applemusic-bin"


def check_arch(root):
    """Read the recipe as data. Never source an executable shell recipe here."""
    recipe = (root / ARCH / "PKGBUILD").read_text()
    metadata = (root / ARCH / ".SRCINFO").read_text().splitlines()
    fields = [line.strip().partition(" = ") for line in metadata]
    expected = [install.SHA256, digest(root / "LICENSE"), digest(root / "packaging/rustune.service")]
    require(re.findall(r"^pkgver=(.*)$", recipe, re.M) == [install.VERSION] and
            [v for k, _, v in fields if k == "pkgver"] == [install.VERSION],
            "Arch package version mismatch")
    pins = re.findall(r"^sha256sums=\(([^)]*)\)", recipe, re.M)
    require(len(pins) == 1 and pins[0].split() == [repr(pin) for pin in expected] and
            [v for k, _, v in fields if k == "sha256sums"] == expected and
            [v for k, _, v in fields if k == "source"][:1] == [install.URL],
            "Arch release URL or checksums differ from the verified inputs")


def normalize_pin(text):
    return re.sub(r'(?m)^(SHA256 = "|sha256sums=\(\x27|\s*sha256sums = )[a-f0-9]{64}',
                  r'\1<PIN>', text, count=1)


def check_build_commit(commit):
    require(re.fullmatch(r"[a-f0-9]{40}", commit), "Expected a full build commit SHA")
    require(git("merge-base", commit, "HEAD") == commit, "Build commit must be an ancestor")
    for path in git("diff", "--no-renames", "--name-only", commit, "HEAD").splitlines():
        if path in {"README.md", "CHANGELOG.md", "SECURITY.md"} or path.startswith("docs/"):
            continue
        require(path in {"scripts/install.py", f"{ARCH}/PKGBUILD", f"{ARCH}/.SRCINFO"},
                f"Code changed since build: {path}")
        modes = [git("ls-tree", ref, "--", path).split(" ", 1)[0] for ref in (commit, "HEAD")]
        require(modes[0] == modes[1] and modes[0] in {"100644", "100755"},
                f"Changed file type or mode in {path}")
        before, after = (subprocess.check_output(["git", "show", f"{ref}:{path}"], cwd=ROOT)
                         .decode("utf-8") for ref in (commit, "HEAD"))
        require(normalize_pin(before) == normalize_pin(after), f"Non-pin change in {path}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--candidate", action="store_true",
                        help="CI only: test a trusted local build before the installer pin is set")
    parser.add_argument("--build-commit", help="full SHA used to build the binaries before pinning")
    args = parser.parse_args()
    directory = args.directory.resolve()
    commit = git("rev-parse", "HEAD")
    require(not git("status", "--porcelain", "--untracked-files=no"),
            "Commit tracked changes before verifying release files")
    hashes = inspect(directory, candidate=args.candidate)
    if args.build_commit:
        check_build_commit(args.build_commit)
    if not args.candidate:
        check_arch(ROOT)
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
        "build_commit": args.build_commit, "verification_commit": commit, "version": install.VERSION,
        "mode": "candidate" if args.candidate else "installer_pin",
        "sha256": hashes, "executables": install.PROGRAMS,
        "locked_packages": sorted(f'{p["name"]} {p["version"]}' for p in packages),
    }, indent=2))


if __name__ == "__main__":
    main()
