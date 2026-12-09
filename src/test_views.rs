//! Reconnaissance des lanceurs : leur sortie libre reste brute, succès comme échec.
/// Nom d'un programme : dernier composant du chemin, en minuscules, sans suffixe d'exécutable
/// Windows (`.exe`, `.cmd`, `.bat`, `.com`, `.ps1`). `py.test` et `python3.12` restent entiers.
pub fn program_name(arg: &str) -> String {
    let name = arg
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(arg)
        .to_ascii_lowercase();
    for suffix in [".exe", ".cmd", ".bat", ".com", ".ps1"] {
        if let Some(stem) = name.strip_suffix(suffix) {
            return stem.to_string();
        }
    }
    name
}

/// `python`, `python3`, `python3.12`, `pythonw`, `pypy3` et le lanceur Windows `py`.
fn is_python(name: &str) -> bool {
    name == "py"
        || name
            .strip_prefix("python")
            .or_else(|| name.strip_prefix("pypy"))
            .is_some_and(|rest| rest == "w" || rest.chars().all(|c| c.is_ascii_digit() || c == '.'))
}

/// Famille d'un lanceur de tests reconnu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `cargo test`, `cargo t`.
    Cargo,
    /// `cargo nextest`.
    Nextest,
    /// `pytest`, `py.test`, `python -m pytest`.
    Pytest,
    /// `go test`.
    Go,
    /// `jest`, `vitest`.
    Js,
    /// `dotnet test`.
    Dotnet,
    /// `mvn` avec une phase de tests.
    Maven,
    /// `gradle` avec une tâche `test…`, `check` ou `build`.
    Gradle,
    /// `rspec`, minitest (`ruby …_test.rb`, `rake test`, `rails test`).
    Ruby,
    /// `playwright test`.
    Playwright,
    /// Lanceurs sans vue dédiée : `python -m unittest|nose2`, `tox`, `nox`, `mocha`, `ava`,
    /// `ctest`, `phpunit`, `pest`, `paratest`, `php artisan test`, `deno|bun|swift|mix|zig test`.
    Other,
    /// Script de tests choisi par l'utilisateur : `npm|pnpm|yarn|bun test`, `run test…`,
    /// `make|just|task test…|check`.
    Script,
}

/// LA reconnaissance des lanceurs de tests. La porte « lanceur de tests = sortie brute »
/// d'`exec`, `tool-output`, `pipe` et du MCP, passent tous par elle : aucune autre fonction ne
/// reconnaît un lanceur de tests (règle validée le 9 octobre 2026). Lecture de l'`argv` seul :
/// - noms normalisés par [`program_name`] (`cargo.cmd`, `pytest.EXE`, `npx.cmd`) ;
/// - enveloppes `npx|bunx|pnpx`, `npm|pnpm|yarn|bun exec|dlx|x`, `pnpm|yarn|bun <jest|vitest>`,
///   `npm|pnpm|yarn|bun run <jest|vitest>`, `bundle exec`, `uv|poetry|pipenv|pdm|hatch|rye run`,
///   `python[X.Y] [options] -m <module>`, `py -3.12 -m`, avec leurs options ;
/// - sous-commande lue après les options globales (`cargo +nightly --locked test`, `go -C d test`).
///
/// Une option d'enveloppe ou de gestionnaire de paquets que la lecture ne connaît pas rend `None` :
/// on ne sait pas quel programme tourne, aucune vue de tests ne s'applique (la sortie suit les
/// autres routes, brute pour un script).
pub fn runner(command: &[String]) -> Option<Kind> {
    let argv = after_wrappers(command)?;
    let program = program_name(argv.first()?);
    let args = &argv[1..];
    let has = |word: &str| args.iter().any(|arg| arg == word);
    // `test`, `test:unit`, `:app:testDebugUnitTest`, `check` : un segment qui parle de tests.
    let test_task = |task: &str| {
        task.to_ascii_lowercase()
            .split(':')
            .any(|part| part.contains("test") || part == "check")
    };
    let kind = match program.as_str() {
        "cargo" => {
            let skip = args.iter().take_while(|arg| arg.starts_with('+')).count();
            let rest = &args[skip..];
            match rest
                .get(operand(rest, CARGO_VALUE_OPTIONS, None)?)?
                .as_str()
            {
                "test" | "t" => Kind::Cargo,
                "nextest" => Kind::Nextest,
                _ => return None,
            }
        }
        "pytest" | "py.test" => Kind::Pytest,
        "go" if args.get(operand(args, &["-C"], None)?)? == "test" => Kind::Go,
        "jest" | "vitest" => Kind::Js,
        "dotnet" if args.get(operand(args, &[], None)?)? == "test" => Kind::Dotnet,
        "mvn" | "mvnw" if runs_maven_tests(args) => Kind::Maven,
        "gradle" | "gradlew"
            if args
                .iter()
                .any(|arg| !arg.starts_with('-') && (test_task(arg) || arg == "build")) =>
        {
            Kind::Gradle
        }
        "rspec" => Kind::Ruby,
        "ruby" | "rake" | "rails" if runs_ruby_tests(&program, args) => Kind::Ruby,
        "playwright" if has("test") => Kind::Playwright,
        "unittest" | "nose2" | "tox" | "nox" | "mocha" | "ava" | "ctest" | "phpunit" | "pest"
        | "paratest" => Kind::Other,
        "php" if has("artisan") && has("test") => Kind::Other,
        "deno" | "swift" | "mix" | "zig" if args.first().is_some_and(|a| a == "test") => {
            Kind::Other
        }
        "npm" | "pnpm" | "yarn" | "bun" => {
            let at = operand(
                args,
                PACKAGE_MANAGER_VALUE_OPTIONS,
                Some(PACKAGE_MANAGER_FLAGS),
            )?;
            match args[at].as_str() {
                "test" if program == "bun" => Kind::Other,
                "test" | "t" | "tst" => Kind::Script,
                "run" | "run-script" | "rum" | "urn"
                    if args.get(at + 1).is_some_and(|script| test_task(script)) =>
                {
                    Kind::Script
                }
                _ => return None,
            }
        }
        "make" | "gmake" | "just" | "task"
            if args
                .iter()
                .any(|arg| !arg.starts_with('-') && !arg.contains('=') && test_task(arg)) =>
        {
            Kind::Script
        }
        _ => return None,
    };
    Some(kind)
}

