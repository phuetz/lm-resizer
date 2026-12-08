//! Une désinstallation « all » retire tout ce que les installations ont écrit : les crochets natifs
//! des cinq clients et l'entrée MCP de chaque client, sans toucher au reste des fichiers.
use serde_json::{json, Value};
use std::path::Path;
use std::process::{Command, Output};

fn cli(home: &Path, project: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .current_dir(project)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CODEX_HOME", home.join(".codex"))
        .env("CLAUDE_CONFIG_DIR", home.join(".claude"))
        .env("LM_RESIZER_STATE_DIR", home.join("state"))
        .args(args)
        .output()
        .unwrap()
}

fn files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        for entry in std::fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let relative = path.strip_prefix(dir).unwrap().display().to_string();
                #[cfg(windows)]
                let relative = relative.replace('\\', "/");
                out.push(relative);
            }
        }
    }
    out.sort();
    out
}

fn assert_empty_json_config(path: &Path) {
    let value: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(value, json!({}), "{}", path.display());
}

#[test]
fn uninstall_preserves_user_owned_empty_mcp_file() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join(".mcp.json");
    std::fs::write(
        &path,
        json!({"mcpServers": {"lm-resizer": {"command": "lm-resizer"}}}).to_string(),
    )
    .unwrap();
    let out = cli(
        home.path(),
        project.path(),
        &["uninstall", "--client", "claude", "--scope", "project"],
    );
    assert!(out.status.success(), "{out:?}");
    let value: Value =
        serde_json::from_slice(&std::fs::read(&path).expect("user file preserved")).unwrap();
    assert!(value
        .get("mcpServers")
        .and_then(Value::as_object)
        .is_none_or(|servers| !servers.contains_key("lm-resizer")));
}

/// Audit du 9 octobre 2026 : `uninstall-hooks --client all` laissait `.cursor/hooks.json` (le
/// crochet qui répondait `allow`), et rien ne retirait l'entrée MCP.
#[test]
fn uninstall_all_removes_every_native_hook_and_every_mcp_entry() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let (home, project) = (home.path(), project.path());
    let dir = project.to_str().unwrap();
    for client in ["cursor", "gemini", "copilot", "all"] {
        let out = cli(
            home,
            project,
            &[
                "init-native-hooks",
                "--client",
                client,
                "--project-dir",
                dir,
            ],
        );
        assert!(out.status.success(), "{client}: {out:?}");
    }
    // Contenu d'autrui, à garder : un autre serveur MCP et une autre table Codex.
    std::fs::write(
        project.join(".mcp.json"),
        json!({"mcpServers": {"other": {"command": "other-server"}}}).to_string(),
    )
    .unwrap();
    std::fs::create_dir_all(home.join(".codex")).unwrap();
    std::fs::write(
        home.join(".codex/config.toml"),
        "model = \"o4\"\n\n[mcp_servers.other]\ncommand = \"other-server\"\n",
    )
    .unwrap();
    let out = cli(
        home,
        project,
        &[
            "install",
            "--client",
            "all",
            "--scope",
            "project",
            "--project-dir",
            dir,
        ],
    );
    assert!(out.status.success(), "{out:?}");

    let out = cli(
        home,
        project,
        &["uninstall-hooks", "--client", "all", "--project-dir", dir],
    );
    assert!(out.status.success(), "{out:?}");
    let left: Vec<_> = [
        ".cursor/hooks.json",
        ".gemini/settings.json",
        ".github/hooks/lm-resizer.json",
        ".codex/hooks.json",
        ".claude/settings.json",
    ]
    .into_iter()
    .filter(|hook| project.join(hook).exists())
    .collect();
    assert!(left.is_empty(), "crochets restants : {left:?}");
    let out = cli(
        home,
        project,
        &[
            "uninstall",
            "--client",
            "all",
            "--scope",
            "all",
            "--project-dir",
            dir,
        ],
    );
    assert!(out.status.success(), "{out:?}");

    // Seuls restent le fichier d'autrui, réduit à son contenu d'origine, et la config Codex sans
    // la table lm-resizer.
    assert_eq!(
        files(project),
        vec![".cursor/mcp.json", ".mcp.json", ".vscode/mcp.json"]
    );
    let mcp: Value =
        serde_json::from_str(&std::fs::read_to_string(project.join(".mcp.json")).unwrap()).unwrap();
    assert_eq!(
        mcp,
        json!({"mcpServers": {"other": {"command": "other-server"}}})
    );
    let codex = std::fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(!codex.contains("lm_resizer"), "{codex}");
    assert!(
        codex.contains("[mcp_servers.other]") && codex.contains("model = \"o4\""),
        "{codex}"
    );

    // Un second passage ne trouve plus rien et réussit.
    let again = cli(
        home,
        project,
        &[
            "uninstall",
            "--client",
            "all",
            "--scope",
            "all",
            "--project-dir",
            dir,
        ],
    );
    assert!(again.status.success(), "{again:?}");
    assert_eq!(
        files(project),
        vec![".cursor/mcp.json", ".mcp.json", ".vscode/mcp.json"]
    );
}

