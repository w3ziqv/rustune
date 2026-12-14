# Maintaining the Arch binary package

The recipe packages the two executables from the same GitHub Release. It does
not compile Rust or bundle Widevine. Keep the name `rustune-applemusic-bin`.
The AUR name `rustune-bin` belongs to a different project with the same command.

## Update the recipe

1. Set `pkgver` to the released version without the leading v and reset
   `pkgrel` to 1. For a packaging-only change, increment `pkgrel` instead.
2. Use the archive SHA-256 from the verified release installer. Check the two
   remaining digests against `LICENSE` and `packaging/rustune.service` at that
   tag. Review changes to the service command and shared libraries.
3. On Arch, as a regular user with base-devel, run the following in a clean
   checkout from the project root.

```sh
cd packaging/arch/rustune-applemusic-bin
makepkg --printsrcinfo > .SRCINFO
makepkg --verifysource
makepkg --cleanbuild --syncdeps
pacman -Qip ./*.pkg.tar.zst
pacman -Qlp ./*.pkg.tar.zst
```

Check the version and run `/usr/bin/rustune doctor` in a disposable Arch
environment. Review the dependency list against the current Arch repositories,
including the OpenSSL 3 ABI. Never add credentials, local caches, CDM files or
build outputs to Git. For AUR distribution, submit only the reviewed PKGBUILD
and .SRCINFO in the separate AUR package repository after checking ownership
and availability. Keep the recipe current for each release.

## Optional signed pacman repository

For direct updates with `pacman -Syu`, maintain a separate HTTPS repository.
Sign each tested package and the repository database with your own trusted
release key. In a private staging copy of the repository, place the reviewed
package alongside the existing database. For example, with `pkg` set to the
exact package filename and `key` to the release key fingerprint, run

```sh
gpg --local-user "$key" --detach-sign "$pkg"
repo-add --sign --key "$key" rustune.db.tar.gz "$pkg"
gpg --verify "$pkg.sig" "$pkg"
gpg --verify rustune.db.sig rustune.db
```

Publish packages and signatures before switching the database. Serve the
`rustune.db` and `rustune.db.sig` aliases as actual file contents. Keep older
packages available for clients with cached databases. Publish the release
fingerprint through an independent trusted channel and require signature
checks for packages and databases (`SigLevel = Required`). Test a fresh
install and a full upgrade before announcing the endpoint. A database on
disk or an AUR entry alone cannot provide pacman sync updates.
