use crate::config::Tool;
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    env::consts::{ARCH, OS},
    time::Duration,
};

#[derive(Deserialize)]
pub struct Release {
    pub tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

fn fetch(repo: &str, endpoint: &str) -> Result<Release, ureq::Error> {
    let url = format!("https://api.github.com/repos/{repo}/releases/{endpoint}");
    let mut request = ureq::get(url).header("User-Agent", "daychain");
    if let Ok(token) = std::env::var("GITHUB_TOKEN") {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    request
        .config()
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .call()?
        .body_mut()
        .read_json()
}

pub fn latest(repo: &str) -> Result<Release> {
    fetch(repo, "latest").with_context(|| format!("cannot find latest stable release for {repo}"))
}

pub fn pinned(tool: &Tool) -> Result<Release> {
    let tag = &tool.tag;
    let result = match fetch(&tool.repo, &format!("tags/{tag}")) {
        Err(ureq::Error::StatusCode(404)) if tag.as_bytes()[0].is_ascii_digit() => {
            fetch(&tool.repo, &format!("tags/v{tag}"))
        }
        result => result,
    };
    result.with_context(|| format!("cannot find release {}", tool.spec()))
}

fn matches_platform(name: &str, os: &str, arch: &str) -> bool {
    let normalized = name.to_ascii_lowercase().replace("x86_64", "x64");
    let words: Vec<_> = normalized
        .split(|c: char| !c.is_ascii_alphanumeric())
        .collect();
    let has = |options: &[&str]| options.iter().any(|s| words.contains(s));
    let platform = match os {
        "windows" => has(&["windows", "win", "win64", "win32"]),
        "linux" => has(&["linux"]),
        "macos" => has(&["macos", "mac", "darwin", "osx"]),
        _ => false,
    };
    if !platform || has(&["light", "debug", "symbols", "android"]) {
        return false;
    }
    if has(&["arm64", "aarch64"]) {
        return arch == "aarch64";
    }
    if has(&["x64", "amd64", "win64"]) {
        return arch == "x86_64";
    }
    !has(&["x86", "arm", "armv7", "i686", "win32", "386"])
}

impl Release {
    pub fn download(&self) -> Result<(String, Vec<u8>)> {
        let candidates: Vec<_> = self
            .assets
            .iter()
            .filter(|asset| {
                let name = asset.name.to_ascii_lowercase();
                matches_platform(&name, OS, ARCH)
                    && (name.ends_with(".zip")
                        || name.ends_with(".tar.gz")
                        || name.ends_with(".tgz")
                        || (OS == "windows" && name.ends_with(".exe")))
            })
            .collect();
        let mut preferred = candidates.clone();
        if preferred.len() > 1 {
            preferred.retain(|a| a.name.contains("musl") == cfg!(target_env = "musl"));
        }
        let [asset] = preferred.as_slice() else {
            bail!(
                "expected one {OS}/{ARCH} download for {}. Available assets: {}",
                self.tag_name,
                self.assets
                    .iter()
                    .map(|a| a.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        };
        ensure!(
            asset
                .browser_download_url
                .starts_with("https://github.com/"),
            "unexpected download host"
        );
        eprintln!("Downloading {}", asset.name);
        let data = ureq::get(&asset.browser_download_url)
            .header("User-Agent", "daychain")
            .config()
            .timeout_global(Some(Duration::from_secs(180)))
            .build()
            .call()?
            .body_mut()
            .with_config()
            .limit(128 * 1024 * 1024)
            .read_to_vec()?;
        if let Some(expected) = &asset.digest {
            ensure!(
                format!("sha256:{:x}", Sha256::digest(&data)) == *expected,
                "digest mismatch for {}",
                asset.name
            );
        }
        Ok((asset.name.to_ascii_lowercase(), data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_release_names() {
        for (name, os, arch, expected) in [
            ("wally-v0.3.2-win64.zip", "windows", "x86_64", true),
            ("luau-lsp-win64.zip", "windows", "aarch64", false),
            ("rojo-7.8.0-windows-aarch64.zip", "windows", "x86_64", false),
            ("stylua-linux-x86_64.zip", "linux", "x86_64", true),
            (
                "selene-light-0.33.0-windows.zip",
                "windows",
                "x86_64",
                false,
            ),
            ("selene-0.33.0-windows.zip", "windows", "x86_64", true),
            ("lune-darwin-arm64.zip", "windows", "aarch64", false),
            ("lune-darwin-arm64.zip", "macos", "aarch64", true),
        ] {
            assert_eq!(matches_platform(name, os, arch), expected, "{name}");
        }
    }
}