/// Une configuration de crochet modifiée à la main n'est pas retirée (la règle d'origine reste).
#[test]
fn uninstall_all_keeps_a_hand_edited_cursor_hook() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let (home, project) = (home.path(), project.path());
    let dir = project.to_str().unwrap();
    std::fs::create_dir_all(project.join(".cursor")).unwrap();
    std::fs::write(
        project.join(".cursor/hooks.json"),
        "{\"version\":1,\"hooks\":{}}",
    )
    .unwrap();
    let out = cli(
        home,
        project,
        &["uninstall-hooks", "--client", "all", "--project-dir", dir],
    );
    assert!(out.status.success(), "{out:?}");
    assert!(project.join(".cursor/hooks.json").exists());
}

/// Régression de désinstallation : un crochet installé par un binaire et désinstallé par une
/// copie à un autre chemin restait en place (`Removed 0`), avec sa commande vers le premier chemin.
/// Le fichier est reconnu s'il est identique au contenu généré pour le chemin qu'il contient.
#[cfg(unix)]
#[test]
fn uninstall_from_another_binary_path_removes_the_generated_hooks() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let (home, project) = (home.path(), project.path());
    let dir = project.to_str().unwrap();
    for client in ["cursor", "gemini", "copilot", "all"] {
        let out = cli(
            home,
            project,
            &[
                "init-native-hooks",
                "--client",
                client,
                "--project-dir",
                dir,
            ],
        );
        assert!(out.status.success(), "{client}: {out:?}");
    }
    let copy = home.join("ailleurs").join("lm-resizer");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_lm-resizer"), &copy).unwrap();
    // Une copie écrite à l'instant peut ne pas démarrer (ETXTBSY) quand un test parallèle fait un
    // fork qui hérite un moment de son descripteur d'écriture : seul ce cas est rejoué.
    let mut attempts = 0;
    let out = loop {
        match Command::new(&copy)
            .current_dir(project)
            .env("HOME", home)
            .env("LM_RESIZER_STATE_DIR", home.join("state"))
            .args(["uninstall-hooks", "--client", "all", "--project-dir", dir])
            .output()
        {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempts < 5 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            result => break result.unwrap(),
        }
    };
    assert!(out.status.success(), "{out:?}");
    let left: Vec<_> = [
        ".cursor/hooks.json",
        ".gemini/settings.json",
        ".github/hooks/lm-resizer.json",
        ".codex/hooks.json",
        ".claude/settings.json",
    ]
    .into_iter()
    .filter(|hook| project.join(hook).exists())
    .collect();
    assert!(left.is_empty(), "crochets restants : {left:?}");
}

