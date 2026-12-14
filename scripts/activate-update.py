# Appended to the local installer library at build time. No remote code is run.
def activate():
    global VERSION
    archive = Path(sys.argv[1])
    VERSION, expected = sys.argv[2:4]
    destination = Path.home() / ".local/bin"
    try:
        check_platform()
        if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", VERSION):
            raise InstallError("Invalid version")
        if managed_target(destination / MANAGED) is None:
            raise InstallError("Managed installation missing")
        with archive.open("rb") as source:
            data = source.read(MAX_ARCHIVE + 1)
        if len(data) > MAX_ARCHIVE or hashlib.sha256(data).hexdigest() != expected:
            raise InstallError("SHA-256 mismatch")
        with tempfile.TemporaryDirectory() as work:
            pair = Path(work) / "pair"
            pair.mkdir(mode=0o700)
            verified = Path(work) / "release.tar.gz"
            verified.write_bytes(data)
            unpack(verified, pair)
            install(pair, destination)
    finally:
        archive.unlink(missing_ok=True)
        archive.parent.rmdir()
    executable = destination / "rustune"
    os.execv(executable, [str(executable)])


if __name__ == "__main__":
    try:
        activate()
    except (OSError, ValueError, InstallError, EOFError, tarfile.TarError) as error:
        sys.exit(f"Rustune update failed: {error}")
