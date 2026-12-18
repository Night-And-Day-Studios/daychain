mod config;
mod github;
mod install;

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use config::{Project, Tool};
use std::{
    ffi::OsString,
    process::{self, Command},
};

#[derive(Parser)]
#[command(
    version,
    about = "Manage project-local Roblox tools from GitHub Releases"
)]
struct Cli {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Create daychain.toml in the current directory
    Init,
    /// Install and pin owner/repo or owner/repo@tag
    Add {
        source: String,
        /// Override the local command name
        #[arg(long)]
        name: Option<String>,
    },
    /// Install pinned tools, optionally just one
    Install {
        name: Option<String>,
        /// Download again even if the binary is current
        #[arg(long)]
        force: bool,
    },
    /// Upgrade one or all pins to the latest stable release
    Update { name: Option<String> },
    /// Show pinned tools and installation status
    List,
    /// Print the installed executable path
    Which { name: String },
    /// Execute a pinned tool with its arguments
    Run {
        name: String,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    /// Remove a tool from this project and delete its managed binary
    Remove { name: String },
}

fn main() -> Result<()> {
    let action = Cli::parse().action;
    if matches!(action, Action::Init) {
        return Project::init();
    }
    let mut project = Project::open()?;
    let select = |name: Option<String>| match name {
        Some(name) => Ok(vec![project.get(&name)?]),
        None => project.tools(),
    };
    match action {
        Action::Init => unreachable!(),
        Action::Add { source, name } => {
            let repo = source
                .split_once('@')
                .map_or(source.as_str(), |(repo, _)| repo);
            let name =
                name.unwrap_or_else(|| repo.rsplit('/').next().unwrap().to_ascii_lowercase());
            let (tool, release) = if source.contains('@') {
                (Tool::parse(&name, &source)?, None)
            } else {
                Tool::validate_source(&name, repo)?;
                let release = github::latest(repo)?;
                (
                    Tool::parse(&name, &format!("{repo}@{}", release.tag_name))?,
                    Some(release),
                )
            };
            project.set(&tool)?;
            project.installation(&tool).install(&tool, release, false)?;
            project.save()?;
        }
        Action::Install { name, force } => {
            for tool in select(name)? {
                project
                    .installation(&tool)
                    .install(&tool, None, force)
                    .with_context(|| format!("installing {}", tool.name))?;
            }
        }
        Action::Update { name } => {
            for old in select(name)? {
                let release = github::latest(&old.repo)?;
                let tool = Tool::parse(&old.name, &format!("{}@{}", old.repo, release.tag_name))?;
                project
                    .installation(&tool)
                    .install(&tool, Some(release), false)?;
                project.set(&tool)?;
                project.save()?;
            }
        }
        Action::List => {
            let tools = project.tools()?;
            if tools.is_empty() {
                println!("No tools configured. Try daychain add rojo-rbx/rojo");
            }
            for tool in tools {
                let state = if project.installation(&tool).current(&tool)? {
                    "ready"
                } else {
                    "needs install"
                };
                println!("{:<16} {:<38} {}", tool.name, tool.spec(), state);
            }
        }
        Action::Remove { name } => {
            let tool = project.get(&name)?;
            project.installation(&tool).remove()?;
            project.remove(&name);
            project.save()?;
            println!("Removed {name}");
        }
        Action::Run { ref name, .. } | Action::Which { ref name } => {
            let tool = project.get(name)?;
            let installed = project.installation(&tool);
            ensure!(
                installed.current(&tool)?,
                "run daychain install {name} first"
            );
            if let Action::Run { args, .. } = action {
                let status = Command::new(installed.path)
                    .args(args)
                    .status()
                    .context("failed to start tool")?;
                process::exit(status.code().unwrap_or(1));
            }
            println!("{}", installed.path.display());
        }
    }
    Ok(())
}