/// Régression de portée : installer en portée globale puis désinstaller en portée projet laissait
/// Le registre Claude utilisateur et `~/.cursor/mcp.json`. `--scope all` retire les deux portées.
#[test]
fn uninstall_with_scope_all_removes_project_and_global_entries() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let (home, project) = (home.path(), project.path());
    let dir = project.to_str().unwrap();
    for (client, scope) in [
        ("claude", "global"),
        ("cursor", "global"),
        ("codex", "global"),
        ("all", "project"),
    ] {
        let out = cli(
            home,
            project,
            &[
                "install",
                "--client",
                client,
                "--scope",
                scope,
                "--project-dir",
                dir,
            ],
        );
        assert!(out.status.success(), "{client} {scope}: {out:?}");
    }
    let out = cli(
        home,
        project,
        &[
            "uninstall",
            "--client",
            "all",
            "--scope",
            "all",
            "--project-dir",
            dir,
        ],
    );
    assert!(out.status.success(), "{out:?}");
    let mut left = files(project);
    left.extend(
        files(home)
            .into_iter()
            .filter(|path| !path.starts_with("state"))
            .map(|path| format!("~/{path}")),
    );
    assert_eq!(
        left,
        vec![
            ".cursor/mcp.json",
            ".vscode/mcp.json",
            "~/.claude/.claude.json",
            "~/.codex/config.toml",
            "~/.cursor/mcp.json"
        ]
    );
    assert_eq!(
        std::fs::read_to_string(home.join(".codex/config.toml")).unwrap(),
        ""
    );
    for path in [
        project.join(".cursor/mcp.json"),
        project.join(".vscode/mcp.json"),
        home.join(".claude/.claude.json"),
        home.join(".cursor/mcp.json"),
    ] {
        assert_empty_json_config(&path);
    }
}

/// Régression du bilan : `uninstall-hooks` annonçait « Removed 0 lm-resizer hook
/// blocks » alors qu'il retirait ensuite les fichiers de crochets natifs. Le bilan compte chaque
/// sorte de fichier.
#[test]
fn uninstall_hooks_summary_counts_native_hook_files() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let (home, project) = (home.path(), project.path());
    let dir = project.to_str().unwrap();
    let out = cli(
        home,
        project,
        &[
            "init-native-hooks",
            "--client",
            "cursor",
            "--project-dir",
            dir,
        ],
    );
    assert!(out.status.success(), "{out:?}");
    let out = cli(
        home,
        project,
        &["uninstall-hooks", "--client", "all", "--project-dir", dir],
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.starts_with("Removed 0 instruction blocks, 0 helper files and 1 native hook file"),
        "{text}"
    );
}

#[test]
fn uninstall_preserves_empty_codex_config() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let config = home.path().join(".codex/config.toml");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(
        &config,
        "[mcp_servers.lm_resizer]\ncommand = \"lm-resizer\"\n",
    )
    .unwrap();
    let out = cli(
        home.path(),
        project.path(),
        &["uninstall", "--client", "codex", "--scope", "global"],
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(std::fs::read_to_string(config).unwrap(), "");
}

#[test]
fn uninstall_project_preserves_global_codex_config() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let config = home.path().join(".codex/config.toml");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    let content = "[mcp_servers.lm_resizer]\ncommand = \"lm-resizer\"\n";
    std::fs::write(&config, content).unwrap();
    let out = cli(
        home.path(),
        project.path(),
        &["uninstall", "--client", "all", "--scope", "project"],
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(std::fs::read_to_string(config).unwrap(), content);
}

