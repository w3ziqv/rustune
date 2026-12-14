#!/usr/bin/env python3
"""Offline negative tests for the publication checks. No executable is launched."""
import hashlib
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch

import install

verify = runpy.run_path(str(Path(__file__).with_name("verify-release.py")))
inspect = verify["inspect"]


class ReleaseTest(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        for name in ("Cargo.toml", "audio/Cargo.toml", "crates/core/Cargo.toml"):
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(f'[package]\nversion = "{install.VERSION}"\n')
        self.archive = self.root / install.ASSET
        self.archive.write_bytes(b"fixture pair")
        sha = hashlib.sha256(self.archive.read_bytes()).hexdigest()
        self.enterContext(patch.object(install, "SHA256", sha))
        self.checksum = self.root / (install.ASSET + ".sha256")
        self.checksum.write_text(f"{sha}  {install.ASSET}\n")
        self.source = self.root / "ffmpeg-1.0.tar.xz"
        self.source.write_bytes(b"fixture source")
        script = self.root / "scripts/build-slim-audio.sh"
        script.parent.mkdir()
        script.write_text("rustune_version=1.0\n"
                          f"expected='{hashlib.sha256(self.source.read_bytes()).hexdigest()}'\n")

    def test_candidate_pin_exception_is_explicit(self):
        self.assertEqual(len(inspect(self.root, root=self.root, candidate=False)), 3)
        with patch.object(install, "SHA256", "0" * 64):
            with self.assertRaisesRegex(SystemExit, "installer pin"):
                inspect(self.root, root=self.root, candidate=False)
            self.assertEqual(len(inspect(self.root, root=self.root, candidate=True)), 3)

    def test_wrong_version(self):
        (self.root / "audio/Cargo.toml").write_text('[package]\nversion = "wrong"\n')
        with self.assertRaisesRegex(SystemExit, "Version mismatch"):
            inspect(self.root, root=self.root, candidate=False)

    def test_extra_checksum_line(self):
        self.checksum.write_text(self.checksum.read_text() * 2)
        with self.assertRaisesRegex(SystemExit, "Checksum file"):
            inspect(self.root, root=self.root, candidate=False)

    def test_wrong_or_missing_source(self):
        self.source.write_bytes(b"changed")
        with self.assertRaisesRegex(SystemExit, "FFmpeg source"):
            inspect(self.root, root=self.root, candidate=True)
        self.source.unlink()
        with self.assertRaisesRegex(SystemExit, "regular file"):
            inspect(self.root, root=self.root, candidate=False)


if __name__ == "__main__":
    unittest.main()