/// Sous-commande de `npm|pnpm|yarn|bun` lue après leurs options, ou `None` quand une option
/// inconnue la rend illisible (ou qu'il n'y en a pas).
pub fn package_manager_subcommand(args: &[String]) -> Option<&str> {
    let at = operand(
        args,
        PACKAGE_MANAGER_VALUE_OPTIONS,
        Some(PACKAGE_MANAGER_FLAGS),
    )?;
    Some(args[at].as_str())
}

/// Options globales de `cargo` qui prennent une valeur.
const CARGO_VALUE_OPTIONS: &[&str] = &["--color", "--config", "-Z", "-C", "--explain"];

/// Options de `npm|pnpm|yarn|bun` avant la sous-commande : avec valeur, puis sans valeur. Toute
/// autre option rend la sous-commande illisible.
const PACKAGE_MANAGER_VALUE_OPTIONS: &[&str] = &[
    "--prefix",
    "-C",
    "--dir",
    "-w",
    "--workspace",
    "--filter",
    "-F",
    "--cwd",
    "--registry",
    "--cache",
    "--userconfig",
    "--loglevel",
];
const PACKAGE_MANAGER_FLAGS: &[&str] = &[
    "-s",
    "--silent",
    "-q",
    "--quiet",
    "-y",
    "--yes",
    "-ws",
    "--workspaces",
    "-r",
    "--recursive",
    "--if-present",
    "--color",
    "--no-color",
    "--offline",
    "--prefer-offline",
    "--frozen-lockfile",
    "--verbose",
    "-d",
];

/// Options de `npx|bunx|pnpx` et de `npm exec` : avec valeur, puis sans valeur. `-c`/`--call`
/// exécutent une ligne de shell : programme inconnu.
const EXEC_VALUE_OPTIONS: &[&str] = &[
    "-p",
    "--package",
    "--cache",
    "--userconfig",
    "--registry",
    "--prefix",
    "-w",
    "--workspace",
    "--node-options",
];
const EXEC_FLAGS: &[&str] = &[
    "-y",
    "--yes",
    "--no",
    "--no-install",
    "-q",
    "--quiet",
    "-s",
    "--silent",
    "--ignore-existing",
    "--prefer-offline",
    "--prefer-online",
    "--offline",
    "--no-color",
    "-ws",
    "--workspaces",
    "--include-workspace-root",
];

