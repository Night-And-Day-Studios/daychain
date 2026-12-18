use std::{fs, process::Command};

#[test]
fn project_lifecycle_offline() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let manifest = root.join("daychain.toml");
    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_daychain"))
            .args(args)
            .current_dir(root)
            .output()
            .unwrap()
    };
    assert!(cli(&["init"]).status.success());
    let config = "[tools]\nrojo = \"rojo-rbx/rojo@v7.8.0\"\n";
    fs::write(&manifest, config).unwrap();
    assert!(!cli(&["init"]).status.success());
    assert_eq!(fs::read_to_string(&manifest).unwrap(), config);
    let nested = root.join("src");
    fs::create_dir(&nested).unwrap();
    let list = Command::new(env!("CARGO_BIN_EXE_daychain"))
        .arg("list")
        .current_dir(nested)
        .output()
        .unwrap();
    assert!(list.status.success());
    assert!(String::from_utf8_lossy(&list.stdout).contains("needs install"));
    assert!(!cli(&["run", "rojo", "--version"]).status.success());
    assert!(cli(&["remove", "rojo"]).status.success());
    assert!(!fs::read_to_string(&manifest).unwrap().contains("rojo"));
    assert!(cli(&["install"]).status.success());
}

#[test]
fn launcher_selects_local_pin_and_preserves_other_commands() {
    use sha2::{Digest, Sha256};
    use std::env::consts::{ARCH, EXE_SUFFIX, OS};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let cli = root.join(format!("daychain{EXE_SUFFIX}"));
    fs::copy(env!("CARGO_BIN_EXE_daychain"), &cli).unwrap();
    let tool = format!("probe{EXE_SUFFIX}");
    let shim = root.join(&tool);
    let src = root.join("probe.rs");
    fs::write(
        &src,
        r#"
        fn main() {
            let path=std::env::current_exe().unwrap();
            println!("{} {:?}",path.display(),std::env::args().skip(1).collect::<Vec<_>>());
            std::process::exit(42);
        }
    "#,
    )
    .unwrap();
    let fallback = root.join("other");
    fs::create_dir(&fallback).unwrap();
    let fixture = fallback.join(&tool);
    assert!(
        Command::new("rustc")
            .arg(&src)
            .arg("-o")
            .arg(&fixture)
            .status()
            .unwrap()
            .success()
    );
    let hash = Sha256::digest(fs::read(&fixture).unwrap());
    let run = |cwd: &std::path::Path| {
        Command::new(&shim)
            .current_dir(cwd)
            .env("PATH", &fallback)
            .args(["--help", "two words"])
            .output()
            .unwrap()
    };
    let install = |cwd: &std::path::Path| {
        Command::new(&cli)
            .current_dir(cwd)
            .arg("install")
            .output()
            .unwrap()
    };

    for version in ["first", "second"] {
        let project = root.join(version);
        let nested = project.join("src");
        let local = project.join(".daychain");
        for dir in [&nested, &local.join("bin"), &local.join("state")] {
            fs::create_dir_all(dir).unwrap();
        }
        let spec = format!("owner/probe@{version}");
        fs::write(
            project.join("daychain.toml"),
            format!("[tools]\nprobe = \"{spec}\"\n"),
        )
        .unwrap();
        fs::copy(&fixture, local.join("bin").join(&tool)).unwrap();
        fs::write(
            local.join("state/probe"),
            format!("{spec} {OS}-{ARCH} {hash:x}"),
        )
        .unwrap();
        if version == "first" {
            fs::write(&shim, "existing command").unwrap();
            assert!(!install(&project).status.success());
            assert_eq!(fs::read(&shim).unwrap(), b"existing command");
            fs::remove_file(&shim).unwrap();
        } else {
            assert!(String::from_utf8_lossy(&run(&nested).stderr).contains("daychain install"));
        }
        let result = install(&project);
        assert!(result.status.success(), "{result:?}");
        let out = run(&nested);
        assert_eq!(out.status.code(), Some(42), "{out:?}");
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(stdout.contains(version) && stdout.contains(r#"["--help", "two words"]"#));
    }
    assert!(String::from_utf8_lossy(&run(&root.join("first")).stdout).contains("first"));
    assert!(String::from_utf8_lossy(&run(root).stdout).contains("other"));
    fs::write(root.join("first/.daychain/bin").join(&tool), "changed").unwrap();
    assert!(String::from_utf8_lossy(&run(&root.join("first")).stderr).contains("daychain install"));
}
