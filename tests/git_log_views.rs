//! Une vue de `git log` ne fait jamais disparaître un commit : chaque entrée garde son hash court
//! et son sujet, ou la sortie est rendue brute. L'original reste relisible par `tee read`.
#![cfg(unix)]
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn git(dir: &Path, args: &[&str]) -> Vec<u8> {
    let output = Command::new("git")
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_DATE", "2026-10-01T12:00:00+0200")
        .env("GIT_COMMITTER_DATE", "2026-10-01T12:00:00+0200")
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    output.stdout
}

fn commit_file(dir: &Path, file: &str, line: &str, message: &[&str]) {
    use std::io::Write;
    let mut handle = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(file))
        .unwrap();
    writeln!(handle, "{line}").unwrap();
    git(dir, &["add", file]);
    let mut args = vec!["commit", "-q", "--allow-empty-message"];
    for part in message {
        args.extend(["-m", part]);
    }
    if message.is_empty() {
        args.extend(["-m", ""]);
    }
    git(dir, &args);
}

/// Dépôt de sept commits : corps vide, corps de plusieurs lignes avec pied `Signed-off-by`,
/// message vide, fusion, auteur accentué.
fn repository(with_sentinel: bool) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["config", "user.name", "Zoé Œuvre"]);
    git(path, &["config", "user.email", "zoe@example.test"]);
    commit_file(path, "a.txt", "un", &["sujet un"]);
    commit_file(
        path,
        "a.txt",
        "deux",
        &[
            "sujet deux",
            "corps 1\ncorps 2\n\ncorps 4\ncorps 5\n\nSigned-off-by: X <x@y.test>",
        ],
    );
    git(path, &["checkout", "-q", "-b", "side"]);
    commit_file(path, "b.txt", "côté", &["sujet côté"]);
    git(path, &["checkout", "-q", "main"]);
    commit_file(path, "a.txt", "trois", &["sujet trois"]);
    git(
        path,
        &["merge", "-q", "--no-ff", "side", "-m", "fusion de side"],
    );
    commit_file(path, "a.txt", "quatre", &[]);
    commit_file(path, "a.txt", "cinq", &["sujet cinq"]);
    if with_sentinel {
        // L'ancienne sentinelle de découpage, légitime dans un message.
        commit_file(
            path,
            "a.txt",
            "six",
            &["sujet six", "avant\n---END---\napres\nl1\nl2\nl3\nl4"],
        );
        commit_file(path, "a.txt", "sept", &["sujet ---END--- avec suffixe"]);
    }
    dir
}

fn lm_resizer(dir: &Path, state: &Path, args: &[&str]) -> std::process::Output {
    lm_resizer_with_input(dir, state, args, None)
}

fn lm_resizer_with_input(dir: &Path, state: &Path, args: &[&str], input: Option<&Path>) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .current_dir(dir)
        .env("LM_RESIZER_STATE_DIR", state)
        .env("LM_RESIZER_STORE", state.join("ccr.sqlite"))
        .env("LM_RESIZER_TRACKING", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(args)
        .stdin(test_input(input))
        .output()
        .unwrap()
}

fn test_input(input: Option<&Path>) -> Stdio {
    input.map_or_else(Stdio::null, |path| {
        Stdio::from(std::fs::File::open(path).unwrap())
    })
}

