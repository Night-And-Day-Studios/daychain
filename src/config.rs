use anyhow::{Context, Result, bail, ensure};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use toml_edit::{DocumentMut, Table, value};

const FILE: &str = "daychain.toml";

pub struct Tool {
    pub name: String,
    pub repo: String,
    pub tag: String,
}

impl Tool {
    pub fn validate_source(name: &str, repo: &str) -> Result<()> {
        ensure!(
            !name.eq_ignore_ascii_case("daychain"),
            "daychain is reserved for the manager"
        );
        let (owner, project) = repo.split_once('/').context("expected owner/repo")?;
        for part in [owner, project, name] {
            ensure!(
                valid_part(part),
                "invalid tool name or repository in {name} = {repo:?}"
            );
        }
        let base = name.split('.').next().unwrap().to_ascii_lowercase();
        ensure!(
            !matches!(base.as_str(), "con" | "prn" | "aux" | "nul")
                && !(base.len() == 4
                    && (base.starts_with("com") || base.starts_with("lpt"))
                    && base.as_bytes()[3].is_ascii_digit()),
            "reserved tool name {name}"
        );
        Ok(())
    }

    pub fn parse(name: &str, spec: &str) -> Result<Self> {
        let (repo, tag) = spec.split_once('@').context("expected owner/repo@tag")?;
        Self::validate_source(name, repo)?;
        ensure!(valid_part(tag), "invalid release tag in {spec:?}");
        ensure!(
            tag != "latest",
            "use a pinned tag or run daychain add {repo}"
        );
        Ok(Self {
            name: name.into(),
            repo: repo.into(),
            tag: tag.into(),
        })
    }
    pub fn spec(&self) -> String {
        format!("{}@{}", self.repo, self.tag)
    }
    pub fn binary(&self) -> &str {
        self.repo.split_once('/').unwrap().1
    }
}

fn valid_part(part: &str) -> bool {
    part.starts_with(|c: char| c.is_ascii_alphanumeric())
        && part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
        && !part.ends_with('.')
}

pub struct Project {
    pub root: PathBuf,
    doc: DocumentMut,
}

impl Project {
    pub fn init() -> Result<()> {
        let mut file = fs::File::create_new(FILE).context("cannot create daychain.toml")?;
        file.write_all(b"# Add a tool with daychain add rojo-rbx/rojo\n[tools]\n")?;
        println!("Created {FILE}");
        Ok(())
    }

    pub fn open() -> Result<Self> {
        Self::find()?.context("no daychain.toml found. Run daychain init first")
    }

    pub fn find() -> Result<Option<Self>> {
        let cwd = env::current_dir()?;
        let Some(root) = cwd
            .ancestors()
            .find(|p| p.join(FILE).is_file())
            .map(Path::to_owned)
        else {
            return Ok(None);
        };
        let doc = fs::read_to_string(root.join(FILE))?.parse::<DocumentMut>()?;
        ensure!(
            doc.get("tools").is_some_and(|v| v.is_table()),
            "expected [tools] in daychain.toml"
        );
        let project = Self { root, doc };
        project.tools()?;
        Ok(Some(project))
    }

    pub fn tools(&self) -> Result<Vec<Tool>> {
        let table: &Table = self.doc["tools"].as_table().unwrap();
        let mut seen = std::collections::HashSet::new();
        table
            .iter()
            .map(|(name, item)| {
                ensure!(
                    seen.insert(name.to_ascii_lowercase()),
                    "duplicate alias {name}"
                );
                Tool::parse(name, item.as_str().context("tool entries must be strings")?)
            })
            .collect()
    }

    pub fn get(&self, name: &str) -> Result<Tool> {
        self.tools()?
            .into_iter()
            .find(|t| t.name == name)
            .with_context(|| format!("unknown tool {name}"))
    }

    pub fn set(&mut self, tool: &Tool) -> Result<()> {
        if let Some(item) = self.doc["tools"]
            .as_table_mut()
            .unwrap()
            .get_mut(&tool.name)
        {
            let decor = item.as_value().unwrap().decor().clone();
            *item = value(tool.spec());
            *item.as_value_mut().unwrap().decor_mut() = decor;
        } else {
            if self
                .tools()?
                .iter()
                .any(|t| t.name.eq_ignore_ascii_case(&tool.name))
            {
                bail!("alias already exists with different capitalization")
            }
            self.doc["tools"]
                .as_table_mut()
                .unwrap()
                .insert(&tool.name, value(tool.spec()));
        }
        Ok(())
    }

    pub fn remove(&mut self, name: &str) {
        self.doc["tools"].as_table_mut().unwrap().remove(name);
    }

    pub fn save(&self) -> Result<()> {
        atomic_write(&self.root.join(FILE), self.doc.to_string().as_bytes())
    }
}

pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    let mut tmp = NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(data)?;
    tmp.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_pin_update_and_remove() -> Result<()> {
        let mut project = Project {
            root: PathBuf::new(),
            doc: "[tools]\n".parse()?,
        };
        let mut tool = Tool::parse("rojo", "rojo-rbx/rojo@1")?;
        project.set(&tool)?;
        assert_eq!(project.get("rojo")?.tag, "1");
        project.doc = "[tools]\nrojo = \"rojo-rbx/rojo@1\" # keep\n".parse()?;
        tool.tag = "2".into();
        project.set(&tool)?;
        assert!(project.doc.to_string().contains("@2\" # keep"));
        project.remove("rojo");
        assert!(project.tools()?.is_empty());
        Ok(())
    }

    #[test]
    fn rejects_invalid_paths_and_unpinned_versions() {
        for alias in ["../escape", "C:bad", "NUL", "con.exe", "a/b", ""] {
            assert!(Tool::parse(alias, "owner/repo@1").is_err());
        }
        for spec in [
            "owner/repo",
            "owner/repo@latest",
            "owner/repo@../tag",
            "../repo@1",
            "owner/repo@",
        ] {
            assert!(Tool::parse("alias", spec).is_err());
        }
    }
}
