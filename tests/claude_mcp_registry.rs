//! Claude's user MCP registry is shared with the rest of Claude Code's settings.
use serde_json::{json, Value};
use std::path::Path;
use std::process::{Command, Output};

fn cli(home: &Path, project: &Path, action: &str, config: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
    command
        .current_dir(project)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("LM_RESIZER_STATE_DIR", home.join("state"))
        .env_remove("CLAUDE_CONFIG_DIR")
        .args([action, "--client", "claude", "--scope", "global"]);
    if let Some(config) = config {
        command.env("CLAUDE_CONFIG_DIR", config);
    }
    command.output().unwrap()
}

#[test]
fn user_registry_keeps_unrelated_configuration_and_legacy_file() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let path = home.path().join(".claude.json");
    let old = home.path().join(".mcp.json");
    let original = json!({"theme":"dark", "projects":{"other":{}},
        "mcpServers":{"other":{"command":"keep"}}});
    std::fs::write(&path, original.to_string()).unwrap();
    std::fs::write(&old, "legacy file stays unchanged").unwrap();
    for action in ["install", "install", "uninstall"] {
        let output = cli(home.path(), project.path(), action, None);
        assert!(output.status.success(), "{action}: {output:?}");
        let mut actual: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        if action == "install" {
            assert_eq!(actual["mcpServers"]["lm-resizer"]["args"], json!(["mcp"]));
            actual["mcpServers"]
                .as_object_mut()
                .unwrap()
                .remove("lm-resizer");
        }
        assert_eq!(actual, original);
        assert_eq!(
            std::fs::read_to_string(&old).unwrap(),
            "legacy file stays unchanged"
        );
    }
}

#[test]
fn explicit_configuration_directory_gets_its_own_shared_registry() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let custom = home.path().join("custom-claude");
    let output = cli(home.path(), project.path(), "install", Some(&custom));
    assert!(output.status.success(), "{output:?}");
    let path = custom.join(".claude.json");
    let actual: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(actual["mcpServers"]["lm-resizer"].is_object());
    assert!(!home.path().join(".claude.json").exists());
    let output = cli(home.path(), project.path(), "uninstall", Some(&custom));
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&std::fs::read(&path).unwrap()).unwrap(),
        json!({})
    );
}

#[test]
fn invalid_registry_types_fail_without_writing_or_panicking() {
    for raw in ["[]", "null", r#"{"mcpServers":42}"#, r#"{"mcpServers":[]}"#] {
        for action in ["install", "uninstall"] {
            let home = tempfile::tempdir().unwrap();
            let project = tempfile::tempdir().unwrap();
            let path = home.path().join(".claude.json");
            std::fs::write(&path, raw).unwrap();
            let output = cli(home.path(), project.path(), action, None);
            assert!(!output.status.success(), "{action}: {raw}: {output:?}");
            let error = String::from_utf8_lossy(&output.stderr);
            assert!(error.contains("invalid MCP config"), "{error}");
            assert!(!error.contains("panicked"), "{error}");
            assert_eq!(std::fs::read(&path).unwrap(), raw.as_bytes());
        }
    }
}

#[test]
fn null_servers_are_accepted() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let path = home.path().join(".claude.json");
    std::fs::write(&path, r#"{"theme":"dark","mcpServers":null}"#).unwrap();
    let output = cli(home.path(), project.path(), "install", None);
    assert!(output.status.success(), "{output:?}");
    let actual: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(actual["theme"], "dark");
    assert!(actual["mcpServers"]["lm-resizer"].is_object());
}

#[cfg(unix)]
#[test]
fn shared_registry_updates_are_atomic_and_preserve_its_permissions() {
    use std::io::Read;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let path = home.path().join(".claude.json");
    let raw = br#"{"theme":"dark","mcpServers":{"other":{"command":"keep"}}}"#;
    std::fs::write(&path, raw).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    let mut old = std::fs::File::open(&path).unwrap();
    let inode = old.metadata().unwrap().ino();
    let output = cli(home.path(), project.path(), "install", None);
    assert!(output.status.success(), "{output:?}");
    assert_ne!(std::fs::metadata(&path).unwrap().ino(), inode);
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o640
    );
    let mut before = Vec::new();
    old.read_to_end(&mut before).unwrap();
    assert_eq!(before, raw);
}

#[cfg(unix)]
#[test]
fn shared_registry_symlink_is_refused_without_touching_target() {
    use std::os::unix::fs::symlink;
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let destination = home.path().join("elsewhere.json");
    std::fs::write(&destination, "{}").unwrap();
    symlink(&destination, home.path().join(".claude.json")).unwrap();
    let output = cli(home.path(), project.path(), "install", None);
    assert!(!output.status.success());
    assert_eq!(std::fs::read_to_string(destination).unwrap(), "{}");
}
