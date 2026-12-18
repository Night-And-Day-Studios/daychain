use crate::config::{Project, Tool};
use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::{
    env::{self, consts::EXE_SUFFIX},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn bin_dir() -> Result<PathBuf> {
    Ok(env::current_exe()?
        .parent()
        .context("missing executable directory")?
        .to_owned())
}

// Keep approvals outside the project. A cloned repository cannot supply its
// own binary and matching receipt to make a bare command execute it.
fn approval(project: &Project, tool: &Tool, state: &str) -> Result<PathBuf> {
    let mut hash = Sha256::new();
    hash.update(project.root.as_os_str().as_encoded_bytes());
    hash.update([0]);
    hash.update(&tool.name);
    hash.update([0]);
    hash.update(state);
    Ok(bin_dir()?
        .join(".daychain-shims")
        .join(format!("{:x}", hash.finalize())))
}

pub fn register(project: &Project, tool: &Tool, state: &str) -> Result<()> {
    let exe = env::current_exe()?;
    let bin = bin_dir()?;
    let shim = bin.join(format!("{}{EXE_SUFFIX}", tool.name));
    let marker = approval(project, tool, state)?;
    let metadata = marker.parent().unwrap();
    fs::create_dir_all(metadata)?;

    // Remember previous Daychain builds so upgrades only replace our own launchers.
    let fingerprint = |path: &Path| -> Result<PathBuf> {
        Ok(metadata.join(format!("build-{:x}", Sha256::digest(fs::read(path)?))))
    };
    let build = fingerprint(&exe)?;
    fs::write(&build, [])?;
    let exists = shim.try_exists()?;
    if exists {
        let existing = fingerprint(&shim)?;
        ensure!(
            existing.is_file() && !shim.is_symlink(),
            "{} already exists. Choose a different alias with --name",
            shim.display()
        );
        if existing == build {
            fs::write(marker, [])?;
            return Ok(());
        }
    }
    // Some filesystems and restricted Windows environments disallow hard links.
    if exists || fs::hard_link(&exe, &shim).is_err() {
        let tmp = tempfile::NamedTempFile::new_in(&bin)?;
        fs::copy(&exe, tmp.path())?;
        if exists {
            tmp.persist(&shim)?;
        } else {
            tmp.persist_noclobber(&shim)?;
        }
    }
    fs::write(marker, [])?;
    Ok(())
}

pub fn dispatch() -> Result<()> {
    let exe = env::current_exe()?;
    let filename = exe
        .file_name()
        .context("missing command name")?
        .to_string_lossy();
    let name = if cfg!(windows) && filename.to_ascii_lowercase().ends_with(".exe") {
        &filename[..filename.len() - 4]
    } else {
        &filename
    };
    if name.eq_ignore_ascii_case("daychain") {
        return Ok(());
    }
    if let Some(project) = Project::find()? {
        let tools = project.tools()?;
        if let Some(tool) = tools
            .iter()
            .find(|t| t.name == name || (cfg!(windows) && t.name.eq_ignore_ascii_case(name)))
        {
            let install = project.installation(tool);
            let state = install
                .verified_state(tool)?
                .with_context(|| format!("run daychain install {name} first"))?;
            ensure!(
                approval(&project, tool, &state)?.is_file(),
                "run daychain install {name} first"
            );
            return execute(&install.path, env::args_os().skip(1));
        }
    }

    // Preserve other managers on PATH outside projects that pin this command.
    let bin = bin_dir()?.canonicalize()?;
    for dir in env::split_paths(&env::var_os("PATH").unwrap_or_default()) {
        if !dir.is_absolute() || dir.canonicalize().ok().as_ref() == Some(&bin) {
            continue;
        }
        let other = dir.join(filename.as_ref());
        if other.is_file()
            && !dir.join(".daychain-shims").is_dir()
            && other.canonicalize()? != exe.canonicalize()?
        {
            return execute(&other, env::args_os().skip(1));
        }
    }
    bail!("{name} is not pinned here. Run daychain add owner/repo in your project")
}

pub fn execute(path: &Path, args: impl IntoIterator<Item = std::ffi::OsString>) -> Result<()> {
    let mut cmd = Command::new(path);
    cmd.args(args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(cmd.exec()).with_context(|| format!("failed to start {}", path.display()))
    }
    #[cfg(not(unix))]
    {
        let status = cmd
            .status()
            .with_context(|| format!("failed to start {}", path.display()))?;
        std::process::exit(status.code().unwrap_or(1))
    }
}
