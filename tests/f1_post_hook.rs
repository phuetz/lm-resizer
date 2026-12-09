use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn assert_post_hook_does_not_record(command: &str) {
    let dir = tempfile::tempdir().unwrap();
    let exe = env!("CARGO_BIN_EXE_lm-resizer");
    let state = dir.path().join("state");
    let event = json!({"tool_input":{"command":command}, "tool_response":{"stdout":"Compiling synthetic\n".repeat(200),"exit_code":0}});
    let mut child = Command::new(exe)
        .args([
            "hook",
            "--client",
            "claude",
            "--event",
            "PostToolUse",
            "--json",
        ])
        .env("LM_RESIZER_STATE_DIR", &state)
        .env("LM_RESIZER_TRACKING", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(event.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["recorded"], false, "{command}: {report}");
    let output = Command::new(exe)
        .arg("stats")
        .arg("--json")
        .env("LM_RESIZER_STATE_DIR", &state)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stats: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(stats["exec_history"]["commands"], 0);
}

#[test]
fn composed_command_is_not_recorded() {
    assert_post_hook_does_not_record("cargo test && cargo test");
}

#[test]
fn wrapped_command_is_not_counted_twice() {
    assert_post_hook_does_not_record("lm-resizer exec -- cargo test");
}

#[test]
fn new_configs_install_only_pre_hook() {
    let dir = tempfile::tempdir().unwrap();
    for client in ["claude", "codex"] {
        let output = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
            .args(["init-native-hooks", "--client", client, "--project-dir"])
            .arg(dir.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output);
        let file = if client == "claude" {
            ".claude/settings.json"
        } else {
            ".codex/hooks.json"
        };
        let config: Value =
            serde_json::from_slice(&std::fs::read(dir.path().join(file)).unwrap()).unwrap();
        assert!(config["hooks"].get("PreToolUse").is_some());
        assert!(config["hooks"].get("PostToolUse").is_none());
    }
}

#[test]
fn migrate_unmodified_legacy_config_without_overwriting_user_settings() {
    let dir = tempfile::tempdir().unwrap();
    let exe = env!("CARGO_BIN_EXE_lm-resizer");
    for client in ["claude", "codex"] {
        let run = || {
            Command::new(exe)
                .args(["init-native-hooks", "--client", client, "--project-dir"])
                .arg(dir.path())
                .output()
                .unwrap()
        };
        assert!(run().status.success());
        let path = dir.path().join(if client == "claude" {
            ".claude/settings.json"
        } else {
            ".codex/hooks.json"
        });
        let mut config: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let mut post = config["hooks"]["PreToolUse"].clone();
        for hook in post[0]["hooks"].as_array_mut().unwrap() {
            for field in ["command", "commandWindows"] {
                if let Some(v) = hook[field].as_str() {
                    hook[field] = Value::String(v.replace("PreToolUse", "PostToolUse"));
                }
            }
        }
        config["hooks"]["PostToolUse"] = post;
        std::fs::write(&path, serde_json::to_string_pretty(&config).unwrap()).unwrap();
        assert!(run().status.success());
        let migrated: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(migrated["hooks"].get("PostToolUse").is_none());
        config["permissions"] = json!({"deny":["synthetic"]});
        let edited = serde_json::to_string_pretty(&config).unwrap();
        std::fs::write(&path, &edited).unwrap();
        assert!(!run().status.success());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);
        config.as_object_mut().unwrap().remove("permissions");
        std::fs::write(&path, serde_json::to_string_pretty(&config).unwrap()).unwrap();
        let uninstall = Command::new(exe)
            .args(["uninstall-hooks", "--client", client, "--project-dir"])
            .arg(dir.path())
            .output()
            .unwrap();
        assert!(uninstall.status.success());
        assert!(!path.exists());
    }
}