/// Seules les absences sont sautées : un programme présent qui échoue fait échouer le test.
fn available_program(candidates: &[&'static str]) -> Option<&'static str> {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var_os("PATH").unwrap_or_default();
    for &program in candidates {
        if std::env::split_paths(&path).any(|dir| {
            std::fs::metadata(dir.join(program))
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        }) {
            if program != candidates[0] {
                writeln!(
                    std::io::stderr().lock(),
                    "[INFO] {} remplacé par {program}",
                    candidates[0]
                )
                .unwrap();
            }
            return Some(program);
        }
    }
    // Écriture directe : visible même quand libtest capture les sorties des tests réussis.
    writeln!(
        std::io::stderr().lock(),
        "[SKIP] cas {} : aucun exécutable dans PATH",
        candidates.join(" / ")
    )
    .unwrap();
    None
}

/// (arguments après `git`, nombre de commits attendus, la sortie montre-t-elle le hash ?,
/// montre-t-elle le sujet ?)
type Form = (Vec<String>, usize, bool, bool);

fn form(args: &[&str], count: usize, has_hash: bool, has_subject: bool) -> Form {
    (
        args.iter().map(|a| a.to_string()).collect(),
        count,
        has_hash,
        has_subject,
    )
}

#[test]
fn every_git_log_form_keeps_each_commit_visible_or_raw() {
    check_forms(&repository(false), &common_forms(7));
}

#[test]
fn a_sentinel_inside_a_message_never_hides_a_commit() {
    check_forms(&repository(true), &common_forms(9));
}

fn common_forms(total: usize) -> Vec<Form> {
    vec![
        form(&["log"], total, true, true),
        form(&["log", "-n", "3"], 3, true, true),
        form(&["log", "--oneline"], total, true, true),
        form(&["log", "-p", "-n", "2"], 2, true, true),
        form(&["log", "-p"], total, true, true),
        form(&["log", "--stat"], total, true, true),
        form(&["log", "--stat", "-n", "3"], 3, true, true),
        form(&["log", "--pretty=fuller"], total, true, true),
        form(&["log", "--pretty=short"], total, true, true),
        form(&["log", "--decorate", "-n", "4"], 4, true, true),
        form(&["log", "--graph", "--oneline"], total, true, true),
        form(&["log", "--format=%h %s"], total, true, true),
        form(&["log", "--format=%s"], total, false, true),
    ]
}

/// Ajoute `extra` commits dont un à message vide : de quoi dépasser dix entrées de graphe.
fn add_commits(repo: &tempfile::TempDir, extra: usize) {
    for n in 0..extra {
        let subject = format!("sujet supplémentaire {n}");
        if n == 3 {
            commit_file(repo.path(), "a.txt", &format!("extra {n}"), &[]);
        } else {
            commit_file(repo.path(), "a.txt", &format!("extra {n}"), &[&subject]);
        }
    }
}

#[test]
fn git_global_options_never_hide_a_commit() {
    let repo = repository(false);
    add_commits(&repo, 10);
    let path = repo.path().display().to_string();
    let forms = vec![
        form(&["--no-pager", "log"], 17, true, true),
        form(&["--no-pager", "log", "--oneline"], 17, true, true),
        form(
            &["--no-pager", "log", "--graph", "--oneline"],
            17,
            true,
            true,
        ),
        form(&["--no-pager", "log", "--format=%H"], 17, true, false),
        form(&["--no-pager", "log", "--stat", "-n", "5"], 5, true, true),
        form(&["--no-pager", "log", "-p", "-n", "2"], 2, true, true),
        form(&["-C", &path, "log", "--oneline"], 17, true, true),
        form(&["-C", &path, "log", "--format=%H"], 17, true, false),
        form(
            &["-c", "color.ui=false", "log", "--oneline"],
            17,
            true,
            true,
        ),
        form(
            &["-c", "color.ui=false", "log", "--format=%H"],
            17,
            true,
            false,
        ),
        form(
            &["--git-dir", &format!("{path}/.git"), "log", "--oneline"],
            17,
            true,
            true,
        ),
        // Un alias ne se reconnaît pas : le brut est rendu.
        form(&["-c", "alias.lg=log --oneline", "lg"], 17, true, true),
        form(&["-c", "alias.lg=log --format=%H", "lg"], 17, true, false),
    ];
    check_forms(&repo, &forms);
}

/// Commits dont le message a un corps de huit lignes : la vue par commit est alors plus courte
/// que le brut et n'est pas rendue brute par la garde de non-croissance.
fn add_long_commits(repo: &tempfile::TempDir, count: usize) {
    let body = (0..8)
        .map(|n| format!("ligne de corps numéro {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    for n in 0..count {
        let subject = format!("sujet long {n}");
        commit_file(
            repo.path(),
            "a.txt",
            &format!("long {n}"),
            &[&subject, &body],
        );
    }
}

#[test]
fn a_message_that_looks_like_a_patch_never_hides_a_commit() {
    let repo = repository(false);
    add_commits(&repo, 2);
    // Le plus récent : sa première ligne est celle de `--format=%B`.
    let body = (0..1200)
        .map(|n| format!("ligne distincte {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    commit_file(
        repo.path(),
        "a.txt",
        "leurre",
        &["diff --git a/leurre b/leurre", &body],
    );
    let forms = vec![
        form(&["log", "--format=%B%n%H"], 10, true, true),
        form(&["log", "--format=%B"], 10, false, true),
        form(&["log", "--format=diff --git %H%n%B"], 10, true, true),
        form(&["log", "-p", "--format=%B%n%H"], 10, true, true),
        form(&["log"], 10, true, true),
        form(&["log", "--stat"], 10, true, true),
    ];
    check_forms(&repo, &forms);
}

#[test]
fn nul_separated_log_keeps_every_subject() {
    let repo = repository(false);
    add_long_commits(&repo, 4);
    let forms = vec![
        form(&["log", "-z"], 11, true, true),
        form(&["log", "-z", "--stat"], 11, true, true),
        form(&["log", "-z", "--format=%h %s"], 11, true, true),
        form(&["log", "-z", "--pretty=fuller"], 11, true, true),
    ];
    check_forms(&repo, &forms);
}

fn check_forms(repo: &tempfile::TempDir, forms: &[Form]) {
    let state = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for (args, count, has_hash, has_subject) in forms {
        let mut listing = vec!["log", "--format=%h%x09%s"];
        if let Some(position) = args.iter().position(|a| a == "-n") {
            listing.extend([args[position].as_str(), args[position + 1].as_str()]);
        }
        let expected = String::from_utf8(git(repo.path(), &listing)).unwrap();
        let commits: Vec<(&str, &str)> = expected
            .lines()
            .map(|row| row.split_once('\t').unwrap())
            .collect();
        assert_eq!(commits.len(), *count, "{args:?}");

        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let direct = git(repo.path(), &arg_refs);
        let mut wrapped = vec!["exec", "--", "git"];
        wrapped.extend(&arg_refs);
        let out = lm_resizer(repo.path(), state.path(), &wrapped);
        assert!(out.status.success(), "{args:?}: {out:?}");
        let view = String::from_utf8(out.stdout).unwrap();
        let missing: Vec<String> = commits
            .iter()
            .flat_map(|(hash, subject)| {
                let mut lost = Vec::new();
                if *has_hash && !view.contains(hash) {
                    lost.push(format!("hash {hash}"));
                }
                if *has_subject && !subject.is_empty() && !view.contains(subject) {
                    lost.push(format!("sujet {subject:?}"));
                }
                lost
            })
            .collect();
        if !missing.is_empty() {
            failures.push(format!("{args:?}: absent de la vue : {missing:?}"));
        }
        // L'original reste relisible.
        if let Some(id) = view
            .lines()
            .filter_map(|row| row.strip_prefix("[tee:"))
            .filter_map(|row| row.split_once(']').map(|(id, _)| id))
            .next_back()
        {
            let recalled = lm_resizer(repo.path(), state.path(), &["tee", "read", id]);
            if !recalled.status.success() || recalled.stdout != direct {
                failures.push(format!("{args:?}: tee read ne rend pas l'original"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Sortie de `exec -- git <args>` comparée à celle de Git seul : octet pour octet.
fn assert_raw_identical(
    repo: &tempfile::TempDir,
    state: &Path,
    args: &[&str],
    failures: &mut Vec<String>,
) {
    let direct = git(repo.path(), args);
    let mut wrapped = vec!["exec", "--", "git"];
    wrapped.extend(args);
    let out = lm_resizer(repo.path(), state, &wrapped);
    if !out.status.success() {
        failures.push(format!("{args:?}: code {:?}", out.status.code()));
    } else if out.stdout != direct {
        failures.push(format!(
            "{args:?}: la vue n'est pas le brut ({} octets contre {})",
            out.stdout.len(),
            direct.len()
        ));
    }
}

fn long_history() -> tempfile::TempDir {
    let repo = repository(false);
    add_long_commits(&repo, 8);
    repo
}

#[test]
fn user_chosen_formats_that_imitate_a_commit_header_stay_raw() {
    let repo = long_history();
    let state = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for args in [
        // `%T` est le hash d'arbre : ces en-têtes ne sont pas des identités de commit.
        vec!["log", "--format=commit %T%n%w(0,4,4)%b%n%H %s"],
        vec![
            "log",
            "--format=commit %T%n    ligne 1%n    ligne 2%n    ligne 3%n    ligne 4%n    %H %s",
        ],
        vec![
            "log",
            "--format=commit deadbeef%n    ligne 1%n    ligne 2%n    ligne 3%n    ligne 4%n    %H %s",
        ],
        vec![
            "log",
            "--pretty=format:commit %T%n    a%n    b%n    c%n    d%n    %H %s",
        ],
        vec![
            "log",
            "--pretty=tformat:commit %T%n    a%n    b%n    c%n    d%n    %H %s",
        ],
        vec!["-c", "format.pretty=format:commit %T%n%w(0,4,4)%b%n%H %s", "log"],
        vec!["-c", "color.ui=false", "log"],
        vec!["log", "--oneline"],
        vec!["log", "-z"],
    ] {
        assert_raw_identical(&repo, state.path(), &args, &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn format_pretty_from_the_git_configuration_keeps_the_log_raw() {
    let repo = long_history();
    git(
        repo.path(),
        &[
            "config",
            "format.pretty",
            "format:commit %T%n    l1%n    l2%n    l3%n    l4%n    %H %s",
        ],
    );
    let state = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for args in [
        vec!["log"],
        vec!["log", "-n", "5"],
        vec!["--no-pager", "log"],
    ] {
        assert_raw_identical(&repo, state.path(), &args, &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn any_log_configuration_keeps_the_log_raw() {
    let repo = long_history();
    git(repo.path(), &["config", "log.date", "iso"]);
    let state = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    assert_raw_identical(&repo, state.path(), &["log"], &mut failures);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_default_format_without_configuration_is_still_shortened() {
    let repo = long_history();
    let state = tempfile::tempdir().unwrap();
    let direct = git(repo.path(), &["log"]);
    let out = lm_resizer(repo.path(), state.path(), &["exec", "--", "git", "log"]);
    assert!(out.status.success());
    assert!(
        out.stdout.len() < direct.len(),
        "le format par défaut n'est plus raccourci ({} contre {} octets)",
        out.stdout.len(),
        direct.len()
    );
    let view = String::from_utf8(out.stdout).unwrap();
    let hashes = String::from_utf8(git(repo.path(), &["log", "--format=%H"])).unwrap();
    for hash in hashes.lines() {
        assert!(view.contains(hash), "hash {hash} absent de la vue");
    }
}

/// Texte déjà produit (`tool-output`, `pipe`) : la commande décrite ne dit pas le format. Un format
/// qui imite un en-tête sans la disposition par défaut (`Author:`, `Date:`) reste brut.
#[test]
fn already_captured_text_in_an_imitation_format_is_never_shortened() {
    let repo = long_history();
    let state = tempfile::tempdir().unwrap();
    let hashes = String::from_utf8(git(repo.path(), &["log", "--format=%H"])).unwrap();
    for format in [
        "--format=commit %T%n%w(0,4,4)%b%n%H %s",
        "--format=commit %T%n    ligne 1%n    ligne 2%n    ligne 3%n    ligne 4%n    %H %s",
        "--format=commit deadbeef%n    ligne 1%n    ligne 2%n    ligne 3%n    ligne 4%n    %H %s",
    ] {
        let raw = git(repo.path(), &["log", format]);
        let input = repo.path().join("capture.txt");
        std::fs::write(&input, &raw).unwrap();
        let input = input.to_str().unwrap();
        let views = [
            lm_resizer(
                repo.path(),
                state.path(),
                &["tool-output", "--command", "git log", "--input", input],
            )
            .stdout,
            {
                use std::io::Write;
                let mut child = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
                    .current_dir(repo.path())
                    .env("LM_RESIZER_STATE_DIR", state.path())
                    .env("LM_RESIZER_TRACKING", "0")
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .env("GIT_CONFIG_GLOBAL", "/dev/null")
                    .args(["pipe", "--filter", "git-log"])
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .spawn()
                    .unwrap();
                child.stdin.take().unwrap().write_all(&raw).unwrap();
                child.wait_with_output().unwrap().stdout
            },
        ];
        for (route, view) in ["tool-output", "pipe"].iter().zip(views) {
            let view = String::from_utf8(view).unwrap();
            for hash in hashes.lines() {
                assert!(view.contains(hash), "{route} {format}: hash {hash} absent");
            }
        }
    }
}

/// Dépôt de 23 commits dont un à message vide : 23 hashes, 22 sujets non vides.
fn trap_history() -> tempfile::TempDir {
    let repo = repository(false);
    add_long_commits(&repo, 16);
    repo
}

/// Chaque vrai hash de commit et chaque sujet non vide figurent dans `view`.
fn assert_all_identities(label: &str, repo: &tempfile::TempDir, view: &[u8]) {
    let view = String::from_utf8_lossy(view);
    let expected = String::from_utf8(git(repo.path(), &["log", "--format=%H%x09%s"])).unwrap();
    let (mut hashes, mut subjects) = (0, 0);
    for row in expected.lines() {
        let (hash, subject) = row.split_once('\t').unwrap();
        hashes += 1;
        // `--oneline` n'affiche que sept caractères.
        assert!(view.contains(&hash[..7]), "{label}: hash {hash} absent");
        if !subject.is_empty() {
            subjects += 1;
            assert!(view.contains(subject), "{label}: sujet {subject:?} absent");
        }
    }
    assert_eq!((hashes, subjects), (23, 22), "{label}: dépôt piège");
}

fn pipe_stdin(repo: &Path, state: &Path, args: &[&str], input: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .current_dir(repo)
        .env("LM_RESIZER_STATE_DIR", state)
        .env("LM_RESIZER_TRACKING", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap().stdout
}

/// `pipe` et `tool-output` n'ont pas de ligne de commande fiable : aucune compression de
/// `git log` par reconnaissance du contenu, que le format imite le format par défaut ou le soit.
#[test]
fn captured_git_log_text_is_returned_raw_whatever_it_looks_like() {
    let repo = trap_history();
    let state = tempfile::tempdir().unwrap();
    let captures = [
        // La revue de 222c5c4 : un format qui imite aussi Author: et Date:.
        git(
            repo.path(),
            &[
                "log",
                "--format=commit %T%nAuthor: %an <%ae>%nDate: %ad%n%n    a%n    b%n    c%n    d%n    %H %s",
            ],
        ),
        // Le vrai format par défaut.
        git(repo.path(), &["log"]),
        git(repo.path(), &["log", "--stat"]),
    ];
    for (n, raw) in captures.iter().enumerate() {
        let input = repo.path().join(format!("capture{n}.txt"));
        std::fs::write(&input, raw).unwrap();
        let input = input.to_str().unwrap();
        let views = [
            (
                "tool-output",
                lm_resizer(
                    repo.path(),
                    state.path(),
                    &["tool-output", "--command", "git log", "--input", input],
                )
                .stdout,
            ),
            (
                "pipe",
                pipe_stdin(
                    repo.path(),
                    state.path(),
                    &["pipe", "--filter", "git-log"],
                    raw,
                ),
            ),
        ];
        for (route, view) in views {
            let label = format!("capture {n} par {route}");
            assert_all_identities(&label, &repo, &view);
            assert_eq!(&view, raw, "{label}: la capture n'est pas rendue brute");
        }
    }
}

/// Une commande composée par un shell n'est pas un appel direct à `git log` : le résumé générique ne
/// doit pas supprimer le commit à message vide.
#[test]
fn composed_shell_commands_keep_every_commit() {
    let repo = trap_history();
    let state = tempfile::tempdir().unwrap();
    for (script, code) in [
        ("git log --oneline; exit 0", 0),
        ("git log --oneline; exit 7", 7),
        ("git log --oneline; exit 23", 23),
        ("git log --oneline | cat", 0),
        ("git log --oneline && true", 0),
        ("git log --oneline", 0),
        ("git log; exit 7", 7),
    ] {
        let out = lm_resizer(
            repo.path(),
            state.path(),
            &["exec", "--", "sh", "-c", script],
        );
        assert_eq!(out.status.code(), Some(code), "{script}");
        assert_all_identities(script, &repo, &out.stdout);
    }
}

/// Un sujet long est une identité du commit : la vue le garde en entier, donc la garde finale ne la
/// refuse pas et le format par défaut reste raccourci.
#[test]
fn long_subjects_do_not_disable_the_shortened_default_view() {
    let repo = repository(false);
    let body = (0..8)
        .map(|n| format!("ligne de corps numéro {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    let long_subject = format!("sujet très long {}", "mot ".repeat(40));
    for n in 0..6 {
        let subject = format!("{long_subject}{n}");
        commit_file(
            repo.path(),
            "a.txt",
            &format!("long {n}"),
            &[&subject, &body],
        );
    }
    let state = tempfile::tempdir().unwrap();
    let direct = git(repo.path(), &["log"]);
    let out = lm_resizer(repo.path(), state.path(), &["exec", "--", "git", "log"]);
    assert!(out.status.success());
    assert!(
        out.stdout.len() < direct.len(),
        "sujets longs : la vue n'est plus raccourcie ({} contre {} octets)",
        out.stdout.len(),
        direct.len()
    );
    let view = String::from_utf8(out.stdout).unwrap();
    for n in 0..6 {
        assert!(
            view.contains(&format!("{long_subject}{n}")),
            "sujet {n} coupé"
        );
    }
}

/// Revue de bf84f2d : quatre formes de `git log` derrière un shell composé, trois opérateurs, trois
/// codes. Un shell composé n'a ni producteur ni format établis : la sortie est le brut de Git, octet
/// pour octet (le seul ajout permis est l'en-tête `[FAIL] Command failed (exit code: N)`).
#[test]
fn composed_shell_log_forms_are_returned_raw_for_every_operator_and_exit_code() {
    let repo = trap_history();
    let state = tempfile::tempdir().unwrap();
    let forms = [
        "--oneline --abbrev=4",
        "--format=%h --abbrev=4",
        "--format=%s",
        "--graph --oneline --abbrev=4",
    ];
    let mut failures = Vec::new();
    for form in forms {
        let direct = git(
            repo.path(),
            &form.split(' ').fold(vec!["log"], |mut acc, word| {
                acc.push(word);
                acc
            }),
        );
        for code in [0, 7, 23] {
            for (operator, script) in [
                (";", format!("git log {form}; exit {code}")),
                ("|", format!("git log {form} | cat; exit {code}")),
                ("&&", format!("git log {form} && exit {code}")),
            ] {
                let out = lm_resizer(
                    repo.path(),
                    state.path(),
                    &["exec", "--", "sh", "-c", &script],
                );
                let label = format!("{form} {operator} exit {code}");
                if out.status.code() != Some(code) {
                    failures.push(format!("{label}: code {:?}", out.status.code()));
                    continue;
                }
                let text = String::from_utf8_lossy(&out.stdout).to_string();
                let view = text
                    .strip_prefix(&format!("[FAIL] Command failed (exit code: {code})\n"))
                    .unwrap_or(&text);
                if view.as_bytes() != direct.as_slice() {
                    failures.push(format!(
                        "{label}: la vue n'est pas le brut ({} octets contre {})",
                        view.len(),
                        direct.len()
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Une ligne de shell décrite à `tool-output` n'établit pas non plus le producteur : brut.
#[test]
fn a_described_composed_shell_line_is_returned_raw_by_tool_output() {
    let repo = trap_history();
    let state = tempfile::tempdir().unwrap();
    for form in [
        "--oneline --abbrev=4",
        "--format=%h --abbrev=4",
        "--format=%s",
        "--graph --oneline --abbrev=4",
    ] {
        let words: Vec<&str> = std::iter::once("log").chain(form.split(' ')).collect();
        let raw = git(repo.path(), &words);
        let input = repo.path().join("capture.txt");
        std::fs::write(&input, &raw).unwrap();
        let command = format!("sh -c 'git log {form}; exit 0'");
        let out = lm_resizer(
            repo.path(),
            state.path(),
            &[
                "tool-output",
                "--command",
                &command,
                "--input",
                input.to_str().unwrap(),
            ],
        );
        assert_eq!(out.stdout, raw, "{command}");
    }
}

const HARD_FORMS: [&str; 4] = [
    "--oneline --abbrev=4",
    "--format=%h --abbrev=4",
    "--format=%s",
    "--graph --oneline --abbrev=4",
];

fn direct_log(repo: &tempfile::TempDir, form: &str) -> Vec<u8> {
    let words: Vec<&str> = std::iter::once("log").chain(form.split(' ')).collect();
    git(repo.path(), &words)
}

/// `exec -- <args>` doit rendre le brut de Git, avec le code attendu ; le seul ajout toléré est
/// l'en-tête `[FAIL] Command failed (exit code: N)`.
fn exec_gives_raw(
    repo: &tempfile::TempDir,
    state: &Path,
    args: &[&str],
    code: i32,
    direct: &[u8],
    label: &str,
    failures: &mut Vec<String>,
) {
    let mut wrapped = vec!["exec", "--"];
    wrapped.extend(args);
    let out = lm_resizer(repo.path(), state, &wrapped);
    output_gives_raw(&out, code, direct, label, failures);
}

fn output_gives_raw(
    out: &Output,
    code: i32,
    direct: &[u8],
    label: &str,
    failures: &mut Vec<String>,
) {
    if out.status.code() != Some(code) {
        failures.push(format!(
            "{label}: code {:?} au lieu de {code}",
            out.status.code()
        ));
        return;
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let view = text
        .strip_prefix(&format!("[FAIL] Command failed (exit code: {code})\n"))
        .unwrap_or(&text);
    if view.as_bytes() != direct {
        failures.push(format!(
            "{label}: la vue n'est pas le brut ({} octets contre {})",
            view.len(),
            direct.len()
        ));
    }
}

/// Revue de 595c01c : un wrapper devant le shell réactivait le résumé générique. La règle ne
/// reconnaît plus les commandes une par une : tout `argv` qui contient `git` et `log` sort brut.
#[test]
fn wrappers_in_front_of_a_shell_running_git_log_are_returned_raw() {
    let repo = trap_history();
    let state = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    let sh = available_program(&["sh"]);
    let wrappers = [
        (available_program(&["env"]), vec![]),
        (available_program(&["timeout", "gtimeout"]), vec!["20"]),
        (available_program(&["nice"]), vec![]),
        (available_program(&["stdbuf", "gstdbuf"]), vec!["-oL"]),
    ];
    let bash = available_program(&["bash"]);
    let xargs = available_program(&["xargs"]);
    // Une entrée réelle force une invocation sur GNU ET BSD (entrée vide : GNU lance,
    // macOS ne lance rien). Le mot devient $0 du shell, sans modifier la commande Git.
    // man xargs, -r et EXIT STATUS :
    // https://github.com/apple-oss-distributions/shell_cmds/blob/main/xargs/xargs.1
    // https://www.gnu.org/software/findutils/manual/html_node/find_html/Invoking-xargs.html
    // GNU renvoie 123 pour un enfant sortant en 1..=125 ; macOS/BSD renvoie 1.
    // Mesurer le binaire réel couvre aussi GNU installé sur macOS. Linux garde l'exigence 123.
    let input = state.path().join("xargs-input");
    std::fs::write(&input, b"history-test\n").unwrap();
    let xargs_failure = xargs.zip(sh).map(|(xargs, sh)| {
        let out = Command::new(xargs)
            .args([sh, "-c", "exit 7"])
            .stdin(test_input(Some(&input)))
            .output()
            .unwrap();
        let code = out.status.code().expect("xargs terminé par un signal");
        if cfg!(target_os = "linux") {
            assert_eq!(code, 123, "xargs Linux doit conserver le contrat GNU");
        } else {
            assert!(matches!(code, 1 | 123), "code xargs inattendu : {code}");
        }
        code
    });
    for form in HARD_FORMS {
        let direct = direct_log(&repo, form);
        for code in [0, 7, 23] {
            let script = format!("git log {form}; exit {code}");
            let mut cases = Vec::new();
            if let Some(sh) = sh {
                cases.push((sh, vec![sh, "-c", &script]));
                for (program, options) in &wrappers {
                    if let Some(program) = program {
                        let mut args = vec![*program];
                        args.extend(options);
                        args.extend([sh, "-c", &script]);
                        cases.push((*program, args));
                    }
                }
            }
            if let Some(bash) = bash {
                cases.push(("bash -lc", vec![bash, "-lc", &script]));
            }
            for (wrapper, args) in cases {
                let label = format!("{wrapper} {form} exit {code}");
                exec_gives_raw(
                    &repo,
                    state.path(),
                    &args,
                    code,
                    &direct,
                    &label,
                    &mut failures,
                );
            }
            if let (Some(xargs), Some(sh), Some(failure)) = (xargs, sh, xargs_failure) {
                let expected = if code == 0 { 0 } else { failure };
                let args = [sh, "-c", &script];
                let baseline = Command::new(xargs)
                    .args(args)
                    .current_dir(repo.path())
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .env("GIT_CONFIG_GLOBAL", "/dev/null")
                    .stdin(test_input(Some(&input)))
                    .output()
                    .unwrap();
                assert_eq!(baseline.status.code(), Some(expected), "xargs direct");
                assert_eq!(baseline.stdout, direct, "xargs doit vraiment lancer Git");
                let out = lm_resizer_with_input(
                    repo.path(),
                    state.path(),
                    &["exec", "--", xargs, sh, "-c", &script],
                    Some(&input),
                );
                output_gives_raw(
                    &out,
                    expected,
                    &direct,
                    &format!("xargs {form} exit {code}"),
                    &mut failures,
                );
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Un programme quelconque qui lance `git log` : `argv` contient `git` et `log`.
#[test]
fn programs_that_spawn_git_log_are_returned_raw() {
    let repo = trap_history();
    let state = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for form in HARD_FORMS {
        let direct = direct_log(&repo, form);
        let awk = format!("BEGIN {{ system(\"git log {form}\") }}");
        let words: Vec<String> = form.split(' ').map(|w| format!("\"{w}\"")).collect();
        let python = format!(
            "import subprocess; subprocess.run([\"git\", \"log\", {}])",
            words.join(", ")
        );
        exec_gives_raw(
            &repo,
            state.path(),
            &["awk", &awk],
            0,
            &direct,
            &format!("awk {form}"),
            &mut failures,
        );
        exec_gives_raw(
            &repo,
            state.path(),
            &["python3", "-c", &python],
            0,
            &direct,
            &format!("python3 {form}"),
            &mut failures,
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Dernier rempart, fondé sur le contenu : un script lancé directement ne montre ni `git` ni `log`
/// dans son `argv`, mais ses lignes `<hash> …` (4 à 40 chiffres hexadécimaux, graphe compris) ne
/// doivent pas être supprimées par le résumé.
#[test]
fn a_script_run_directly_never_loses_a_hash_line() {
    use std::os::unix::fs::PermissionsExt;
    let repo = trap_history();
    let state = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for form in [
        "--oneline --abbrev=4",
        "--format=%h --abbrev=4",
        "--graph --oneline --abbrev=4",
    ] {
        let direct = direct_log(&repo, form);
        for code in [0, 7, 23] {
            let script = repo.path().join("show-history");
            std::fs::write(&script, format!("#!/bin/sh\ngit log {form}\nexit {code}\n")).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            let path = script.to_str().unwrap().to_string();
            exec_gives_raw(
                &repo,
                state.path(),
                &[&path],
                code,
                &direct,
                &format!("script {form} exit {code}"),
                &mut failures,
            );
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Revue du 9 octobre (tête 4645df3) : les 23 commits du dépôt piège ressortent tous, octet pour
/// octet, quand `git log` n'est pas un appel direct simple. Script lancé par son chemin, ou derrière
/// `env` / `timeout` (formats `%s`, `%s %H`, hash indenté, hash collé à un NUL, hash préfixé),
/// commande assemblée par variables, codes 0/7/23. Le producteur n'est pas reconnu : brut.
#[test]
fn git_log_behind_a_script_or_an_assembled_command_comes_out_whole_and_raw() {
    use std::os::unix::fs::PermissionsExt;
    let repo = trap_history();
    let state = tempfile::tempdir().unwrap();
    // Le dépôt piège a bien 23 commits, dont un à message vide.
    let identities = String::from_utf8(git(repo.path(), &["log", "--format=%H%x09%s"])).unwrap();
    let subjects = identities
        .lines()
        .filter(|row| !row.ends_with('\t'))
        .count();
    assert_eq!((identities.lines().count(), subjects), (23, 22));
    let mut failures = Vec::new();
    let mut wrappers = vec![("script", vec![])];
    if let Some(env) = available_program(&["env"]) {
        wrappers.push((env, vec![env]));
    }
    if let Some(timeout) = available_program(&["timeout", "gtimeout"]) {
        wrappers.push((timeout, vec![timeout, "20"]));
    }
    let sh = available_program(&["sh"]);
    for format in ["%s", "%s %H", "    %H %s", "%H%x00%s", "id:%H %s"] {
        let direct = git(repo.path(), &["log", &format!("--format={format}")]);
        for code in [0, 7, 23] {
            let script = repo.path().join("show-history");
            std::fs::write(
                &script,
                format!("#!/bin/sh\ngit log --format='{format}'\nexit {code}\n"),
            )
            .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            let path = script.to_str().unwrap().to_string();
            for (name, prefix) in &wrappers {
                let mut args = prefix.clone();
                args.push(&path);
                let label = format!("{name} {format:?} exit {code}");
                exec_gives_raw(
                    &repo,
                    state.path(),
                    &args,
                    code,
                    &direct,
                    &label,
                    &mut failures,
                );
            }
        }
    }
    let Some(sh) = sh else {
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        return;
    };
    for format in ["%s", "%s %H"] {
        let direct = git(repo.path(), &["log", &format!("--format={format}")]);
        for code in [0, 7, 23] {
            let line = format!("g=git; l=log; \"$g\" \"$l\" '--format={format}'; exit {code}");
            for (name, prefix) in &wrappers {
                let mut args = prefix.clone();
                args.extend([sh, "-c", &line]);
                let label = format!("variables {name} {format:?} exit {code}");
                exec_gives_raw(
                    &repo,
                    state.path(),
                    &args,
                    code,
                    &direct,
                    &label,
                    &mut failures,
                );
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Un lanceur de recette (`make`, `npm run`, `npm test`) exécute une ligne de shell choisie par
/// l'utilisateur, `git log --format=%s` compris : brut, y compris la ligne vide du commit sans message.
#[test]
fn git_log_inside_a_make_recipe_or_an_npm_script_comes_out_raw() {
    let repo = trap_history();
    let state = tempfile::tempdir().unwrap();
    let direct = git(repo.path(), &["log", "--format=%s"]);
    let mut failures = Vec::new();
    for code in [0, 7] {
        let line = format!("git log --format=%s; exit {code}");
        std::fs::write(
            repo.path().join("Makefile"),
            format!("hist:\n\t@{line}\nbuild:\n\t@{line}\n"),
        )
        .unwrap();
        let make_code = if code == 0 { 0 } else { 2 };
        for target in ["hist", "build"] {
            let label = format!("make {target} exit {code}");
            exec_gives_raw_within(
                &repo,
                state.path(),
                &["make", "-s", target],
                make_code,
                &direct,
                &label,
                &mut failures,
            );
        }
        if Command::new("npm").arg("--version").output().is_ok() {
            let scripts = serde_json::json!({
                "name": "piege",
                "version": "1.0.0",
                "scripts": {"hist": line, "test": line}
            });
            std::fs::write(repo.path().join("package.json"), scripts.to_string()).unwrap();
            for args in [vec!["npm", "run", "-s", "hist"], vec!["npm", "test", "-s"]] {
                let label = format!("{args:?} exit {code}");
                exec_gives_raw_within(
                    &repo,
                    state.path(),
                    &args,
                    code,
                    &direct,
                    &label,
                    &mut failures,
                );
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Comme [`exec_gives_raw`], quand le lanceur ajoute ses propres lignes (`make: *** … Error 7`) : la
/// sortie de Git doit y figurer d'un seul tenant, octet pour octet.
fn exec_gives_raw_within(
    repo: &tempfile::TempDir,
    state: &Path,
    args: &[&str],
    code: i32,
    direct: &[u8],
    label: &str,
    failures: &mut Vec<String>,
) {
    let mut wrapped = vec!["exec", "--"];
    wrapped.extend(args);
    let out = lm_resizer(repo.path(), state, &wrapped);
    if out.status.code() != Some(code) {
        failures.push(format!(
            "{label}: code {:?} au lieu de {code}",
            out.status.code()
        ));
    } else if !out
        .stdout
        .windows(direct.len())
        .any(|window| window == direct)
    {
        failures.push(format!(
            "{label}: la sortie de git n'y est pas entière ({} octets)",
            out.stdout.len()
        ));
    }
}

/// Liste blanche fermée : seul `git [-C dossier] log` avec `--decorate`, `--all`, `-n N`, `-N`, une
/// révision, une plage ou `-- chemins` garde la vue compacte, et chaque commit y garde son hash et son
/// sujet. Toute autre option, un format, `--stat`, `-p`, une option globale autre que `-C` : brut,
/// octet pour octet.
#[test]
fn the_compact_git_log_view_is_limited_to_a_closed_whitelist() {
    let repo = long_history();
    let state = tempfile::tempdir().unwrap();
    let path = repo.path().display().to_string();
    let compact: Vec<Vec<&str>> = vec![
        vec!["log"],
        vec!["log", "-n", "6"],
        vec!["log", "-6"],
        vec!["log", "--decorate"],
        vec!["log", "--all"],
        vec!["log", "main"],
        vec!["log", "HEAD~8..HEAD"],
        vec!["log", "--", "a.txt"],
        vec!["-C", &path, "log", "-n", "8"],
    ];
    for args in &compact {
        let direct = git(repo.path(), args);
        let mut wrapped = vec!["exec", "--", "git"];
        wrapped.extend(args);
        let out = lm_resizer(repo.path(), state.path(), &wrapped);
        assert!(out.status.success(), "{args:?}");
        assert!(
            out.stdout.len() < direct.len(),
            "{args:?}: la vue compacte n'est plus appliquée ({} contre {} octets)",
            out.stdout.len(),
            direct.len()
        );
        // Les commits que Git affiche pour ces arguments, chacun avec son hash et son sujet.
        let mut listed: Vec<&str> = args.to_vec();
        let at = listed.iter().position(|a| *a == "log").unwrap() + 1;
        listed.insert(at, "--format=%H%x09%s");
        let expected = String::from_utf8(git(repo.path(), &listed)).unwrap();
        let view = String::from_utf8_lossy(&out.stdout);
        for row in expected.lines() {
            let (hash, subject) = row.split_once('\t').unwrap();
            assert!(view.contains(hash), "{args:?}: hash {hash} absent");
            assert!(view.contains(subject), "{args:?}: sujet {subject:?} absent");
        }
    }
    let raw_forms: Vec<Vec<&str>> = vec![
        vec!["--no-pager", "log"],
        vec!["-c", "color.ui=false", "log"],
        vec!["log", "--stat"],
        vec!["log", "-p", "-n", "3"],
        vec!["log", "--author=Zoé"],
        vec!["log", "--date=short"],
        vec!["log", "--abbrev-commit"],
        vec!["log", "--no-merges"],
        vec!["log", "--pretty=fuller"],
        vec!["log", "--format=%H"],
        vec!["log", "--oneline"],
        vec!["log", "--graph"],
        vec!["log", "-z"],
    ];
    let mut failures = Vec::new();
    for args in &raw_forms {
        let direct = git(repo.path(), args);
        let mut wrapped = vec!["exec", "--", "git"];
        wrapped.extend(args);
        let out = lm_resizer(repo.path(), state.path(), &wrapped);
        if out.stdout != direct {
            failures.push(format!("{args:?}: la vue n'est pas le brut"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Projet Rust sans dépendance dont l'unique test, réussi, lance le vrai Git (`HISTORY_REPO`,
/// `HISTORY_FORMAT`) et imprime sa sortie. `[workspace]` l'isole du dépôt parent.
fn relay_harness() -> tempfile::TempDir {
    let harness = tempfile::tempdir().unwrap();
    std::fs::write(
        harness.path().join("Cargo.toml"),
        "[package]\nname = \"relais\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
    )
    .unwrap();
    std::fs::create_dir(harness.path().join("src")).unwrap();
    std::fs::write(
        harness.path().join("src/lib.rs"),
        r#"#[test]
fn relay_history() {
    let format = std::env::var("HISTORY_FORMAT").unwrap();
    let repo = std::env::var("HISTORY_REPO").unwrap();
    let out = std::process::Command::new("git")
        .args(["-C", &repo, "log", &format])
        .output()
        .unwrap();
    assert!(out.status.success());
    print!("{}", String::from_utf8(out.stdout).unwrap());
}
"#,
    )
    .unwrap();
    harness
}

/// `exec --json -- <args>` avec l'environnement du harnais : (filtre, vue).
fn exec_relay(
    repo: &tempfile::TempDir,
    harness: &Path,
    state: &Path,
    format: &str,
    args: &[&str],
) -> (String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .current_dir(repo.path())
        .env("LM_RESIZER_STATE_DIR", state)
        .env("LM_RESIZER_STORE", state.join("ccr.sqlite"))
        .env("LM_RESIZER_TRACKING", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("HISTORY_REPO", repo.path())
        .env("HISTORY_FORMAT", format)
        .env("CARGO_TARGET_DIR", harness.join("target"))
        .env("RUSTC_WRAPPER", "")
        .env("CARGO_NET_OFFLINE", "true")
        .env_remove("RUST_TEST_NOCAPTURE")
        .args(["exec", "--json", "--"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    (
        report["filter"].as_str().unwrap().to_string(),
        report["output"].as_str().unwrap().to_string(),
    )
}

/// Régression de sortie de test : un vrai `cargo test` dont le test
/// réussi imprime `git log` gardait le seul bilan (`1 passed, 0 failed`), 23 commits perdus. Quand
/// l'argv demande d'afficher la sortie des tests (`--nocapture`, `--show-output`, aussi derrière
/// `sh -c`), la sortie est brute : chaque `git log` du dépôt piège y figure d'un seul tenant.
#[test]
fn a_real_cargo_test_that_prints_git_log_comes_out_whole_when_output_is_requested() {
    let repo = trap_history();
    let harness = relay_harness();
    let state = tempfile::tempdir().unwrap();
    let manifest = harness.path().join("Cargo.toml");
    let manifest = manifest.to_str().unwrap();
    let mut failures = Vec::new();
    for format in [
        "--format=%s",
        "--format=%s %H",
        "--format=    %H %s",
        "--format=%H%x00%s",
    ] {
        let direct = String::from_utf8(git(repo.path(), &["log", format])).unwrap();
        let line = format!("cargo test --quiet --manifest-path {manifest} -- --nocapture");
        let forms: [(&str, Vec<&str>); 4] = [
            (
                "-- --nocapture",
                vec![
                    "cargo",
                    "test",
                    "--quiet",
                    "--manifest-path",
                    manifest,
                    "--",
                    "--nocapture",
                ],
            ),
            (
                "-- --show-output",
                vec![
                    "cargo",
                    "test",
                    "--quiet",
                    "--manifest-path",
                    manifest,
                    "--",
                    "--show-output",
                ],
            ),
            (
                "--release -- --nocapture",
                vec![
                    "cargo",
                    "test",
                    "--release",
                    "--quiet",
                    "--manifest-path",
                    manifest,
                    "--",
                    "--test-threads=1",
                    "--nocapture",
                ],
            ),
            ("sh -c", vec!["sh", "-c", &line]),
        ];
        for (name, args) in forms {
            let (filter, view) = exec_relay(&repo, harness.path(), state.path(), format, &args);
            if filter.contains("cargo-test") || !view.contains(&direct) {
                failures.push(format!(
                    "{name} {format:?}: filtre {filter}, git log absent ou incomplet ({} octets de vue)",
                    view.len()
                ));
            }
        }
    }
    // Témoin : sans demande d'affichage, le test réussi n'imprime rien de visible (`print!` est
    // capturé) ; le code 0 d'un lanceur de tests rend la sortie intacte.
    let (filter, _) = exec_relay(
        &repo,
        harness.path(),
        state.path(),
        "--format=%s",
        &["cargo", "test", "--quiet", "--manifest-path", manifest],
    );
    assert_eq!(filter, "lossless:test-output");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Transcriptions au format des lanceurs absents de cette machine (pytest, go, jest, vitest,
/// dotnet, rspec, minitest, maven, gradle, playwright), dont un test imprime `git log --format=%s`
/// du dépôt piège : quand l'argv déclaré demande la sortie des tests, ou que le lanceur n'a pas de
/// capture, `tool-output` et `exec` la rendent brute.
#[test]
fn test_runners_asked_to_show_test_output_return_it_raw() {
    use std::os::unix::fs::PermissionsExt;
    let repo = trap_history();
    let state = tempfile::tempdir().unwrap();
    let log = String::from_utf8(git(repo.path(), &["log", "--format=%s"])).unwrap();
    let indented: String = log.lines().map(|l| format!("    {l}\n")).collect();
    let pytest = format!(
        "============================= test session starts ==============================\n\
         platform linux -- Python 3.12.3, pytest-8.3.3, pluggy-1.5.0\n\
         rootdir: /tmp/relais\ncollected 1 item\n\n\
         test_relais.py {log}.\n\n\
         ============================== 1 passed in 0.01s ===============================\n"
    );
    // `go test -json` : un événement par ligne de sortie.
    let mut go = String::new();
    let event = |action: &str, test: Option<&str>, output: Option<&str>| {
        let mut value = serde_json::json!({
            "Time": "2026-10-09T10:00:00Z",
            "Action": action,
            "Package": "example.com/relais",
        });
        if let Some(test) = test {
            value["Test"] = test.into();
        }
        if let Some(output) = output {
            value["Output"] = output.into();
        }
        value.to_string() + "\n"
    };
    go.push_str(&event("start", None, None));
    go.push_str(&event("run", Some("TestRelais"), None));
    go.push_str(&event(
        "output",
        Some("TestRelais"),
        Some("=== RUN   TestRelais\n"),
    ));
    for line in log.lines() {
        go.push_str(&event(
            "output",
            Some("TestRelais"),
            Some(&format!("{line}\n")),
        ));
    }
    go.push_str(&event(
        "output",
        Some("TestRelais"),
        Some("--- PASS: TestRelais (0.00s)\n"),
    ));
    go.push_str(&event("pass", Some("TestRelais"), None));
    go.push_str(&event("output", None, Some("PASS\n")));
    go.push_str(&event(
        "output",
        None,
        Some("ok  \texample.com/relais\t0.003s\n"),
    ));
    go.push_str(&event("pass", None, None));
    let go_verbose = format!(
        "=== RUN   TestRelais\n{log}--- PASS: TestRelais (0.00s)\nPASS\nok  \texample.com/relais\t0.003s\n"
    );
    // Un test réussi imprime l'historique, un autre échoue : la vue d'échec ne garde que l'échec.
    let jest = format!(
        "  console.log\n{indented}\n      at Object.log (relais.test.js:5:11)\n\n\
         FAIL ./relais.test.js\n  ✓ relais (5 ms)\n  ✕ autre (2 ms)\n\n  ● autre\n\n\
         \x20   expect(received).toBe(expected) // Object.is equality\n\n\
         \x20   Expected: 2\n    Received: 1\n\n      at Object.toBe (relais.test.js:9:13)\n\n\
         Test Suites: 1 failed, 1 total\nTests:       1 failed, 1 passed, 2 total\n\
         Snapshots:   0 total\nTime:        0.5 s\nRan all test suites.\n"
    );
    let vitest = format!(
        "stdout | relais.test.js > relais\n{log}\n ❯ relais.test.js (2 tests | 1 failed) 5ms\n\
         \x20  ✓ relais\n   × autre\n\n\
         ⎯⎯⎯⎯⎯⎯⎯ Failed Tests 1 ⎯⎯⎯⎯⎯⎯⎯\n\n FAIL  relais.test.js > autre\n\
         AssertionError: expected 1 to be 2 // Object.is equality\n\n\
         \x20Test Files  1 failed (1)\n      Tests  1 failed | 1 passed (2)\n\
         \x20  Start at  10:00:00\n   Duration  412ms\n"
    );
    let dotnet = format!(
        "  Determining projects to restore...\n  All projects are up-to-date for restore.\n\
         \x20 Relais -> /tmp/relais/bin/Debug/net8.0/Relais.dll\n\
         Test run for /tmp/relais/bin/Debug/net8.0/Relais.dll (.NETCoreApp,Version=v8.0)\n\
         \x20 Passed Relais.Test [1 ms]\n  Standard Output Messages:\n{indented}\n\
         Test Run Successful.\nTotal tests: 1\n     Passed: 1\n Total time: 0.5123 Seconds\n"
    );
    let rspec = format!(
        "{log}.\n\nFinished in 0.00123 seconds (files took 0.12175 seconds to load)\n1 example, 0 failures\n\n"
    );
    let minitest = format!(
        "Run options: --seed 1234\n\n# Running:\n\n{log}.\n\n\
         Finished in 0.000654s, 1529.0520 runs/s, 1529.0520 assertions/s.\n\n\
         1 runs, 1 assertions, 0 failures, 0 errors, 0 skips\n"
    );
    let maven = format!(
        "[INFO] -------------------------------------------------------\n[INFO]  T E S T S\n\
         [INFO] -------------------------------------------------------\n[INFO] Running RelaisTest\n\
         {log}[INFO] Tests run: 1, Failures: 0, Errors: 0, Skipped: 0, Time elapsed: 0.05 s -- in RelaisTest\n\
         [INFO] \n[INFO] Results:\n[INFO] \n[INFO] Tests run: 1, Failures: 0, Errors: 0, Skipped: 0\n\
         [INFO] \n[INFO] BUILD SUCCESS\n"
    );
    let playwright = format!(
        "Running 1 test using 1 worker\n{log}  ✓  1 relais.spec.ts:3:5 › relais (12ms)\n\n  1 passed (1.2s)\n"
    );
    let cases: Vec<(&str, &str)> = vec![
        ("pytest -s", &pytest),
        ("pytest -vs test_relais.py", &pytest),
        ("python -m pytest --capture=no", &pytest),
        ("uv run pytest -rP", &pytest),
        ("go test -v ./...", &go_verbose),
        ("go test -json ./...", &go),
        ("go test ./... -json", &go),
        ("jest --silent=false", &jest),
        ("npx jest --silent=false", &jest),
        ("yarn jest --no-silent", &jest),
        ("vitest run --disableConsoleIntercept", &vitest),
        ("npx vitest run --printConsoleTrace", &vitest),
        ("yarn vitest run --disableConsoleIntercept", &vitest),
        ("dotnet test -v d", &dotnet),
        ("dotnet test --logger console;verbosity=detailed", &dotnet),
        ("rspec", &rspec),
        ("bundle exec rspec spec", &rspec),
        ("ruby relais_test.rb", &minitest),
        ("rake test", &minitest),
        ("mvn test", &maven),
        ("mvn -q clean install", &maven),
        ("gradle test --info", &maven),
        ("playwright test", &playwright),
        ("npx playwright test", &playwright),
    ];
    let mut failures = Vec::new();
    for (command, transcript) in &cases {
        // Sortie déjà capturée.
        let view = pipe_stdin(
            repo.path(),
            state.path(),
            &["tool-output", "--command", command],
            transcript.as_bytes(),
        );
        if view != transcript.as_bytes() {
            failures.push(format!("tool-output {command:?}: la vue n'est pas le brut"));
        }
        // `exec` d'un programme du même nom qui rejoue la transcription.
        let bin = tempfile::tempdir().unwrap();
        let words: Vec<&str> = command.split(' ').collect();
        let fixture = bin.path().join("transcription");
        std::fs::write(&fixture, transcript).unwrap();
        let program = bin.path().join(words[0]);
        std::fs::write(
            &program,
            format!("#!/bin/sh\ncat '{}'\n", fixture.display()),
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut args = vec!["exec", "--"];
        args.push(program.to_str().unwrap());
        args.extend(&words[1..]);
        let out = lm_resizer(repo.path(), state.path(), &args);
        if out.stdout != transcript.as_bytes() {
            failures.push(format!("exec {command:?}: la vue n'est pas le brut"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn contract_git_log_omissions_have_recovery_or_complete_output() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let mut raw = String::new();
    for digit in ['a', 'b', 'c'] {
        raw.push_str(&format!("commit {}\nAuthor: Demo\nDate:   Tue Dec 8 12:00:00 2026 +0000\n\n    Sujet de demonstration {digit}\n    Premiere ligne assez longue pour le contexte {digit}\n    Deuxieme ligne assez longue pour le contexte {digit}\n    Troisieme ligne assez longue pour le contexte {digit}\n    Decision de reprise de ce changement important {digit}\n\n", digit.to_string().repeat(40)));
    }
    let git = dir.path().join("git");
    std::fs::write(
        &git,
        format!("#!/bin/sh\nif [ \"$1\" = config ]; then exit 1; fi\ncat <<'FIN'\n{raw}FIN\n"),
    )
    .unwrap();
    std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap()
    );
    let state = dir.path().join("state");
    for json in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
        command
            .env("PATH", &path)
            .env("LM_RESIZER_STATE_DIR", &state)
            .args(["exec"]);
        if json {
            command.arg("--json");
        }
        let out = command
            .args(["--", "git", "log", "-n", "3"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let view = if json {
            serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()["output"]
                .as_str()
                .unwrap()
                .to_string()
        } else {
            String::from_utf8(out.stdout).unwrap()
        };
        if view != raw {
            let id = view
                .split("[tee:")
                .nth(1)
                .and_then(|s| s.split(']').next())
                .expect("recovery required for any omitted message or trailer");
            let recovered = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
                .env("LM_RESIZER_STATE_DIR", &state)
                .args(["tee", "read", id])
                .output()
                .unwrap();
            assert!(recovered.status.success());
            assert_eq!(recovered.stdout, raw.as_bytes());
            let selected = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
                .env("LM_RESIZER_STATE_DIR", &state)
                .args(["tee", "read", id, "--pattern", "Decision de reprise"])
                .output()
                .unwrap();
            assert!(selected.status.success());
            assert_eq!(
                String::from_utf8(selected.stdout).unwrap().lines().count(),
                3
            );
        }
    }
}

#[test]
fn contract_git_trailers_alone_are_recoverable() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let mut raw = String::new();
    for i in 1..=3 {
        raw.push_str(&format!(
            "commit {i:040x}\nAuthor: Demo\nDate:   Tue Dec 8 12:00:00 2026 +0000\n\n    Sujet {i}\n    Une ligne du corps\n    Co-Authored-By: Exemple de contribution collective numero {i}\n    Signed-off-by: Exemple de validation detaillee numero {i}\n\n"
        ));
    }
    let git = dir.path().join("git");
    std::fs::write(
        &git,
        format!("#!/bin/sh\nif [ \"$1\" = config ]; then exit 1; fi\ncat <<'FIN'\n{raw}FIN\n"),
    )
    .unwrap();
    std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap()
    );
    let state = dir.path().join("state");
    for disabled in [false, true] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
        cmd.env("PATH", &path)
            .env("LM_RESIZER_STATE_DIR", &state)
            .args(["exec", "--", "git", "log"]);
        if disabled {
            cmd.env("LM_RESIZER_TEE", "0");
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success());
        let view = String::from_utf8(out.stdout).unwrap();
        assert!(!view.contains("message lines omitted"));
        if disabled {
            assert_eq!(view, raw);
        } else if view != raw {
            let id = view
                .split("[tee:")
                .nth(1)
                .and_then(|s| s.split(']').next())
                .expect("removed trailers require recovery");
            let recovered = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
                .env("LM_RESIZER_STATE_DIR", &state)
                .args(["tee", "read", id])
                .output()
                .unwrap();
            assert!(recovered.status.success());
            assert_eq!(recovered.stdout, raw.as_bytes());
        }
    }
}
