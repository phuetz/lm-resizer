//! Contrats des enveloppes d'exécution (`nice`, `ionice`, `timeout`, `stdbuf`,
//! `nohup`, `setsid`, `chrt`, `taskset`, `env`) et de leurs combinaisons :
//! - routage de filtre (`tool-output` et `exec`) ;
//! - clé `by_command` dans `stats --json` ;
//! - reconnaissance des lanceurs de tests ;
//! - décisions de `rewrite-shell` et du hook `PreToolUse` (interactif, veille,
//!   anti-récursion, `head`, enveloppes exclues ou illisibles) ;
//! - préservation sans perte de la sortie et du code 124 de `timeout`.
#![cfg(unix)]

use serde_json::{json, Value};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn cli(state: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("LM_RESIZER_STATE_DIR", state)
        .env_remove("LM_RESIZER_STORE")
        .env("LM_RESIZER_TRACKING", "1")
        .env("LM_RESIZER_TEE", "1")
        .args(args)
        .output()
        .unwrap()
}

fn cli_with_stdin(state: &Path, args: &[&str], stdin_text: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("LM_RESIZER_STATE_DIR", state)
        .env_remove("LM_RESIZER_STORE")
        .env("LM_RESIZER_TRACKING", "1")
        .env("LM_RESIZER_TEE", "1")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(stdin_text.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn tool_output_json(state: &Path, command: &str, raw: &str, exit_code: i32) -> Value {
    let code = exit_code.to_string();
    let out = cli_with_stdin(
        state,
        &[
            "tool-output",
            "--json",
            "--command",
            command,
            "--exit-code",
            &code,
        ],
        raw,
    );
    assert_eq!(
        out.status.code(),
        Some(exit_code),
        "tool-output failed for `{command}`: stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn stats_json(state: &Path) -> Value {
    let out = cli(state, &["stats", "--json"]);
    assert!(
        out.status.success(),
        "stats failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn by_command_names(stats: &Value) -> Vec<String> {
    stats["exec_history"]["by_command"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap().to_string())
        .collect()
}

fn by_filter_names(stats: &Value) -> Vec<String> {
    stats["exec_history"]["by_filter"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap().to_string())
        .collect()
}

fn rewrite_shell(state: &Path, command: &str) -> Value {
    let out = cli(state, &["rewrite-shell", "--json", command]);
    assert!(
        out.status.success(),
        "rewrite-shell failed for `{command}`: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn pretooluse_hook(state: &Path, command: &str) -> Option<String> {
    let payload = json!({
        "tool_name": "Bash",
        "tool_input": { "command": command }
    })
    .to_string();
    let out = cli_with_stdin(state, &["hook", "--event", "PreToolUse"], &payload);
    assert!(
        out.status.success(),
        "hook PreToolUse failed for `{command}`: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    if stdout.trim().is_empty() {
        return None;
    }
    let parsed: Value = serde_json::from_str(&stdout).unwrap();
    parsed
        .pointer("/hookSpecificOutput/updatedInput/command")
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn npm_install_raw() -> String {
    format!(
        "{}added 12 packages in 2s\naudited 12 packages\n",
        "Progress: resolved 100\n".repeat(40)
    )
}

fn assert_npm_wrapper_forms(forms: &[&str], unreadable_forms: &[&str]) {
    let raw = npm_install_raw();
    for form in forms {
        let state = tempfile::tempdir().unwrap();
        let report = tool_output_json(state.path(), form, &raw, 0);
        assert_eq!(
            report["filter"].as_str(),
            Some("native:packages"),
            "forme reconnue mal routée : `{form}` -> {report}"
        );
        assert!(
            report["compressed_bytes"].as_u64().unwrap()
                < report["original_bytes"].as_u64().unwrap(),
            "forme reconnue non réduite : `{form}` -> {report}"
        );
        let stats = stats_json(state.path());
        assert_eq!(
            by_command_names(&stats),
            vec!["npm install".to_string()],
            "by_command inattendu pour `{form}` : {stats}"
        );
        assert_eq!(
            by_filter_names(&stats),
            vec!["native:packages".to_string()],
            "by_filter inattendu pour `{form}` : {stats}"
        );
    }
    for form in unreadable_forms {
        let state = tempfile::tempdir().unwrap();
        let report = tool_output_json(state.path(), form, &raw, 0);
        assert_eq!(
            report["filter"].as_str(),
            Some("lossless:generic"),
            "forme illisible déballée à tort : `{form}` -> {report}"
        );
        assert_eq!(
            report["output"].as_str(),
            Some(raw.as_str()),
            "forme illisible altérée : `{form}`"
        );
    }
}

#[test]
fn wrapper_nice_routes_filter_and_stats() {
    assert_npm_wrapper_forms(
        &[
            "nice npm install",
            "nice -n 10 npm install",
            "nice -n10 npm install",
            "nice -n -5 npm install",
            "nice -10 npm install",
            "nice --adjustment=10 npm install",
            "nice --adjustment 10 npm install",
            "nice -- npm install",
            "/usr/bin/nice -n 10 npm install",
        ],
        &[
            "nice",
            "nice -n 10",
            "nice -n foo npm install",
            "nice --unknown npm install",
            "nice --help npm install",
        ],
    );
}

#[test]
fn wrapper_ionice_routes_filter_and_stats() {
    assert_npm_wrapper_forms(
        &[
            "ionice -c 3 npm install",
            "ionice -c3 npm install",
            "ionice -c 2 -n 7 npm install",
            "ionice -c2 -n7 npm install",
            "ionice -t -c 3 npm install",
            "ionice -tc3 npm install",
            "ionice --class=idle --ignore npm install",
            "ionice --class best-effort --classdata 7 npm install",
            "ionice -- npm install",
        ],
        &[
            "ionice",
            "ionice -p 1234",
            "ionice -P 1234",
            "ionice -u 1000",
            "ionice -c bogus npm install",
            "ionice -n 99 npm install",
            "ionice --unknown npm install",
        ],
    );
}

#[test]
fn wrapper_timeout_routes_filter_and_stats() {
    assert_npm_wrapper_forms(
        &[
            "timeout 600 npm install",
            "timeout 10s npm install",
            "timeout 0.5m npm install",
            "timeout -k 5s -s TERM 60 npm install",
            "timeout --kill-after=5s --signal=KILL --preserve-status --foreground -v 30 npm install",
            "timeout -vk 5s 60 npm install",
            "timeout -- 600 npm install",
            "/usr/bin/timeout 60 npm install",
        ],
        &[
            "timeout",
            "timeout 600",
            "timeout notaduration npm install",
            "timeout -k bad 60 npm install",
            "timeout --unknown 60 npm install",
        ],
    );
}

#[test]
fn wrapper_stdbuf_routes_filter_and_stats() {
    assert_npm_wrapper_forms(
        &[
            "stdbuf -oL npm install",
            "stdbuf -eL npm install",
            "stdbuf -i0 -oL -eL npm install",
            "stdbuf -o 0 -e 4K npm install",
            "stdbuf --output=L --error=0 --input=0 npm install",
            "stdbuf -oL -- npm install",
        ],
        &[
            "stdbuf",
            "stdbuf npm install",
            "stdbuf -iL npm install",
            "stdbuf -oBOGUS npm install",
            "stdbuf --unknown -oL npm install",
        ],
    );
}

#[test]
fn wrapper_nohup_routes_filter_and_stats() {
    assert_npm_wrapper_forms(
        &["nohup npm install", "nohup -- npm install"],
        &[
            "nohup",
            "nohup --",
            "nohup --help npm install",
            "nohup -x npm install",
        ],
    );
}

#[test]
fn wrapper_setsid_routes_filter_and_stats() {
    assert_npm_wrapper_forms(
        &[
            "setsid npm install",
            "setsid -w npm install",
            "setsid --wait --ctty npm install",
            "setsid -f npm install",
            "setsid -wc npm install",
            "setsid -- npm install",
        ],
        &[
            "setsid",
            "setsid -w",
            "setsid --unknown npm install",
            "setsid --help npm install",
        ],
    );
}

#[test]
fn wrapper_chrt_routes_filter_and_stats() {
    assert_npm_wrapper_forms(
        &[
            "chrt -o 0 npm install",
            "chrt -b 0 npm install",
            "chrt -i 0 npm install",
            "chrt -f 10 npm install",
            "chrt --rr -R 5 npm install",
            "chrt -d -T 1000 -P 2000 -D 2000 0 npm install",
            "chrt -o -- 0 npm install",
        ],
        &[
            "chrt",
            "chrt -p 1234",
            "chrt -m",
            "chrt -v -o 0 npm install",
            "chrt -o notanint npm install",
            "chrt --unknown 0 npm install",
        ],
    );
}

#[test]
fn wrapper_taskset_routes_filter_and_stats() {
    assert_npm_wrapper_forms(
        &[
            "taskset 0x3 npm install",
            "taskset 03 npm install",
            "taskset -c 0-3 npm install",
            "taskset --cpu-list 0,2-5:2 npm install",
            "taskset -c -- 0,1 npm install",
        ],
        &[
            "taskset",
            "taskset -p 1234",
            "taskset -pc 0,1 1234",
            "taskset zzz npm install",
            "taskset -c badcpu npm install",
            "taskset --unknown 0x1 npm install",
        ],
    );
}

#[test]
fn wrapper_env_stats_and_routing() {
    assert_npm_wrapper_forms(
        &[
            "env FOO=1 npm install",
            "env -C cowork npm install",
            "env -i -u X npm install",
            "env --unset=X --chdir=cowork FOO=1 npm install",
            "env - FOO=1 npm install",
            "env -- npm install",
            "env -- FOO=1 npm install",
        ],
        &[
            "env",
            "env FOO=1",
            "env -S 'npm install'",
            "env -v npm install",
            "env --debug npm install",
            "env --unknown npm install",
        ],
    );
}

#[test]
fn wrapper_combinations_route_and_stats() {
    let npm_raw = npm_install_raw();
    let test_raw =
        "running 3 tests\ntest a ... ok\ntest b ... ok\ntest result: ok. 3 passed; 0 failed\n";
    let build_raw = format!(
        "{}    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.23s\n",
        "   Compiling crate_a v0.1.0\n".repeat(25)
    );

    // 1. Combinaison explicite de la mission : env + nice + timeout + cargo test
    {
        let state = tempfile::tempdir().unwrap();
        let report = tool_output_json(
            state.path(),
            "env A=1 nice -n 10 timeout 600 cargo test",
            test_raw,
            0,
        );
        assert_eq!(report["filter"].as_str(), Some("lossless:test-output"));
        let stats = stats_json(state.path());
        assert_eq!(by_command_names(&stats), vec!["cargo test".to_string()]);
        assert_eq!(
            by_filter_names(&stats),
            vec!["lossless:test-output".to_string()]
        );
    }

    // 2. Combinaison env + nice + timeout + npm install (filtre réducteur)
    {
        let state = tempfile::tempdir().unwrap();
        let report = tool_output_json(
            state.path(),
            "env A=1 nice -n 10 timeout 600 npm install",
            &npm_raw,
            0,
        );
        assert_eq!(report["filter"].as_str(), Some("native:packages"));
        let stats = stats_json(state.path());
        assert_eq!(by_command_names(&stats), vec!["npm install".to_string()]);
    }

    // 3. Combinaison ionice + nice + stdbuf + cargo build
    {
        let state = tempfile::tempdir().unwrap();
        let report = tool_output_json(
            state.path(),
            "ionice -c 3 nice -n 10 stdbuf -oL -eL cargo build",
            &build_raw,
            0,
        );
        assert_eq!(report["filter"].as_str(), Some("native:cargo-build"));
        let stats = stats_json(state.path());
        assert_eq!(by_command_names(&stats), vec!["cargo build".to_string()]);
    }

    // 4. Combinaison longue nohup + setsid + taskset + chrt + nice + python3 -m pytest
    {
        let state = tempfile::tempdir().unwrap();
        let report = tool_output_json(
            state.path(),
            "nohup setsid -w taskset -c 0-3 chrt -b 0 nice -n 10 python3 -m pytest -q",
            "3 passed in 0.12s\n",
            0,
        );
        assert_eq!(report["filter"].as_str(), Some("lossless:test-output"));
        let stats = stats_json(state.path());
        assert_eq!(by_command_names(&stats), vec!["python3 -m".to_string()]);
    }

    // 5. Enveloppe valide devant une enveloppe illisible : tout reste prudent (lossless:generic)
    {
        let state = tempfile::tempdir().unwrap();
        let report = tool_output_json(state.path(), "nice -n 10 env -S 'npm install'", &npm_raw, 0);
        assert_eq!(report["filter"].as_str(), Some("lossless:generic"));
        assert_eq!(report["output"].as_str(), Some(npm_raw.as_str()));
    }
}

#[test]
fn wrapper_test_runners_preserve_json_payload_without_structured_codec() {
    // Un tableau JSON répétitif que le codec structuré compresserait si le producteur était
    // inconnu (`nice` non déballé), mais que la porte `test_views::runner` doit laisser brut.
    let items: Vec<Value> = (0..25)
        .map(|i| json!({"id": i, "status": "passed", "suite": "integration"}))
        .collect();
    let json_raw = serde_json::to_string_pretty(&items).unwrap() + "\n";

    for cmd in [
        "nice -n 10 pytest -q",
        "nice -n 10 /usr/bin/python3 -m pytest -q",
        "timeout 60 uv run pytest -q",
        "ionice -c 3 npx vitest run",
        "env CI=1 nice -n 10 timeout 600 cargo test",
    ] {
        let state = tempfile::tempdir().unwrap();
        let report = tool_output_json(state.path(), cmd, &json_raw, 0);
        assert_eq!(
            report["filter"].as_str(),
            Some("lossless:test-output"),
            "porte test_views manquée pour `{cmd}` -> {report}"
        );
        assert_eq!(
            report["output"].as_str(),
            Some(json_raw.as_str()),
            "sortie de tests modifiée pour `{cmd}`"
        );
    }
}

#[test]
fn wrapper_rewrite_shell_and_pretooluse_hook_respect_inner_command() {
    let state = tempfile::tempdir().unwrap();

    // Commandes finies avec filtre réducteur sous enveloppe : réécrites dans rewrite-shell ET PreToolUse.
    for cmd in [
        "nice -n 10 git status",
        "timeout 60 cargo build",
        "env A=1 nice -n 10 npm install",
        "stdbuf -oL rg pattern src",
        "ionice -c 3 nice -n 10 docker ps",
        "setsid -w cargo build",
        "nice -n 10 setsid --wait cargo build",
    ] {
        let rw = rewrite_shell(state.path(), cmd);
        assert_eq!(
            rw["changed"].as_bool(),
            Some(true),
            "rewrite-shell aurait dû réécrire `{cmd}` : {rw}"
        );
        assert_eq!(
            rw["rewritten"].as_str(),
            Some(format!("lm-resizer exec -- {cmd}").as_str()),
            "rewrite-shell a altéré la commande enveloppée `{cmd}` : {rw}"
        );

        let hooked = pretooluse_hook(state.path(), cmd);
        assert!(
            hooked
                .as_deref()
                .is_some_and(|s| s.ends_with(&format!(" exec -- {cmd}"))),
            "PreToolUse aurait dû réécrire `{cmd}`, obtenu : {hooked:?}"
        );
    }

    // Commandes interactives (ALWAYS), sorties en direct (veilles/suiveurs), lanceurs de tests,
    // anti-récursion, setsid -f, head enveloppé, enveloppes exclues ou illisibles : JAMAIS réécrites.
    for raw_only in [
        // ALWAYS
        "nice -n 10 vim src/main.rs",
        "timeout 60 ssh prod",
        "env TERM=xterm nice -n 10 htop",
        "nohup less README.md",
        // Sortie en direct / veilles
        "nice -n 10 tail -f app.log",
        "timeout 30 npm run dev",
        "env CI=1 nice -n 10 npx tsc -w",
        "ionice -c 3 python3 -m pytest -f",
        "nice -n 10 bash -lc 'tsc -w'",
        // Lanceurs de tests (sortie brute)
        "nice -n 10 cargo test",
        "env A=1 nice -n 10 timeout 600 pytest -q",
        // Anti-récursion
        "nice -n 10 lm-resizer exec -- git status",
        "timeout 60 lm-resizer exec -- cargo build",
        // Fork arrière-plan et `setsid` sans `-w`/`--wait` (perdrait le code d'échec hors terminal)
        "setsid cargo build",
        "setsid -c cargo build",
        "setsid -- cargo build",
        "setsid -f cargo build",
        "nice -n 10 setsid cargo build",
        // `head` enveloppé : ne pas perdre l'enveloppe en passant par `lm-resizer read`
        "nice -n 10 head -n 5 Cargo.toml",
        "env -C src head -n 5 main.rs",
        // Enveloppes exclues (ajoutent leur propre sortie)
        "time cargo build",
        "/usr/bin/time -v npm install",
        "strace ls",
        "nice -n 10 time cargo build",
        // Enveloppes illisibles
        "env -S 'git status'",
        "nice --bogus git status",
    ] {
        let rw = rewrite_shell(state.path(), raw_only);
        assert_eq!(
            rw["changed"].as_bool(),
            Some(false),
            "rewrite-shell ne devait PAS réécrire `{raw_only}` : {rw}"
        );

        let hooked = pretooluse_hook(state.path(), raw_only);
        assert!(
            hooked.is_none(),
            "PreToolUse ne devait PAS réécrire `{raw_only}`, obtenu : {hooked:?}"
        );
    }
}

#[test]
fn wrapper_timeout_expiry_preserves_exit_124_and_diagnostic_lines() {
    match Command::new("timeout")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // Write directly so the message remains visible under the test
            // harness's default output capture, including in CI logs.
            let _ = writeln!(
                std::io::stderr(),
                "[SKIP] timeout absent du PATH : expiration réelle non testée"
            );
            return;
        }
        Err(error) => panic!("impossible de lancer timeout : {error}"),
    }
    // 1. Exécution réelle d'un `timeout -v` qui expire sur un faux `npm install` :
    //    le code de sortie 124 et la ligne `timeout: sending signal TERM` restent visibles.
    let dir = tempfile::tempdir().unwrap();
    let state_expire = dir.path().join("state-expire");
    std::fs::create_dir_all(&state_expire).unwrap();

    let fake_npm_slow = dir.path().join("npm");
    std::fs::write(
        &fake_npm_slow,
        "#!/bin/sh\nfor i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do echo \"Progress: resolved $i\"; done\necho \"added 1 package\"\nsleep 5\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake_npm_slow, std::fs::Permissions::from_mode(0o755)).unwrap();

    let out = cli(
        &state_expire,
        &[
            "exec",
            "--",
            "timeout",
            "-v",
            "0.15",
            fake_npm_slow.to_str().unwrap(),
            "install",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(124),
        "timeout doit conserver le code de sortie 124 : stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("[FAIL] Command failed (exit code: 124)"),
        "bannière d'échec 124 absente :\n{stdout}"
    );
    assert!(
        stdout.contains("timeout: sending signal"),
        "ligne de diagnostic de `timeout -v` perdue :\n{stdout}"
    );
    let stats_exp = stats_json(&state_expire);
    let expected_key = format!("{} install", fake_npm_slow.display());
    assert_eq!(
        by_command_names(&stats_exp),
        vec![expected_key],
        "by_command doit nommer le programme intérieur même en timeout : {stats_exp}"
    );
}

#[test]
fn wrapper_timeout_diagnostic_lines_survive_find_and_docker_filters() {
    // Cette garde reste exercée même lorsque `timeout` n'est pas installé.
    let state_ok = tempfile::tempdir().unwrap();
    // Garde sans perte sur un filtre qui réorganise/indente les lignes (`find` et `docker build`) :
    //    une ligne `timeout: sending signal TERM...` ne doit jamais disparaître ni être altérée.
    let find_raw = format!(
        "{}timeout: sending signal TERM to command 'find'\n",
        (0..40)
            .map(|i| format!("src/subdir/file_{i:02}.rs\n"))
            .collect::<String>()
    );
    let find_report = tool_output_json(state_ok.path(), "timeout -v 1 find src", &find_raw, 124);
    assert!(
        find_report["output"]
            .as_str()
            .unwrap()
            .lines()
            .any(|line| line == "timeout: sending signal TERM to command 'find'"),
        "ligne timeout perdue ou altérée par `find` : {find_report}"
    );

    let docker_raw = "#1 [internal] load build definition from Dockerfile\n\
#2 [1/2] FROM alpine:3.20\n\
#3 [2/2] RUN sleep 60\n\
timeout: sending signal TERM to command 'docker'\n";
    let docker_report = tool_output_json(
        state_ok.path(),
        "timeout -v 1 docker build .",
        docker_raw,
        124,
    );
    assert!(
        docker_report["output"]
            .as_str()
            .unwrap()
            .lines()
            .any(|line| line == "timeout: sending signal TERM to command 'docker'"),
        "ligne timeout perdue par `docker build` : {docker_report}"
    );
}

#[test]
fn wrapper_excluded_output_adders_stay_lossless_generic() {
    let npm_raw = format!(
        "{}real\t0m1.234s\nuser\t0m0.500s\nsys\t0m0.100s\n",
        npm_install_raw()
    );
    for (cmd, expected_key) in [
        ("time npm install", "time npm"),
        ("/usr/bin/time -v npm install", "/usr/bin/time -v"),
        ("strace npm install", "strace npm"),
        ("strace -f npm install", "strace -f"),
        ("nice -n 10 time npm install", "time npm"),
    ] {
        let state = tempfile::tempdir().unwrap();
        let report = tool_output_json(state.path(), cmd, &npm_raw, 0);
        assert_eq!(
            report["filter"].as_str(),
            Some("lossless:generic"),
            "enveloppe exclue non laissée en lossless:generic pour `{cmd}` : {report}"
        );
        assert_eq!(
            report["output"].as_str(),
            Some(npm_raw.as_str()),
            "lignes de `{cmd}` altérées"
        );
        let stats = stats_json(state.path());
        assert_eq!(
            by_command_names(&stats),
            vec![expected_key.to_string()],
            "by_command inattendu pour `{cmd}` : {stats}"
        );
    }
}

#[cfg(target_os = "linux")]
fn write_failing_fake_cargo(dir: &Path) {
    let fake_cargo = dir.join("cargo");
    std::fs::write(
        &fake_cargo,
        "#!/bin/sh\n\
         for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do echo \"   Compiling demo v0.1.$i\"; done\n\
         sleep 0.05\n\
         echo 'error[E0308]: mismatched types' >&2\n\
         exit 101\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake_cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(target_os = "linux")]
fn run_pretooluse_chain_detached(
    state: &Path,
    fake_bin: &Path,
    command: &str,
) -> (Option<String>, Output) {
    let hooked = pretooluse_hook(state, command);
    let effective = hooked.as_deref().unwrap_or(command);
    let path = format!(
        "{}:{}",
        fake_bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    // `setsid -f -w` détache de `/dev/tty` (cas d'un agent sans terminal de contrôle,
    // même si `cargo test` est lancé depuis un terminal) et propage le code de sortie
    // du `bash` parent, lequel reste parent (pas d'optimisation `exec`) grâce à `; c=$?; exit $c`.
    let out = Command::new("setsid")
        .args([
            "-f",
            "-w",
            "bash",
            "-c",
            &format!("{effective}; c=$?; exit $c"),
        ])
        .env("PATH", path)
        .env("LM_RESIZER_STATE_DIR", state)
        .env_remove("LM_RESIZER_STORE")
        .env("LM_RESIZER_TRACKING", "1")
        .env("LM_RESIZER_TEE", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    (hooked, out)
}

#[cfg(target_os = "linux")]
#[test]
fn explicit_exec_setsid_preserves_child_status_without_a_terminal() {
    let cases: &[(&[&str], &[&str], i32)] = &[
        (&[], &["setsid", "false"], 1),
        (
            &["--stream", "--json"],
            &["env", "TEMOIN=1", "setsid", "sh", "-c", "exit 7"],
            7,
        ),
    ];
    let state = tempfile::tempdir().unwrap().keep();
    for (flags, command, status) in cases {
        let out = Command::new("setsid")
            .args(["--wait", env!("CARGO_BIN_EXE_lm-resizer"), "exec"])
            .args(*flags)
            .arg("--")
            .args(*command)
            .env("LM_RESIZER_STATE_DIR", &state)
            .env("LM_RESIZER_TEE", "0")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(*status),
            "exec must return the child exit status for {command:?} without a terminal: {out:?}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn wrapper_setsid_hook_chain_preserves_failure_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let fake_bin = dir.path().join("bin");
    std::fs::create_dir_all(&fake_bin).unwrap();
    write_failing_fake_cargo(&fake_bin);

    for (cmd, expected_code) in [("setsid cargo build", 101), ("setsid -c cargo build", 1)] {
        let state = tempfile::tempdir().unwrap();
        let (hooked, out) = run_pretooluse_chain_detached(state.path(), &fake_bin, cmd);
        assert_eq!(
            out.status.code(),
            Some(expected_code),
            "la chaîne crochet -> exécution a perdu le code d'échec pour `{cmd}` (réécrit={hooked:?}) ; stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        assert!(
            hooked.is_none(),
            "PreToolUse ne doit pas réécrire `{cmd}` sans `-w`/`--wait` : {hooked:?}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn wrapper_nice_setsid_hook_chain_preserves_failure_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let fake_bin = dir.path().join("bin");
    std::fs::create_dir_all(&fake_bin).unwrap();
    write_failing_fake_cargo(&fake_bin);

    let cmd = "nice -n 10 setsid cargo build";
    let state = tempfile::tempdir().unwrap();
    let (hooked, out) = run_pretooluse_chain_detached(state.path(), &fake_bin, cmd);
    assert_eq!(
        out.status.code(),
        Some(101),
        "la chaîne crochet -> exécution a perdu le code d'échec pour `{cmd}` (réécrit={hooked:?}) ; stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(
        hooked.is_none(),
        "PreToolUse ne doit pas réécrire `{cmd}` sans `-w`/`--wait` : {hooked:?}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn wrapper_setsid_wait_hook_chain_rewrites_and_preserves_failure_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let fake_bin = dir.path().join("bin");
    std::fs::create_dir_all(&fake_bin).unwrap();
    write_failing_fake_cargo(&fake_bin);

    for cmd in [
        "setsid -w cargo build",
        "nice -n 10 setsid --wait cargo build",
    ] {
        let state = tempfile::tempdir().unwrap();
        let (hooked, out) = run_pretooluse_chain_detached(state.path(), &fake_bin, cmd);
        assert!(
            hooked
                .as_deref()
                .is_some_and(|s| s.ends_with(&format!(" exec -- {cmd}"))),
            "PreToolUse devait réécrire `{cmd}` avec `-w`/`--wait`, obtenu : {hooked:?}"
        );
        assert_eq!(
            out.status.code(),
            Some(101),
            "la chaîne crochet -> exécution devait conserver le code 101 pour `{cmd}` ; stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains("error[E0308]: mismatched types"),
            "diagnostic d'erreur perdu pour `{cmd}` :\n{stdout}"
        );
        let stats = stats_json(state.path());
        assert_eq!(
            by_command_names(&stats),
            vec!["cargo build".to_string()],
            "by_command inattendu pour `{cmd}` : {stats}"
        );
        assert_eq!(
            by_filter_names(&stats),
            vec!["native:cargo-build".to_string()],
            "by_filter inattendu pour `{cmd}` : {stats}"
        );
    }

    // Cohérence de la sous-commande `rewrite --json` : `setsid` sans `-w` refusé, `-w` accepté.
    let state_rw = tempfile::tempdir().unwrap();
    for (args, expected_supported) in [
        (
            &["rewrite", "--json", "setsid", "cargo", "build"][..],
            false,
        ),
        (
            &[
                "rewrite", "--json", "nice", "-n", "10", "setsid", "cargo", "build",
            ][..],
            false,
        ),
        (
            &["rewrite", "--json", "setsid", "-w", "cargo", "build"][..],
            true,
        ),
    ] {
        let out = cli(state_rw.path(), args);
        assert!(out.status.success());
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            report["supported"].as_bool(),
            Some(expected_supported),
            "rewrite --json inattendu pour {args:?} : {report}"
        );
    }
}

#[test]
fn stats_reclassifies_legacy_wrapped_exec_history_on_read() {
    let state = tempfile::tempdir().unwrap();
    let legacy_history = [
        json!({
            "command": "nice -n 10 find src",
            "filter": "lossless:generic",
            "original_bytes": 1000,
            "compressed_bytes": 1000,
            "bytes_saved": 0
        }),
        json!({
            "command": "env A=1 git status",
            "filter": "lossless:generic",
            "original_bytes": 200,
            "compressed_bytes": 200,
            "bytes_saved": 0
        }),
    ]
    .iter()
    .map(Value::to_string)
    .collect::<Vec<_>>()
    .join("\n")
        + "\n";
    std::fs::write(state.path().join("exec-history.jsonl"), legacy_history).unwrap();

    let stats = stats_json(state.path());
    let mut names = by_command_names(&stats);
    names.sort_unstable();
    assert_eq!(
        names,
        vec!["find src".to_string(), "git status".to_string()],
        "les entrées historiques existantes doivent être reclassées à la lecture : {stats}"
    );
}
