//! Anonymous release discovery. The cache is a hint, never a download authority.
mod install;
use crate::config::{Paths, private_write};
use anyhow::{Context, Result, ensure};
pub use install::{Channel, Download};
use reqwest::{Client, redirect::Policy};
use ring::digest::{SHA256, digest};
use semver::Version;
use serde::Deserialize;
use std::{path::Path, time::Duration};

#[cfg(test)]
mod tests;

const API: &str = "https://api.github.com/repos/w3ziqv/rustune/releases?per_page=20";
const INSTALLED: &str = env!("CARGO_PKG_VERSION");
const MAX_SIZE: usize = 32 * 1024 * 1024;
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: usize,
    digest: Option<String>,
}
fn numeric(value: &str) -> Option<Version> {
    let version = Version::parse(value).ok()?;
    (version.pre.is_empty() && version.build.is_empty()).then_some(version)
}
fn latest(data: &[u8], installed: &str) -> Result<Option<Release>> {
    let installed = Version::parse(installed)?;
    let releases: Vec<Release> = serde_json::from_slice(data)?;
    Ok(releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let version = numeric(r.tag_name.strip_prefix('v')?)?;
            (version > installed).then_some((version, r))
        })
        .max_by_key(|(v, _)| v.clone())
        .map(|(_, r)| r))
}
impl Release {
    fn version(&self) -> &str {
        &self.tag_name[1..]
    }
    fn asset(&self, channel: Channel) -> Result<&Asset> {
        let mut found = self
            .assets
            .iter()
            .filter(|a| channel.matches(&a.name, self.version()));
        let asset = found.next().context("No compatible package on GitHub")?;
        ensure!(
            found.next().is_none()
                && asset.state == "uploaded"
                && (1..=MAX_SIZE).contains(&asset.size),
            "Invalid release asset"
        );
        asset.hash()?;
        Ok(asset)
    }
}
impl Asset {
    fn hash(&self) -> Result<&str> {
        self.digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .context("Missing SHA-256")
    }
    fn verify(&self, data: &[u8]) -> Result<()> {
        use std::fmt::Write;
        ensure!(data.len() == self.size, "Incomplete download");
        let mut actual = String::with_capacity(64);
        for b in digest(&SHA256, data).as_ref() {
            write!(actual, "{b:02x}")?;
        }
        ensure!(
            actual.eq_ignore_ascii_case(self.hash()?),
            "SHA-256 mismatch"
        );
        Ok(())
    }
}

fn trusted(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "api.github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            )
        )
}
// Do not pin Tokio's blocking pool on getaddrinfo. A disconnected machine
// can take several seconds to resolve a name even after the TUI has quit.
struct UpdateDns;
impl reqwest::dns::Resolve for UpdateDns {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        use std::net::ToSocketAddrs;
        Box::pin(async move {
            let (send, recv) = tokio::sync::oneshot::channel();
            std::thread::Builder::new()
                .name("release-dns".into())
                .spawn(move || {
                    let _ = send.send((name.as_str(), 0).to_socket_addrs());
                })?;
            let addresses: reqwest::dns::Addrs = Box::new(recv.await??);
            Ok(addresses)
        })
    }
}
fn client() -> Result<Client> {
    Ok(Client::builder()
        .dns_resolver(std::sync::Arc::new(UpdateDns))
        .user_agent(concat!("Rustune/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(Duration::from_secs(5))
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() < 4 && trusted(attempt.url()) {
                attempt.follow()
            } else {
                attempt.error("Unexpected release redirect")
            }
        }))
        .build()?)
}
async fn fetch(client: &Client, url: &str, limit: usize, seconds: u64) -> Result<Vec<u8>> {
    let mut response = client
        .get(url)
        .timeout(Duration::from_secs(seconds))
        .send()
        .await?;
    ensure!(
        response.status() == reqwest::StatusCode::OK
            && response.content_length().is_none_or(|n| n <= limit as u64),
        "GitHub request failed"
    );
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            chunk.len() <= limit - data.len(),
            "Release response too large"
        );
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}
async fn discover(client: &Client) -> Result<Option<Release>> {
    latest(&fetch(client, API, 2 * 1024 * 1024, 10).await?, INSTALLED)
}
fn cached(path: &Path) -> Option<Option<String>> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file()
        || meta.len() > 64
        || meta.modified().ok()?.elapsed().ok()? >= Duration::from_secs(86400)
    {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let v = numeric(&text)?;
    Some((v > numeric(INSTALLED)?).then_some(text))
}
pub(crate) async fn check(paths: &Paths, force: bool) -> Result<Option<String>> {
    let path = paths.cache.join(format!("release-{INSTALLED}"));
    if !force && let Some(v) = cached(&path) {
        return Ok(v);
    }
    let result = discover(&client()?).await?.map(|r| r.version().to_owned());
    let _ = private_write(&path, result.as_deref().unwrap_or(INSTALLED).as_bytes());
    Ok(result)
}
pub(crate) async fn download(channel: Channel, version: &str) -> Result<Download> {
    let client = client()?;
    let release = discover(&client)
        .await?
        .filter(|r| r.version() == version)
        .context("Release changed. Check again.")?;
    let asset = release.asset(channel)?;
    let url = format!(
        "https://github.com/w3ziqv/rustune/releases/download/v{version}/{}",
        asset.name
    );
    let bytes = fetch(&client, &url, asset.size, 120).await?;
    asset.verify(&bytes)?;
    let v = version.to_owned();
    tokio::task::spawn_blocking(move || {
        Download::stage(channel, &v, release.asset(channel)?, &bytes)
    })
    .await?
}