#[cfg(unix)]
#[test]
fn secure_json_config_refuses_symlink_and_tightens_file_mode() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let target = project.path().join("target.json");
    let config = project.path().join(".mcp.json");
    std::fs::write(&target, "{\"mcpServers\":{\"lm-resizer\":{}}}").unwrap();
    symlink(&target, &config).unwrap();
    for action in ["install", "uninstall"] {
        let out = cli(
            home.path(),
            project.path(),
            &[action, "--client", "claude", "--scope", "project"],
        );
        assert!(!out.status.success(), "{action}: {out:?}");
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "{\"mcpServers\":{\"lm-resizer\":{}}}"
        );
    }
    std::fs::remove_file(&config).unwrap();
    std::fs::write(&config, "{}").unwrap();
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o664)).unwrap();
    let out = cli(
        home.path(),
        project.path(),
        &["install", "--client", "claude", "--scope", "project"],
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        std::fs::metadata(config).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[cfg(unix)]
#[test]
fn secure_trust_registry_refuses_symlink() {
    use std::os::unix::fs::symlink;
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let state = home.path().join("state");
    std::fs::create_dir(&state).unwrap();
    let target = home.path().join("target.json");
    std::fs::write(&target, "[]").unwrap();
    symlink(&target, state.join("trusted-filters.json")).unwrap();
    let out = cli(home.path(), project.path(), &["list-trusted-filters"]);
    assert!(!out.status.success(), "{out:?}");
    assert_eq!(std::fs::read_to_string(target).unwrap(), "[]");
}

#[cfg(unix)]
#[test]
fn secure_json_config_protects_private_directory() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let cursor = project.path().join(".cursor");
    let target = project.path().join("other");
    std::fs::create_dir(&target).unwrap();
    symlink(&target, &cursor).unwrap();
    let out = cli(
        home.path(),
        project.path(),
        &["install", "--client", "cursor", "--scope", "project"],
    );
    assert!(!out.status.success(), "{out:?}");
    assert!(!target.join("mcp.json").exists());
    std::fs::remove_file(&cursor).unwrap();
    std::fs::create_dir(&cursor).unwrap();
    std::fs::set_permissions(&cursor, std::fs::Permissions::from_mode(0o775)).unwrap();
    let out = cli(
        home.path(),
        project.path(),
        &["install", "--client", "cursor", "--scope", "project"],
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        std::fs::metadata(cursor).unwrap().permissions().mode() & 0o777,
        0o700
    );
}

#[cfg(unix)]
#[test]
fn secure_trust_registry_tightens_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let state = home.path().join("state");
    std::fs::create_dir(&state).unwrap();
    let registry = state.join("trusted-filters.json");
    std::fs::write(&registry, "[]").unwrap();
    std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o775)).unwrap();
    std::fs::set_permissions(&registry, std::fs::Permissions::from_mode(0o664)).unwrap();
    let out = cli(home.path(), project.path(), &["list-trusted-filters"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        std::fs::metadata(state).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        std::fs::metadata(registry).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn cycle_all_project_ne_touche_pas_codex_global() {
    for preexisting in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let config = home.path().join(".codex/config.toml");
        let content = "model = \"test\"\n[mcp_servers.lm_resizer]\ncommand = \"existing\"\n";
        if preexisting {
            std::fs::create_dir_all(config.parent().unwrap()).unwrap();
            std::fs::write(&config, content).unwrap();
        }
        for action in ["install", "uninstall"] {
            let out = cli(
                home.path(),
                project.path(),
                &[action, "--client", "all", "--scope", "project"],
            );
            assert!(out.status.success(), "{action}: {out:?}");
            if preexisting {
                assert_eq!(
                    std::fs::read_to_string(&config).unwrap(),
                    content,
                    "{action}"
                );
            } else {
                assert!(
                    !config.exists(),
                    "{action} a créé une configuration Codex globale"
                );
            }
        }
        assert_eq!(
            files(project.path()),
            vec![".cursor/mcp.json", ".vscode/mcp.json"]
        );
        assert!(!project.path().join(".mcp.json").exists());
        for path in [".cursor/mcp.json", ".vscode/mcp.json"] {
            assert_empty_json_config(&project.path().join(path));
        }
    }
}

#[test]
fn cycle_all_global_installe_codex_sans_toucher_au_projet() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    for action in ["install", "uninstall"] {
        let out = cli(
            home.path(),
            project.path(),
            &[action, "--client", "all", "--scope", "global"],
        );
        assert!(out.status.success(), "{action}: {out:?}");
        assert!(files(project.path()).is_empty());
        let config = std::fs::read_to_string(home.path().join(".codex/config.toml")).unwrap();
        assert_eq!(
            config.contains("[mcp_servers.lm_resizer]"),
            action == "install"
        );
    }
}

