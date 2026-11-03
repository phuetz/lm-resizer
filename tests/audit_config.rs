//! Regression scenarios from the Argon counter-audit.
use std::{fs, path::Path, process::Command};
fn cli(home: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CODEX_HOME", home.join(".codex"))
        .env("LM_RESIZER_STATE_DIR", home.join("lm-resizer"))
        .args(args)
        .output()
        .unwrap()
}
#[test]
fn trust_registry_can_be_created_and_rewritten() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let filter = home.join("filters.toml");
    fs::write(&filter, "").unwrap();
    let path = filter.to_str().unwrap();
    for verb in ["trust-filters", "untrust-filters"] {
        let out = cli(home, &[verb, "--path", path]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let registry = fs::read_to_string(home.join("lm-resizer/trusted-filters.json")).unwrap();
    let records: serde_json::Value = serde_json::from_str(&registry).unwrap();
    assert_eq!(records.as_array().unwrap().len(), 0);
}
#[cfg(unix)]
#[test]
fn trust_filters_creates_private_state_and_refuses_symlinks() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let filter = home.join("filters.toml");
    fs::write(&filter, "").unwrap();
    assert!(
        cli(home, &["trust-filters", "--path", filter.to_str().unwrap()])
            .status
            .success()
    );
    let dir = home.join("lm-resizer");
    let registry = dir.join("trusted-filters.json");
    assert_eq!(
        fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(&registry).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::remove_file(&registry).unwrap();
    let victim = home.join("victim");
    fs::write(&victim, "unchanged").unwrap();
    symlink(&victim, &registry).unwrap();
    assert!(
        !cli(home, &["trust-filters", "--path", filter.to_str().unwrap()])
            .status
            .success()
    );
    assert_eq!(fs::read_to_string(victim).unwrap(), "unchanged");
}
#[test]
fn codex_install_uninstall_preserves_commented_tables_and_multiline_strings() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    fs::create_dir(home.join(".codex")).unwrap();
    let path = home.join(".codex/config.toml");
    fs::write(&path, "[mcp_servers.lm_resizer] # owned\ncommand = 'old'\n[mcp_servers.lm_resizer.env]\nKEY = 'placeholder'\n[mcp_servers.production] # keep\ncommand = 'prod'\ntext = '''\n[mcp_servers.lm_resizer]\n'''\n").unwrap();
    for verb in ["install", "uninstall"] {
        let out = cli(home, &[verb, "--client", "codex", "--scope", "global"]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let data = fs::read_to_string(&path).unwrap();
        let parsed: toml::Value = data.parse().unwrap();
        assert_eq!(
            parsed["mcp_servers"]["production"]["command"].as_str(),
            Some("prod")
        );
        assert!(parsed["mcp_servers"]["production"]["text"]
            .as_str()
            .unwrap()
            .contains("[mcp_servers.lm_resizer]"));
        if verb == "uninstall" {
            assert!(parsed["mcp_servers"].get("lm_resizer").is_none());
        }
    }
}
#[cfg(unix)]
#[test]
fn codex_refuses_config_symlink() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    fs::create_dir(home.join(".codex")).unwrap();
    let victim = home.join("victim");
    fs::write(&victim, "[mcp_servers.lm_resizer]\ncommand='old'\n").unwrap();
    symlink(&victim, home.join(".codex/config.toml")).unwrap();
    for verb in ["install", "uninstall"] {
        assert!(
            !cli(home, &[verb, "--client", "codex", "--scope", "global"])
                .status
                .success()
        );
    }
    assert_eq!(
        fs::read_to_string(victim).unwrap(),
        "[mcp_servers.lm_resizer]\ncommand='old'\n"
    );
}
