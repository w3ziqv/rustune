#!/usr/bin/env python3
"""Offline PTY checks for artwork selection and input handoff. Requires pyte."""

import codecs
from contextlib import contextmanager
import os
from pathlib import Path
import pty
import select
import subprocess
import sys
import tempfile
import termios
import time

import pyte

KITTY = b"\x1b_Gi=31;OK\x1b\\"
CELL = b"\x1b[6;20;10t"
END = b"\x1b[0n"
FULL = KITTY + CELL + END


def check(binary, env, name, reply, expected, *, late=b"", change_to=None, **hints):
    master, slave = pty.openpty()
    termios.tcsetwinsize(slave, (37, 120))
    proc = subprocess.Popen(
        [binary],
        stdin=slave,
        stdout=slave,
        stderr=slave,
        env={**env, **hints},
        start_new_session=True,
    )
    screen = pyte.Screen(120, 37)
    stream = pyte.Stream(screen)
    decoder = codecs.getincrementaldecoder("utf-8")("replace")
    raw = bytearray()

    def wait_for(predicate, label):
        deadline = time.monotonic() + 3
        while not predicate():
            assert time.monotonic() < deadline and proc.poll() is None, (name, label)
            if select.select([master], [], [], 0.02)[0]:
                data = os.read(master, 65536)
                raw.extend(data)
                stream.feed(decoder.decode(data))

    try:
        if "TMUX" not in hints and "STY" not in hints:
            wait_for(lambda: b"\x1b[5n" in raw, "probe")
        else:
            wait_for(lambda: b"RUSTUNE" in raw, "first frame")
            assert b"\x1b[5n" not in raw
        start = time.monotonic()
        os.write(master, b"/x" + reply)
        wait_for(lambda: b"RUSTUNE" in raw, "first frame")
        elapsed = time.monotonic() - start
        # Allow scheduling/render overhead beyond the 150 ms probe budget.
        assert elapsed < 0.6, (name, elapsed)
        os.write(master, late + b"yz")
        wait_for(
            lambda: screen.display[-1].startswith("/ xyz  ["),
            "typed text",
        )
        os.write(master, b"\x1b")
        wait_for(
            lambda: all("/ xyz" not in line for line in screen.display), "close search"
        )
        os.write(master, b"7")
        label = "Artwork style: " + expected
        wait_for(lambda: any(label in line for line in screen.display), label)
        if change_to:
            os.write(master, b"\x1b[B" * 10 + b"\r")
            target = "Artwork style: " + change_to
            wait_for(lambda: any(target in line for line in screen.display), target)
        os.write(master, b"q")
        assert proc.wait(timeout=3) == 0
        print(f"{name}: {expected}, first frame {elapsed * 1000:.0f} ms")
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()
        os.close(slave)
        os.close(master)


@contextmanager
def service(binary, env):
    sock = Path(env["XDG_RUNTIME_DIR"]) / "rustune/service.sock"
    sock.unlink(missing_ok=True)
    with subprocess.Popen(
        [binary, "daemon"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
    ) as daemon:
        try:
            for _ in range(150):
                if sock.exists():
                    break
                time.sleep(0.02)
            assert daemon.poll() is None and sock.exists()
            yield
        finally:
            daemon.terminate()


def main(binary):
    with tempfile.TemporaryDirectory(prefix="rustune-probe-") as home:
        env = dict(
            HOME=home,
            XDG_RUNTIME_DIR=home,
            TERM="xterm-256color",
            LANG="C.UTF-8",
            DBUS_SESSION_BUS_ADDRESS="unix:path=/nonexistent-rustune-bus",
        )
        subprocess.run([binary, "init"], env=env, check=True, stdout=subprocess.DEVNULL)
        config = Path(home) / ".config/rustune/config.toml"
        before = config.read_bytes()
        assert b'artwork_style = "auto"' in before
        with service(binary, env):
            check(binary, env, "Kitty", FULL, "Auto → Kitty")
            check(binary, env, "silent", b"", "Auto → Halfblocks")
            check(binary, env, "Kitty again", FULL, "Auto → Kitty")
            check(binary, env, "no cell", KITTY + END, "Auto → Halfblocks")
            check(binary, env, "no status", KITTY + CELL, "Auto → Halfblocks")
            check(binary, env, "late", b"", "Auto → Halfblocks", late=FULL)
            check(binary, env, "split", KITTY[:8], "Auto → Halfblocks", late=FULL[8:])
            check(
                binary, env, "iTerm2", CELL + END, "Auto → iTerm2", TERM_PROGRAM="WezTerm"
            )
            check(binary, env, "tmux", b"", "Auto → Halfblocks", TMUX="test")
            check(binary, env, "screen", b"", "Auto → Halfblocks", STY="test")
            assert config.read_bytes() == before, "probe changed shared preferences"
            check(binary, env, "choose pixels", FULL, "Auto → Kitty", change_to="Pixelated")

        for style, reply, expected, target in [
            ("pixelated", FULL, "Pixelated", "Smooth → Kitty"),
            ("smooth", END, "Smooth → unavailable", "Auto → Halfblocks"),
            ("auto", FULL, "Auto → Kitty", None),
        ]:
            assert f'artwork_style = "{style}"' in config.read_text()
            with service(binary, env):
                check(binary, env, style + " restart", reply, expected, change_to=target)
        assert config.read_bytes() == before, "only the style should change"


if __name__ == "__main__":
    main(str(Path(sys.argv[1]).resolve()))
