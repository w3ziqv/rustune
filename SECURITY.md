# Security

## Supported builds

Fixes target the current development branch and the most recent prerelease.
There is no long-term support branch. Update the client and audio helper together.
Keep system libraries and your separately obtained Widevine module up to date.

## Reporting a concern

Use **Security → Report a vulnerability** on the
[repository](https://github.com/w3ziqv/rustune/security) if GitHub offers that
option. At the time of the 0.9.0 candidate, private vulnerability reporting
was disabled and no alternative private address had been confirmed.

If no private channel is listed, ask the maintainer to arrange one. Keep the
request generic. Wait for a verified private contact before providing technical
details. Never post a vulnerability report, proof of concept or sensitive logs
in a public issue or chat.

Useful information includes the Rustune version, Linux distribution, installation
method, component, impact and minimal steps using synthetic data. Review
`rustune doctor --json` locally before sharing anything. Remove personal paths,
process identifiers and details that identify an account or library. Never
include credentials, HTTP headers, private queues, playlists, caches, core dumps,
the CDM binary or your configuration directory. Revoke exposed credentials
with their issuer. Local logout removes the local copy only.

## Verifying a download

Check the archive against the pin from a trusted copy of the versioned installer.
A checksum downloaded with the file can detect corruption. It cannot establish
who produced the file. See [release checks](docs/installation.md#package-the-release).
