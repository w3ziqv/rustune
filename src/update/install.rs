use super::*;
use std::{os::unix::process::CommandExt, path::PathBuf, process::Command};
use tempfile::TempDir;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Home,
    Arch,
    Manual,
}
impl Channel {
    pub fn detect() -> Self {
        if !cfg!(all(target_arch = "x86_64", target_env = "gnu")) {
            return Self::Manual;
        }
        let Ok(exe) = std::env::current_exe() else {
            return Self::Manual;
        };
        if exe == Path::new("/usr/bin/rustune") && Path::new("/usr/bin/pacman").is_file() {
            return Self::Arch;
        }
        if let Some(home) = std::env::var_os("HOME") {
            let bin = PathBuf::from(home).join(".local/bin");
            if bin.join("rustune").canonicalize().as_ref().ok() == Some(&exe)
                && exe.starts_with(bin.join(".rustune-managed/releases"))
                && Path::new("/usr/bin/python3").is_file()
            {
                return Self::Home;
            }
        }
        Self::Manual
    }
    pub(super) fn matches(self, name: &str, v: &str) -> bool {
        match self {
            Self::Home => name == format!("rustune-v{v}-x86_64-unknown-linux-gnu.tar.gz"),
            Self::Arch => name
                .strip_prefix(&format!("rustune-applemusic-bin-{v}-"))
                .and_then(|s| s.strip_suffix("-x86_64.pkg.tar.zst"))
                .is_some_and(|s| {
                    !s.starts_with('0')
                        && s.bytes().all(|c| c.is_ascii_digit())
                        && s.parse::<u32>().is_ok()
                }),
            Self::Manual => false,
        }
    }
}
pub struct Download {
    dir: TempDir,
    filename: String,
    channel: Channel,
    version: String,
    hash: String,
}
impl Download {
    pub(super) fn stage(
        channel: Channel,
        version: &str,
        asset: &Asset,
        data: &[u8],
    ) -> Result<Self> {
        ensure!(
            channel.matches(&asset.name, version) && numeric(version).is_some(),
            "Invalid package"
        );
        let dir = tempfile::Builder::new()
            .prefix("rustune-update-")
            .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .tempdir()?;
        let path = dir.path().join(&asset.name);
        std::fs::write(&path, data)?;
        if channel == Channel::Arch {
            let info = Command::new("/usr/bin/pacman")
                .env("LC_ALL", "C")
                .arg("-Qp")
                .arg(&path)
                .output()?;
            let release = asset
                .name
                .trim_start_matches("rustune-applemusic-bin-")
                .trim_end_matches("-x86_64.pkg.tar.zst");
            ensure!(
                info.status.success()
                    && info.stdout == format!("rustune-applemusic-bin {release}\n").as_bytes(),
                "Incorrect package metadata"
            );
            let owner = Command::new("/usr/bin/pacman")
                .args(["-Qqo", "/usr/bin/rustune"])
                .output()?;
            ensure!(
                owner.status.success() && owner.stdout == b"rustune-applemusic-bin\n",
                "Unexpected package owner"
            );
        }
        Ok(Self {
            dir,
            filename: asset.name.clone(),
            channel,
            version: version.into(),
            hash: asset.hash()?.to_ascii_lowercase(),
        })
    }
    pub fn activate(self) -> Result<()> {
        let path = self.dir.path().join(&self.filename);
        ensure!(
            Channel::detect() == self.channel,
            "Installation changed. Reopen Rustune."
        );
        match self.channel {
            Channel::Manual => anyhow::bail!("Use your original installation method"),
            Channel::Arch => {
                println!(
                    "Rustune {} · verify the transaction in pacman",
                    self.version
                );
                let status = Command::new("/usr/bin/sudo")
                    .args(["/usr/bin/pacman", "-U"])
                    .arg(&path)
                    .status()?;
                ensure!(
                    status.success(),
                    "pacman cancelled or failed. Check the installed version."
                );
                drop(self);
                Err(Command::new("/usr/bin/rustune").exec().into())
            }
            Channel::Home => {
                let error = Command::new("/usr/bin/python3")
                    .args([
                        "-I",
                        "-c",
                        include_str!(concat!(env!("OUT_DIR"), "/activate.py")),
                    ])
                    .arg(path)
                    .arg(self.version)
                    .arg(self.hash)
                    .exec();
                Err(error.into())
            }
        }
    }
}