/// Options de `uv run` (et `poetry|pipenv|pdm|hatch|rye run`) : avec valeur, puis sans valeur.
const RUN_VALUE_OPTIONS: &[&str] = &[
    "--with",
    "--with-editable",
    "--with-requirements",
    "--python",
    "-p",
    "--project",
    "--directory",
    "--package",
    "--extra",
    "--group",
    "--only-group",
    "--no-group",
    "--env-file",
    "--index",
    "--default-index",
    "--index-url",
    "-i",
    "--extra-index-url",
    "--find-links",
    "-f",
    "--cache-dir",
    "--config-file",
    "--color",
    "--resolution",
    "--prerelease",
    "--exclude-newer",
    "--link-mode",
];
const RUN_FLAGS: &[&str] = &[
    "--frozen",
    "--locked",
    "--no-sync",
    "--isolated",
    "--all-extras",
    "--no-dev",
    "--dev",
    "--all-groups",
    "--active",
    "--no-project",
    "--offline",
    "-q",
    "--quiet",
    "-v",
    "--verbose",
    "--no-cache",
    "-n",
    "--refresh",
    "--reinstall",
    "--upgrade",
    "-U",
    "--no-env-file",
    "--exact",
    "--inexact",
    "--no-editable",
    "--compile-bytecode",
    "--native-tls",
    "--no-progress",
];

/// Index du premier opérande de `args` (premier mot qui n'est pas une option), en sautant la valeur
/// des options de `with_value` (`--opt valeur` ; `--opt=valeur` compte pour un mot). `--` termine
/// les options. Avec `known`, une option absente des deux listes rend `None` : son effet est inconnu.
fn operand(args: &[String], with_value: &[&str], known: Option<&[&str]>) -> Option<usize> {
    let mut index = 0;
    while let Some(arg) = args.get(index) {
        if arg == "--" {
            return (index + 1 < args.len()).then_some(index + 1);
        }
        if !arg.starts_with('-') || arg == "-" {
            return Some(index);
        }
        let (name, inline) = match arg.split_once('=') {
            Some((name, _)) => (name, true),
            None => (arg.as_str(), false),
        };
        if with_value.contains(&name) {
            index += if inline { 1 } else { 2 };
        } else if known.is_none_or(|flags| flags.contains(&name)) {
            index += 1;
        } else {
            return None;
        }
    }
    None
}

/// Programmes que `pnpm|yarn|bun <programme>` et `npm|pnpm|yarn|bun run <programme>` lancent
/// directement quand ils sont nommés.
fn is_named_harness(word: &str) -> bool {
    matches!(program_name(word).as_str(), "jest" | "vitest")
}

/// La commande sans les enveloppes : le programme qui tourne vraiment, ou `None` quand une option
/// d'enveloppe rend ce programme illisible (`npx -c '<ligne>'`, option inconnue). Partagée par la
/// reconnaissance des lanceurs de tests et par la détection de la sortie en direct du crochet.
pub(crate) fn after_wrappers(command: &[String]) -> Option<&[String]> {
    let mut rest = command;
    loop {
        match crate::exec_wrappers::unwrap(rest) {
            crate::exec_wrappers::UnwrapOutcome::Unwrapped(inner) => {
                rest = inner;
                continue;
            }
            crate::exec_wrappers::UnwrapOutcome::Unreadable(_)
            | crate::exec_wrappers::UnwrapOutcome::Excluded(_) => return None,
            crate::exec_wrappers::UnwrapOutcome::Plain(_) => {}
        }
        let name = program_name(rest.first()?);
        let args = &rest[1..];
        let skip = match name.as_str() {
            "npx" | "bunx" | "pnpx" => {
                if args
                    .iter()
                    .any(|arg| arg == "-c" || arg.starts_with("--call"))
                {
                    return None;
                }
                1 + operand(args, EXEC_VALUE_OPTIONS, Some(EXEC_FLAGS))?
            }
            "npm" | "pnpm" | "yarn" | "bun" => {
                let Some(at) = operand(
                    args,
                    PACKAGE_MANAGER_VALUE_OPTIONS,
                    Some(PACKAGE_MANAGER_FLAGS),
                ) else {
                    return Some(rest);
                };
                match args[at].as_str() {
                    "exec" | "dlx" | "x" => {
                        let tail = &args[at + 1..];
                        if tail
                            .iter()
                            .any(|arg| arg == "-c" || arg.starts_with("--call"))
                        {
                            return None;
                        }
                        1 + at + 1 + operand(tail, EXEC_VALUE_OPTIONS, Some(EXEC_FLAGS))?
                    }
                    "run" | "run-script"
                        if args.get(at + 1).is_some_and(|word| is_named_harness(word)) =>
                    {
                        1 + at + 1
                    }
                    word if is_named_harness(word) => 1 + at,
                    _ => return Some(rest),
                }
            }
            "bundle" if args.first().is_some_and(|arg| arg == "exec") => 2,
            "uv" | "poetry" | "pipenv" | "pdm" | "hatch" | "rye"
                if args.first().is_some_and(|arg| arg == "run") =>
            {
                // Options de `run`, puis le programme ; `-m <module>` : le module est le programme.
                let tail = &args[1..];
                let mut index = 0;
                loop {
                    let arg = tail.get(index)?;
                    if matches!(arg.as_str(), "--" | "-m" | "--module") {
                        break 2 + index + 1;
                    }
                    if !arg.starts_with('-') {
                        break 2 + index;
                    }
                    let name = arg.split_once('=').map_or(arg.as_str(), |(name, _)| name);
                    if RUN_VALUE_OPTIONS.contains(&name) {
                        index += if arg.contains('=') { 1 } else { 2 };
                    } else if RUN_FLAGS.contains(&name) {
                        index += 1;
                    } else {
                        return None;
                    }
                }
            }
            python if is_python(python) => {
                let mut index = 0;
                loop {
                    let Some(arg) = args.get(index) else {
                        return Some(rest);
                    };
                    match arg.as_str() {
                        "-m" => break 1 + index + 1,
                        "-c" | "-" => return None,
                        "-W" | "-X" | "--check-hash-based-pycs" => index += 2,
                        flag if flag.starts_with('-') => index += 1,
                        // Un script : il n'est pas un lanceur reconnu.
                        _ => return Some(rest),
                    }
                }
            }
            _ => return Some(rest),
        };
        if skip >= rest.len() {
            return None;
        }
        rest = &rest[skip..];
    }
}