#[test]
fn uninstall_preserves_preexisting_mcp_file_after_removing_our_server() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join(".mcp.json");
    std::fs::write(
        &path,
        r#"{"mcpServers":{"lm-resizer":{"command":"lm-resizer"}}}"#,
    )
    .unwrap();
    let result = cli(
        home.path(),
        project.path(),
        &["uninstall", "--client", "claude", "--scope", "project"],
    );
    assert!(result.status.success(), "{result:?}");
    let value: Value = serde_json::from_str(
        &std::fs::read_to_string(&path).expect("fichier utilisateur supprimé"),
    )
    .unwrap();
    assert!(value
        .get("mcpServers")
        .and_then(Value::as_object)
        .is_none_or(|servers| !servers.contains_key("lm-resizer")));
}

#[test]
fn uninstall_hooks_removes_only_files_created_for_hooks() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let existing = project.path().join("AGENTS.md");
    std::fs::write(&existing, "").unwrap();
    for action in ["install-hooks", "install-hooks", "uninstall-hooks"] {
        let result = cli(home.path(), project.path(), &[action, "--client", "all"]);
        assert!(result.status.success(), "{action}: {result:?}");
    }
    assert!(existing.exists(), "fichier préexistant supprimé");
    assert!(
        !project.path().join("CLAUDE.md").exists(),
        "fichier créé non supprimé"
    );
}

#[test]
fn uninstall_removes_only_unchanged_mcp_files_created_by_install() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join(".mcp.json");
    for action in ["install", "install", "uninstall"] {
        let out = cli(
            home.path(),
            project.path(),
            &[action, "--client", "claude", "--scope", "project"],
        );
        assert!(out.status.success(), "{action}: {out:?}");
    }
    assert!(!path.exists(), "configuration created by install remains");
}

#[test]
fn uninstall_preserves_replaced_mcp_file_even_with_identical_contents() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join(".mcp.json");
    let out = cli(
        home.path(),
        project.path(),
        &["install", "--client", "claude", "--scope", "project"],
    );
    assert!(out.status.success(), "{out:?}");
    let content = std::fs::read(&path).unwrap();
    std::fs::rename(&path, project.path().join("saved.json")).unwrap();
    std::fs::write(&path, content).unwrap();
    let out = cli(
        home.path(),
        project.path(),
        &["uninstall", "--client", "claude", "--scope", "project"],
    );
    assert!(out.status.success(), "{out:?}");
    assert!(path.exists(), "replacement created by user was removed");
}

#[test]
fn uninstall_preserves_user_content_added_after_install() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join(".mcp.json");
    let out = cli(
        home.path(),
        project.path(),
        &["install", "--client", "claude", "--scope", "project"],
    );
    assert!(out.status.success(), "{out:?}");
    let mut config: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config["user_setting"] = json!(true);
    std::fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
    let out = cli(
        home.path(),
        project.path(),
        &["uninstall", "--client", "claude", "--scope", "project"],
    );
    assert!(out.status.success(), "{out:?}");
    let left: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(left["user_setting"], true);
}

#[test]
fn uninstall_preserves_a_file_that_existed_before_install() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join(".mcp.json");
    std::fs::write(&path, "{}").unwrap();
    for action in ["install", "uninstall"] {
        let out = cli(
            home.path(),
            project.path(),
            &[action, "--client", "claude", "--scope", "project"],
        );
        assert!(out.status.success(), "{action}: {out:?}");
    }
    assert_empty_json_config(&path);
}

#[test]
fn reinstall_after_user_edits_does_not_claim_ownership() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join(".mcp.json");
    let out = cli(
        home.path(),
        project.path(),
        &["install", "--client", "claude", "--scope", "project"],
    );
    assert!(out.status.success(), "{out:?}");
    let mut config: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config["user_setting"] = json!(true);
    std::fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
    let out = cli(
        home.path(),
        project.path(),
        &["install", "--client", "claude", "--scope", "project"],
    );
    assert!(out.status.success(), "{out:?}");
    config = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config.as_object_mut().unwrap().remove("user_setting");
    std::fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
    let out = cli(
        home.path(),
        project.path(),
        &["uninstall", "--client", "claude", "--scope", "project"],
    );
    assert!(out.status.success(), "{out:?}");
    assert_empty_json_config(&path);
}
