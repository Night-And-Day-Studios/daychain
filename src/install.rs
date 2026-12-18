use crate::{
    config::{Project, Tool, atomic_write},
    github::{self, Release},
};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    env::consts::{ARCH, EXE_SUFFIX, OS},
    fs,
    io::{self, Cursor, Read},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const LIMIT: u64 = 256 * 1024 * 1024;

fn copy_binary(input: impl Read, out: &mut fs::File) -> Result<()> {
    let len = io::copy(&mut input.take(LIMIT + 1), out)?;
    ensure!((1..=LIMIT).contains(&len), "empty or oversized binary");
    Ok(())
}

fn extract(asset: &str, bytes: &[u8], binary: &str, out: &mut fs::File) -> Result<()> {
    let expected = format!("{binary}{EXE_SUFFIX}");
    let matches = |path: &Path| {
        path.file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case(&expected))
    };
    if asset.ends_with(".exe") {
        return copy_binary(bytes, out);
    }
    if asset.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
        for i in 0..zip.len() {
            let file = zip.by_index(i)?;
            if file.is_file()
                && !file.is_symlink()
                && file.enclosed_name().as_deref().is_some_and(matches)
            {
                return copy_binary(file, out);
            }
        }
    } else {
        let gzip = flate2::read::GzDecoder::new(bytes);
        for entry in tar::Archive::new(gzip.take(LIMIT * 2)).entries()? {
            let file = entry?;
            if file.header().entry_type().is_file() && matches(&file.path()?) {
                return copy_binary(file, out);
            }
        }
    }
    anyhow::bail!("{expected} missing from {asset}")
}

pub struct Install {
    pub path: PathBuf,
    receipt: PathBuf,
}

impl Project {
    pub fn install(&self, tool: &Tool, release: Option<Release>, force: bool) -> Result<()> {
        let state = self.installation(tool).install(tool, release, force)?;
        crate::shim::register(self, tool, &state)
    }

    pub fn installation(&self, tool: &Tool) -> Install {
        let dir = self.root.join(".daychain");
        Install {
            path: dir.join("bin").join(format!("{}{EXE_SUFFIX}", tool.name)),
            receipt: dir.join("state").join(&tool.name),
        }
    }
}

fn receipt(tool: &Tool, path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut hash)?;
    Ok(format!("{} {OS}-{ARCH} {:x}", tool.spec(), hash.finalize()))
}

impl Install {
    pub fn current(&self, tool: &Tool) -> Result<bool> {
        Ok(self.verified_state(tool)?.is_some())
    }

    pub fn verified_state(&self, tool: &Tool) -> Result<Option<String>> {
        if !self.path.is_file() || !self.receipt.is_file() {
            return Ok(None);
        }
        let state = receipt(tool, &self.path)?;
        Ok((fs::read_to_string(&self.receipt)? == state).then_some(state))
    }

    fn install(&self, tool: &Tool, release: Option<Release>, force: bool) -> Result<String> {
        if !force && let Some(state) = self.verified_state(tool)? {
            println!("Ready {} ({})", tool.name, tool.spec());
            return Ok(state);
        }
        ensure!(
            !self.path.try_exists()? || self.receipt.is_file(),
            "refusing to overwrite unmanaged {}",
            self.path.display()
        );
        let release = match release {
            Some(r) => r,
            None => github::pinned(tool)?,
        };
        let (asset, bytes) = release.download()?;
        let bin = self.path.parent().unwrap();
        fs::create_dir_all(bin)?;
        fs::create_dir_all(self.receipt.parent().unwrap())?;
        let mut temp = NamedTempFile::new_in(bin)?;
        extract(&asset, &bytes, tool.binary(), temp.as_file_mut())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            temp.as_file()
                .set_permissions(fs::Permissions::from_mode(0o755))?;
        }
        let state = receipt(tool, temp.path())?;
        temp.persist(&self.path)
            .with_context(|| format!("cannot replace {}", self.path.display()))?;
        atomic_write(&self.receipt, state.as_bytes())?;
        println!("Installed {} ({})", tool.name, tool.spec());
        Ok(state)
    }

    pub fn remove(&self) -> Result<()> {
        if self.receipt.is_file() {
            if self.path.try_exists()? {
                fs::remove_file(&self.path)?;
            }
            fs::remove_file(&self.receipt)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn zip_only_copies_expected_binary() -> Result<()> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (path, contents) in [
            (format!("../rojo{EXE_SUFFIX}"), "unsafe"),
            ("readme".into(), "skip"),
            (format!("bin/rojo{EXE_SUFFIX}"), "correct"),
        ] {
            zip.start_file(path, zip::write::SimpleFileOptions::default())?;
            zip.write_all(contents.as_bytes())?;
        }
        let bytes = zip.finish()?.into_inner();
        let mut tmp = NamedTempFile::new()?;
        extract("tool.zip", &bytes, "rojo", tmp.as_file_mut())?;
        assert_eq!(fs::read(tmp.path())?, b"correct");
        assert!(extract("tool.zip", &bytes, "other", tmp.as_file_mut()).is_err());
        Ok(())
    }

    #[test]
    fn checks_pin_and_file_hash() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let install = Install {
            path: dir.path().join("tool"),
            receipt: dir.path().join("receipt"),
        };
        let mut tool = Tool::parse("tool", "owner/tool@1")?;
        fs::write(&install.path, "hello")?;
        install.remove()?;
        assert!(install.path.exists());
        fs::write(&install.receipt, receipt(&tool, &install.path)?)?;
        assert!(install.current(&tool)?);
        tool.tag = "2".into();
        assert!(!install.current(&tool)?);
        tool.tag = "1".into();
        fs::write(&install.path, "changed")?;
        assert!(!install.current(&tool)?);
        install.remove()?;
        assert!(!install.path.exists());
        Ok(())
    }
}