/// minitest (`ruby …_test.rb`, `ruby -Itest …minitest…`), `rake test`, `rails test`, et `ruby -S
/// rspec`.
fn runs_ruby_tests(program: &str, args: &[String]) -> bool {
    match program {
        "ruby" => args
            .iter()
            .any(|arg| arg == "rspec" || arg.contains("minitest") || arg.ends_with("_test.rb")),
        _ => args.first().is_some_and(|task| {
            let task = task.split(':').next().unwrap_or(task);
            task == "test" || task == "minitest"
        }),
    }
}

/// `mvn` avec une phase ou un but qui lance les tests.
fn runs_maven_tests(args: &[String]) -> bool {
    let test_phases = [
        "test",
        "integration-test",
        "verify",
        "package",
        "install",
        "deploy",
    ];
    for argument in args {
        if test_phases.contains(&argument.as_str()) {
            return true;
        }
        if let Some((plugin, _goal)) = argument.split_once(':') {
            if ["surefire", "failsafe"].contains(&plugin) {
                return true;
            }
        }
    }
    false
}

/// `pytest` : options courtes groupées (`-vs`), dont `k m p c o r W n` prennent une valeur (la fin de
/// l'argument ou l'argument suivant) ; `-rs` demande le rapport des tests sautés, pas `-s`.
/// comptent pas.
pub(crate) fn pytest_short_option(args: &[String], letter: char) -> bool {
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        index += 1;
        if arg == "--" {
            break;
        }
        if arg.starts_with("--") {
            continue;
        }
        let Some(cluster) = arg.strip_prefix('-') else {
            continue;
        };
        for (offset, option) in cluster.char_indices() {
            if option == letter {
                return true;
            }
            if "kmpcorWn".contains(option) {
                if cluster[offset + option.len_utf8()..].is_empty() {
                    index += 1;
                }
                break;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vecs(words: &[&str]) -> Vec<String> {
        words.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn runner_recognizes_execution_wrappers_and_rejects_unreadable_or_excluded() {
        assert_eq!(
            runner(&vecs(&["nice", "-n", "10", "python3", "-m", "pytest"])),
            Some(Kind::Pytest)
        );
        assert_eq!(
            runner(&vecs(&[
                "env", "A=1", "nice", "-n", "10", "timeout", "600", "cargo", "test"
            ])),
            Some(Kind::Cargo)
        );
        assert_eq!(
            runner(&vecs(&["uv", "run", "nice", "-n", "10", "pytest"])),
            Some(Kind::Pytest)
        );
        assert_eq!(
            runner(&vecs(&["ionice", "-c", "3", "npx", "vitest", "run"])),
            Some(Kind::Js)
        );
        assert_eq!(runner(&vecs(&["nice", "--unknown", "pytest"])), None);
        assert_eq!(runner(&vecs(&["time", "cargo", "test"])), None);
        assert_eq!(runner(&vecs(&["strace", "pytest"])), None);
    }
}
