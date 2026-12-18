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
