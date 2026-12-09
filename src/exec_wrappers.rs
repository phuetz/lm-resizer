//! Retrait conservateur des enveloppes d'exécution (`env`, `nice`, `ionice`,
//! `timeout`, `stdbuf`, `nohup`, `setsid`, `chrt`, `taskset`) et de leurs
//! combinaisons.
//!
//! Point d'entrée unique partagé par :
//! - le choix du filtre (`filter_command_output_as`) ;
//! - la clé `by_command` des statistiques (`token_metrics::summarize_history`) ;
//! - la reconnaissance des lanceurs de tests (`test_views::after_wrappers`) ;
//! - `lossless_filters::unwrap_runner` ;
//! - la détection interactive / sortie en direct (`command_is_interactive`) ;
//! - `rewrite-shell` et le hook `PreToolUse` (dont l'anti-récursion).
//!
//! Principes :
//! - Une option inconnue, un opérande manquant ou invalide, ou une forme qui
//!   n'exécute pas de commande (`env -S`, `ionice -p`, `chrt -p`, `taskset -p`,
//!   enveloppe nue) renvoie [`UnwrapOutcome::Unreadable`] : aucune devinette,
//!   la commande d'origine est conservée telle quelle.
//! - Les enveloppes qui ajoutent leur propre sortie sans préfixe fiable
//!   (`time`, `gtime`, `strace`, `ltrace`, `valgrind`, `perf`, `script`)
//!   renvoient [`UnwrapOutcome::Excluded`] : elles ne sont jamais déballées et
//!   restent en `lossless:generic` (sortie brute intégrale).

use std::borrow::Cow;

use crate::test_views::program_name;

/// Résultat du retrait des enveloppes d'exécution en tête d'une commande.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnwrapOutcome<'a, S> {
    /// Aucune enveloppe d'exécution en tête : la tranche est déjà la commande.
    Plain(&'a [S]),
    /// Au moins une enveloppe d'exécution a été retirée sûrement.
    Unwrapped(&'a [S]),
    /// Enveloppe reconnue mais illisible (option inconnue, `-S`, `-p <pid>`,
    /// valeur invalide ou absence de commande intérieure) : tranche d'origine.
    Unreadable(&'a [S]),
    /// Enveloppe exclue car elle ajoute sa propre sortie (`time`, `strace`…) :
    /// tranche commençant à cette enveloppe, jamais déballée.
    Excluded(&'a [S]),
}

impl<'a, S> UnwrapOutcome<'a, S> {
    /// Tranche à utiliser pour l'affichage ou le regroupement (`by_command`) :
    /// la commande intérieure quand le retrait a réussi, sinon la tranche
    /// conservée par prudence (`Plain`, `Unreadable` ou `Excluded`).
    pub fn inner(self) -> &'a [S] {
        match self {
            Self::Plain(slice)
            | Self::Unwrapped(slice)
            | Self::Unreadable(slice)
            | Self::Excluded(slice) => slice,
        }
    }
}

/// Résultat détaillé d'une analyse d'enveloppes d'exécution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnwrapDetail<'a, S> {
    pub outcome: UnwrapOutcome<'a, S>,
    /// Noms des programmes d'enveloppe retirés dans l'ordre (ex. `["env", "nice", "timeout"]`).
    pub wrappers: Vec<&'a str>,
    /// Positions des `setsid` qui peuvent forker sans attendre leur enfant.
    background_setsid: Vec<usize>,
}

impl<S> UnwrapDetail<'_, S> {
    pub fn forks_background(&self) -> bool {
        !self.background_setsid.is_empty()
    }
}

/// Enveloppes qui ajoutent leur propre sortie sur stdout/stderr sans préfixe
/// uniforme : déballer le programme intérieur ferait filtrer ou perdre leurs
/// lignes de mesure ou de trace.
const EXCLUDED_OUTPUT_ADDERS: &[&str] = &[
    "time", "gtime", "strace", "ltrace", "valgrind", "perf", "script",
];

enum StepResult {
    /// Pas une enveloppe d'exécution connue.
    NotWrapper,
    /// Enveloppe exclue (ajoute sa propre sortie).
    Excluded,
    /// Enveloppe retirée : nombre de mots consommés (>= 1) et indicateur de fork arrière-plan.
    Peeled { skip: usize, forks_background: bool },
    /// Enveloppe connue mais option inconnue / forme illisible / sans commande intérieure.
    Unreadable,
}

/// Point d'entrée unique : retire de manière conservatrice toutes les
/// enveloppes d'exécution chaînées en tête de `command`.
pub fn inspect<S: AsRef<str>>(command: &[S]) -> UnwrapDetail<'_, S> {
    let mut rest = command;
    let mut wrappers = Vec::new();
    let mut background_setsid = Vec::new();

    while let Some(first) = rest.first() {
        let first_raw = first.as_ref();
        match peel_one(rest) {
            StepResult::NotWrapper => {
                let outcome = if wrappers.is_empty() {
                    UnwrapOutcome::Plain(command)
                } else {
                    UnwrapOutcome::Unwrapped(rest)
                };
                return UnwrapDetail {
                    outcome,
                    wrappers,
                    background_setsid,
                };
            }
            StepResult::Excluded => {
                return UnwrapDetail {
                    outcome: UnwrapOutcome::Excluded(rest),
                    wrappers,
                    background_setsid,
                };
            }
            StepResult::Unreadable => {
                return UnwrapDetail {
                    outcome: UnwrapOutcome::Unreadable(command),
                    wrappers: Vec::new(),
                    background_setsid,
                };
            }
            StepResult::Peeled {
                skip,
                forks_background: step_forks,
            } => {
                if skip >= rest.len() {
                    return UnwrapDetail {
                        outcome: UnwrapOutcome::Unreadable(command),
                        wrappers: Vec::new(),
                        background_setsid,
                    };
                }
                wrappers.push(first_raw);
                if step_forks {
                    background_setsid.push(command.len() - rest.len());
                }
                rest = &rest[skip..];
            }
        }
    }

    UnwrapDetail {
        outcome: UnwrapOutcome::Plain(command),
        wrappers,
        background_setsid,
    }
}

/// A producer placed in a new group is initially its leader. `setsid` then
/// forks, and must wait for its child to return the child's exit status.
pub fn with_waiting_setsid(command: &[String]) -> Cow<'_, [String]> {
    let detail = inspect(command);
    if !detail.forks_background() {
        return Cow::Borrowed(command);
    }
    let mut waiting = command.to_vec();
    for pos in detail.background_setsid.into_iter().rev() {
        waiting.insert(pos + 1, "-w".to_string());
    }
    Cow::Owned(waiting)
}

/// Raccourci lorsque seul le résultat d'enveloppe (`outcome`) est nécessaire.
pub fn unwrap<S: AsRef<str>>(command: &[S]) -> UnwrapOutcome<'_, S> {
    inspect(command).outcome
}

/// Vérifie qu'aucune ligne de diagnostic émise par une enveloppe retirée
/// (par exemple `timeout: sending signal TERM to command '...'`,
/// `/usr/bin/timeout: ...`, `nice: cannot set niceness: ...`) n'a été perdue
/// ou réécrite par le filtre de la commande intérieure.
pub fn lost_wrapper_diagnostic_line<'a>(
    wrappers: &[&str],
    raw: &'a str,
    output: &str,
) -> Option<&'a str> {
    if wrappers.is_empty() || raw == output {
        return None;
    }
    raw.lines().find(|line| {
        line_is_from_wrappers(line, wrappers) && !output.lines().any(|out_line| out_line == *line)
    })
}

/// Variante prenant la commande brute (utilisée après la pipeline générique).
pub fn lost_wrapper_diagnostic_line_for_command<'a, S: AsRef<str>>(
    command: &[S],
    raw: &'a str,
    output: &str,
) -> Option<&'a str> {
    let detail = inspect(command);
    if !matches!(detail.outcome, UnwrapOutcome::Unwrapped(_)) {
        return None;
    }
    lost_wrapper_diagnostic_line(&detail.wrappers, raw, output)
}

fn line_is_from_wrappers(line: &str, wrappers: &[&str]) -> bool {
    let trimmed = line.trim_start();
    let Some((prefix, rest)) = trimmed.split_once(':') else {
        return false;
    };
    // Les diagnostics coreutils / util-linux séparent `<prog>: <message>` par une espace
    // (évite les faux positifs sur `chemin/timeout:42:code`).
    if prefix.is_empty() || prefix.chars().any(char::is_whitespace) || !rest.starts_with(' ') {
        return false;
    }
    let prefix_is_prog_path =
        !prefix.contains(['/', '\\']) || prefix.starts_with('/') || prefix.starts_with('\\');
    let prefix_name = program_name(prefix);
    wrappers.iter().any(|wrapper| {
        if prefix == *wrapper {
            return true;
        }
        if !prefix_is_prog_path {
            return false;
        }
        let base = program_name(wrapper);
        prefix_name == base
            || base
                .strip_prefix('g')
                .is_some_and(|stripped| prefix_name == stripped)
            || prefix_name
                .strip_prefix('g')
                .is_some_and(|stripped| stripped == base)
    })
}

fn peel_one<S: AsRef<str>>(command: &[S]) -> StepResult {
    let Some(first) = command.first() else {
        return StepResult::NotWrapper;
    };
    let name = program_name(first.as_ref());
    if EXCLUDED_OUTPUT_ADDERS.contains(&name.as_str()) {
        return StepResult::Excluded;
    }
    match name.as_str() {
        "env" | "genv" => peel_env(command),
        "nice" | "gnice" => peel_nice(command),
        "ionice" => peel_ionice(command),
        "timeout" | "gtimeout" => peel_timeout(command),
        "stdbuf" | "gstdbuf" => peel_stdbuf(command),
        "nohup" | "gnohup" => peel_nohup(command),
        "setsid" => peel_setsid(command),
        "chrt" => peel_chrt(command),
        "taskset" => peel_taskset(command),
        _ => StepResult::NotWrapper,
    }
}

fn peeled(skip: usize) -> StepResult {
    StepResult::Peeled {
        skip,
        forks_background: false,
    }
}

/// `env [OPTION]... [-] [NAME=VALUE]... [COMMAND [ARG]...]`
fn peel_env<S: AsRef<str>>(command: &[S]) -> StepResult {
    let mut idx = 1;
    let mut end_of_options = false;
    while idx < command.len() {
        let arg = command[idx].as_ref();
        if end_of_options {
            if is_env_assignment(arg) {
                idx += 1;
                continue;
            }
            return peeled(idx);
        }
        if arg == "--" {
            end_of_options = true;
            idx += 1;
            continue;
        }
        if arg == "-" || arg == "--ignore-environment" {
            idx += 1;
            continue;
        }
        if matches!(arg, "--unset" | "--chdir") {
            if idx + 1 >= command.len() {
                return StepResult::Unreadable;
            }
            idx += 2;
            continue;
        }
        if arg.starts_with("--unset=") || arg.starts_with("--chdir=") {
            idx += 1;
            continue;
        }
        if matches!(
            arg,
            "--block-signal" | "--default-signal" | "--ignore-signal"
        ) || arg.starts_with("--block-signal=")
            || arg.starts_with("--default-signal=")
            || arg.starts_with("--ignore-signal=")
        {
            idx += 1;
            continue;
        }
        if arg.starts_with("--") {
            // `--split-string`, `--debug`, `--null`, `--help`, options inconnues : prudent.
            return StepResult::Unreadable;
        }
        if let Some(short) = arg.strip_prefix('-') {
            let bytes = short.as_bytes();
            let mut pos = 0;
            let mut consumed_next = false;
            while pos < bytes.len() {
                match bytes[pos] {
                    b'i' => pos += 1,
                    b'u' | b'C' => {
                        let tail = &short[pos + 1..];
                        if tail.is_empty() {
                            if idx + 1 >= command.len() {
                                return StepResult::Unreadable;
                            }
                            consumed_next = true;
                        }
                        break;
                    }
                    // `-S`, `-v`, `-0` ou option inconnue : prudent.
                    _ => return StepResult::Unreadable,
                }
            }
            idx += if consumed_next { 2 } else { 1 };
            continue;
        }
        if is_env_assignment(arg) {
            idx += 1;
            continue;
        }
        return peeled(idx);
    }
    StepResult::Unreadable
}

fn is_env_assignment(arg: &str) -> bool {
    !arg.starts_with('-') && !arg.starts_with('=') && arg.contains('=')
}

/// `nice [-n N | -N | --adjustment=N] [--] COMMAND [ARG]...`
fn peel_nice<S: AsRef<str>>(command: &[S]) -> StepResult {
    let mut idx = 1;
    while idx < command.len() {
        let arg = command[idx].as_ref();
        if arg == "--" {
            idx += 1;
            return if idx < command.len() {
                peeled(idx)
            } else {
                StepResult::Unreadable
            };
        }
        if arg == "-n" || arg == "--adjustment" {
            let Some(val) = command.get(idx + 1).map(AsRef::as_ref) else {
                return StepResult::Unreadable;
            };
            if !is_signed_int(val) {
                return StepResult::Unreadable;
            }
            idx += 2;
            continue;
        }
        if let Some(val) = arg.strip_prefix("--adjustment=") {
            if !is_signed_int(val) {
                return StepResult::Unreadable;
            }
            idx += 1;
            continue;
        }
        if let Some(val) = arg.strip_prefix("-n") {
            if !val.is_empty() && is_signed_int(val) {
                idx += 1;
                continue;
            }
            return StepResult::Unreadable;
        }
        if let Some(rest) = arg.strip_prefix("--") {
            // Forme obsolète GNU `nice --10` (ajustement négatif -10).
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                idx += 1;
                continue;
            }
            return StepResult::Unreadable;
        }
        if let Some(rest) = arg.strip_prefix('-') {
            // Forme POSIX/GNU `nice -10` (ajustement +10).
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                idx += 1;
                continue;
            }
            return StepResult::Unreadable;
        }
        return peeled(idx);
    }
    StepResult::Unreadable
}

/// `ionice [-c CLASS] [-n NUM] [-t] [--] COMMAND [ARG]...`
fn peel_ionice<S: AsRef<str>>(command: &[S]) -> StepResult {
    let mut idx = 1;
    while idx < command.len() {
        let arg = command[idx].as_ref();
        if arg == "--" {
            idx += 1;
            return if idx < command.len() {
                peeled(idx)
            } else {
                StepResult::Unreadable
            };
        }
        if arg == "--ignore" {
            idx += 1;
            continue;
        }
        if arg == "--class" {
            let Some(val) = command.get(idx + 1).map(AsRef::as_ref) else {
                return StepResult::Unreadable;
            };
            if !is_valid_ionice_class(val) {
                return StepResult::Unreadable;
            }
            idx += 2;
            continue;
        }
        if let Some(val) = arg.strip_prefix("--class=") {
            if !is_valid_ionice_class(val) {
                return StepResult::Unreadable;
            }
            idx += 1;
            continue;
        }
        if arg == "--classdata" {
            let Some(val) = command.get(idx + 1).map(AsRef::as_ref) else {
                return StepResult::Unreadable;
            };
            if !is_valid_ionice_classdata(val) {
                return StepResult::Unreadable;
            }
            idx += 2;
            continue;
        }
        if let Some(val) = arg.strip_prefix("--classdata=") {
            if !is_valid_ionice_classdata(val) {
                return StepResult::Unreadable;
            }
            idx += 1;
            continue;
        }
        if arg.starts_with("--") {
            return StepResult::Unreadable;
        }
        if let Some(short) = arg.strip_prefix('-') {
            if short.is_empty() {
                return StepResult::Unreadable;
            }
            let bytes = short.as_bytes();
            let mut pos = 0;
            let mut consumed_next = false;
            while pos < bytes.len() {
                match bytes[pos] {
                    b't' => pos += 1,
                    b'c' => {
                        let tail = &short[pos + 1..];
                        let val = if !tail.is_empty() {
                            tail
                        } else {
                            let Some(next) = command.get(idx + 1).map(AsRef::as_ref) else {
                                return StepResult::Unreadable;
                            };
                            consumed_next = true;
                            next
                        };
                        if !is_valid_ionice_class(val) {
                            return StepResult::Unreadable;
                        }
                        break;
                    }
                    b'n' => {
                        let tail = &short[pos + 1..];
                        let val = if !tail.is_empty() {
                            tail
                        } else {
                            let Some(next) = command.get(idx + 1).map(AsRef::as_ref) else {
                                return StepResult::Unreadable;
                            };
                            consumed_next = true;
                            next
                        };
                        if !is_valid_ionice_classdata(val) {
                            return StepResult::Unreadable;
                        }
                        break;
                    }
                    // `-p`, `-P`, `-u`, `-h`, `-V` ou option inconnue : prudent.
                    _ => return StepResult::Unreadable,
                }
            }
            idx += if consumed_next { 2 } else { 1 };
            continue;
        }
        return peeled(idx);
    }
    StepResult::Unreadable
}

/// `timeout [OPTION]... DURATION COMMAND [ARG]...`
fn peel_timeout<S: AsRef<str>>(command: &[S]) -> StepResult {
    let mut idx = 1;
    while idx < command.len() {
        let arg = command[idx].as_ref();
        if arg == "--" {
            idx += 1;
            break;
        }
        if matches!(arg, "--preserve-status" | "--foreground" | "--verbose") {
            idx += 1;
            continue;
        }
        if arg == "--kill-after" {
            let Some(val) = command.get(idx + 1).map(AsRef::as_ref) else {
                return StepResult::Unreadable;
            };
            if !is_valid_timeout_duration(val) {
                return StepResult::Unreadable;
            }
            idx += 2;
            continue;
        }
        if let Some(val) = arg.strip_prefix("--kill-after=") {
            if !is_valid_timeout_duration(val) {
                return StepResult::Unreadable;
            }
            idx += 1;
            continue;
        }
        if arg == "--signal" {
            let Some(val) = command.get(idx + 1).map(AsRef::as_ref) else {
                return StepResult::Unreadable;
            };
            if !is_valid_signal(val) {
                return StepResult::Unreadable;
            }
            idx += 2;
            continue;
        }
        if let Some(val) = arg.strip_prefix("--signal=") {
            if !is_valid_signal(val) {
                return StepResult::Unreadable;
            }
            idx += 1;
            continue;
        }
        if arg.starts_with("--") {
            return StepResult::Unreadable;
        }
        if let Some(short) = arg.strip_prefix('-') {
            if short.is_empty() {
                return StepResult::Unreadable;
            }
            let bytes = short.as_bytes();
            let mut pos = 0;
            let mut consumed_next = false;
            while pos < bytes.len() {
                match bytes[pos] {
                    b'v' => pos += 1,
                    b'k' => {
                        let tail = &short[pos + 1..];
                        let val = if !tail.is_empty() {
                            tail
                        } else {
                            let Some(next) = command.get(idx + 1).map(AsRef::as_ref) else {
                                return StepResult::Unreadable;
                            };
                            consumed_next = true;
                            next
                        };
                        if !is_valid_timeout_duration(val) {
                            return StepResult::Unreadable;
                        }
                        break;
                    }
                    b's' => {
                        let tail = &short[pos + 1..];
                        let val = if !tail.is_empty() {
                            tail
                        } else {
                            let Some(next) = command.get(idx + 1).map(AsRef::as_ref) else {
                                return StepResult::Unreadable;
                            };
                            consumed_next = true;
                            next
                        };
                        if !is_valid_signal(val) {
                            return StepResult::Unreadable;
                        }
                        break;
                    }
                    _ => return StepResult::Unreadable,
                }
            }
            idx += if consumed_next { 2 } else { 1 };
            continue;
        }
        break;
    }

    // Positionnel obligatoire : DURATION, suivi d'au moins un mot de commande.
    let Some(duration) = command.get(idx).map(AsRef::as_ref) else {
        return StepResult::Unreadable;
    };
    if !is_valid_timeout_duration(duration) {
        return StepResult::Unreadable;
    }
    if idx + 1 >= command.len() {
        return StepResult::Unreadable;
    }
    peeled(idx + 1)
}

/// `stdbuf OPTION... COMMAND [ARG]...` (au moins une option `-i`/`-o`/`-e`).
fn peel_stdbuf<S: AsRef<str>>(command: &[S]) -> StepResult {
    let mut idx = 1;
    let mut saw_mode = false;
    while idx < command.len() {
        let arg = command[idx].as_ref();
        if arg == "--" {
            idx += 1;
            return if saw_mode && idx < command.len() {
                peeled(idx)
            } else {
                StepResult::Unreadable
            };
        }
        if matches!(arg, "--input" | "--output" | "--error") {
            let Some(val) = command.get(idx + 1).map(AsRef::as_ref) else {
                return StepResult::Unreadable;
            };
            let allow_line = arg != "--input";
            if !is_valid_stdbuf_mode(val, allow_line) {
                return StepResult::Unreadable;
            }
            saw_mode = true;
            idx += 2;
            continue;
        }
        if let Some(val) = arg.strip_prefix("--input=") {
            if !is_valid_stdbuf_mode(val, false) {
                return StepResult::Unreadable;
            }
            saw_mode = true;
            idx += 1;
            continue;
        }
        if let Some(val) = arg
            .strip_prefix("--output=")
            .or_else(|| arg.strip_prefix("--error="))
        {
            if !is_valid_stdbuf_mode(val, true) {
                return StepResult::Unreadable;
            }
            saw_mode = true;
            idx += 1;
            continue;
        }
        if arg.starts_with("--") {
            return StepResult::Unreadable;
        }
        if let Some(short) = arg.strip_prefix('-') {
            let mut chars = short.chars();
            let Some(flag) = chars.next() else {
                return StepResult::Unreadable;
            };
            let allow_line = match flag {
                'i' => false,
                'o' | 'e' => true,
                _ => return StepResult::Unreadable,
            };
            let tail = &short[1..];
            if !tail.is_empty() {
                if !is_valid_stdbuf_mode(tail, allow_line) {
                    return StepResult::Unreadable;
                }
                saw_mode = true;
                idx += 1;
            } else {
                let Some(next) = command.get(idx + 1).map(AsRef::as_ref) else {
                    return StepResult::Unreadable;
                };
                if !is_valid_stdbuf_mode(next, allow_line) {
                    return StepResult::Unreadable;
                }
                saw_mode = true;
                idx += 2;
            }
            continue;
        }
        return if saw_mode {
            peeled(idx)
        } else {
            StepResult::Unreadable
        };
    }
    StepResult::Unreadable
}

/// `nohup [--] COMMAND [ARG]...`
fn peel_nohup<S: AsRef<str>>(command: &[S]) -> StepResult {
    let Some(arg) = command.get(1).map(AsRef::as_ref) else {
        return StepResult::Unreadable;
    };
    if arg == "--" {
        return if command.len() > 2 {
            peeled(2)
        } else {
            StepResult::Unreadable
        };
    }
    if arg.starts_with('-') {
        return StepResult::Unreadable;
    }
    peeled(1)
}

/// `setsid [-c] [-f] [-w] [--] COMMAND [ARG]...`
///
/// Sans `-w`/`--wait`, `setsid` peut forker et rendre immédiatement `0`.
/// La réécriture automatique laisse alors la commande intacte. L'exécution
/// explicite ajoute `-w` si elle crée un groupe de processus pour la capture.
fn peel_setsid<S: AsRef<str>>(command: &[S]) -> StepResult {
    let mut idx = 1;
    let mut waits = false;
    while idx < command.len() {
        let arg = command[idx].as_ref();
        if arg == "--" {
            idx += 1;
            return if idx < command.len() {
                StepResult::Peeled {
                    skip: idx,
                    forks_background: !waits,
                }
            } else {
                StepResult::Unreadable
            };
        }
        match arg {
            "--wait" => {
                waits = true;
                idx += 1;
                continue;
            }
            "--ctty" | "--fork" => {
                idx += 1;
                continue;
            }
            _ if arg.starts_with("--") => return StepResult::Unreadable,
            _ if arg.starts_with('-') => {
                let short = &arg[1..];
                if short.is_empty() {
                    return StepResult::Unreadable;
                }
                for ch in short.chars() {
                    match ch {
                        'w' => waits = true,
                        'c' | 'f' => {}
                        _ => return StepResult::Unreadable,
                    }
                }
                idx += 1;
                continue;
            }
            _ => {
                return StepResult::Peeled {
                    skip: idx,
                    forks_background: !waits,
                };
            }
        }
    }
    StepResult::Unreadable
}

/// `chrt [options] <priority> <command> [<arg>...]`
fn peel_chrt<S: AsRef<str>>(command: &[S]) -> StepResult {
    let mut idx = 1;
    while idx < command.len() {
        let arg = command[idx].as_ref();
        if arg == "--" {
            idx += 1;
            break;
        }
        if matches!(
            arg,
            "--batch" | "--deadline" | "--fifo" | "--idle" | "--other" | "--rr" | "--reset-on-fork"
        ) {
            idx += 1;
            continue;
        }
        if matches!(
            arg,
            "--sched-runtime" | "--sched-period" | "--sched-deadline"
        ) {
            let Some(val) = command.get(idx + 1).map(AsRef::as_ref) else {
                return StepResult::Unreadable;
            };
            if !is_unsigned_int(val) {
                return StepResult::Unreadable;
            }
            idx += 2;
            continue;
        }
        if let Some(val) = arg
            .strip_prefix("--sched-runtime=")
            .or_else(|| arg.strip_prefix("--sched-period="))
            .or_else(|| arg.strip_prefix("--sched-deadline="))
        {
            if !is_unsigned_int(val) {
                return StepResult::Unreadable;
            }
            idx += 1;
            continue;
        }
        if arg.starts_with("--") {
            return StepResult::Unreadable;
        }
        if let Some(short) = arg.strip_prefix('-') {
            if short.is_empty() {
                return StepResult::Unreadable;
            }
            let bytes = short.as_bytes();
            let mut pos = 0;
            let mut consumed_next = false;
            while pos < bytes.len() {
                match bytes[pos] {
                    b'b' | b'd' | b'f' | b'i' | b'o' | b'r' | b'R' => pos += 1,
                    b'T' | b'P' | b'D' => {
                        let tail = &short[pos + 1..];
                        let val = if !tail.is_empty() {
                            tail
                        } else {
                            let Some(next) = command.get(idx + 1).map(AsRef::as_ref) else {
                                return StepResult::Unreadable;
                            };
                            consumed_next = true;
                            next
                        };
                        if !is_unsigned_int(val) {
                            return StepResult::Unreadable;
                        }
                        break;
                    }
                    // `-p`, `-a`, `-m`, `-v`, `-h`, `-V` ou inconnu : prudent.
                    _ => return StepResult::Unreadable,
                }
            }
            idx += if consumed_next { 2 } else { 1 };
            continue;
        }
        break;
    }

    // Positionnel obligatoire : <priority> (entier non négatif), suivi d'une commande.
    let Some(prio) = command.get(idx).map(AsRef::as_ref) else {
        return StepResult::Unreadable;
    };
    if !is_unsigned_int(prio) || idx + 1 >= command.len() {
        return StepResult::Unreadable;
    }
    peeled(idx + 1)
}

/// `taskset [-c|--cpu-list] [--] <mask | cpu-list> <command> [<arg>...]`
fn peel_taskset<S: AsRef<str>>(command: &[S]) -> StepResult {
    let mut idx = 1;
    let mut cpu_list = false;
    while idx < command.len() {
        let arg = command[idx].as_ref();
        if arg == "--" {
            idx += 1;
            break;
        }
        if arg == "-c" || arg == "--cpu-list" {
            cpu_list = true;
            idx += 1;
            continue;
        }
        if arg.starts_with('-') {
            // `-p`, `-a`, `-pc`, `-h`, `-V` ou option inconnue : prudent.
            return StepResult::Unreadable;
        }
        break;
    }

    let Some(affinity) = command.get(idx).map(AsRef::as_ref) else {
        return StepResult::Unreadable;
    };
    let valid = if cpu_list {
        is_valid_cpu_list(affinity)
    } else {
        is_valid_hex_mask(affinity)
    };
    if !valid || idx + 1 >= command.len() {
        return StepResult::Unreadable;
    }
    peeled(idx + 1)
}

fn is_unsigned_int(text: &str) -> bool {
    let Some((first, rest)) = text.as_bytes().split_first() else {
        return false;
    };
    first.is_ascii_digit() && rest.iter().all(u8::is_ascii_digit)
}

fn is_signed_int(text: &str) -> bool {
    let digits = text
        .strip_prefix('+')
        .or_else(|| text.strip_prefix('-'))
        .unwrap_or(text);
    is_unsigned_int(digits)
}

fn is_valid_ionice_class(text: &str) -> bool {
    matches!(
        text.to_ascii_lowercase().as_str(),
        "0" | "1" | "2" | "3" | "none" | "realtime" | "best-effort" | "idle"
    )
}

fn is_valid_ionice_classdata(text: &str) -> bool {
    matches!(text, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7")
}

/// Durée GNU `timeout` : nombre flottant non négatif suivi éventuellement de `s`, `m`, `h`, `d`.
fn is_valid_timeout_duration(text: &str) -> bool {
    let num = text.strip_suffix(['s', 'm', 'h', 'd']).unwrap_or(text);
    if num.is_empty() {
        return false;
    }
    let mut dots = 0usize;
    let mut digits = 0usize;
    for byte in num.bytes() {
        match byte {
            b'0'..=b'9' => digits += 1,
            b'.' => dots += 1,
            _ => return false,
        }
    }
    digits > 0 && dots <= 1
}

fn is_valid_signal(text: &str) -> bool {
    let Some(first) = text.bytes().next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    text.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'-'))
}

fn is_valid_stdbuf_mode(text: &str, allow_line: bool) -> bool {
    if text == "L" {
        return allow_line;
    }
    if text == "0" {
        return true;
    }
    let digit_end = text.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digit_end == 0 {
        return false;
    }
    let suffix = &text[digit_end..];
    if suffix.is_empty() {
        return true;
    }
    let mut chars = suffix.chars();
    let Some(unit) = chars.next() else {
        return false;
    };
    if !matches!(
        unit,
        'K' | 'M' | 'G' | 'T' | 'P' | 'E' | 'Z' | 'Y' | 'R' | 'Q'
    ) {
        return false;
    }
    matches!(chars.as_str(), "" | "B" | "iB")
}

fn is_valid_hex_mask(text: &str) -> bool {
    let hex = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Liste CPU `taskset -c` : éléments séparés par `,` de forme `N`, `N-M` ou `N-M:S`.
fn is_valid_cpu_list(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    text.split(',').all(|part| {
        let (range, stride) = match part.split_once(':') {
            Some((r, s)) => (r, Some(s)),
            None => (part, None),
        };
        if let Some(s) = stride {
            if !is_unsigned_int(s) || s.parse::<u64>().ok() == Some(0) {
                return false;
            }
        }
        match range.split_once('-') {
            Some((start, end)) => is_unsigned_int(start) && is_unsigned_int(end),
            None => stride.is_none() && is_unsigned_int(range),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsigned_integer_operands_require_nonempty_ascii_digits() {
        for value in ["0", "007", "18446744073709551616000000000"] {
            assert!(is_unsigned_int(value), "rejected: {value:?}");
        }
        for value in ["", "+1", "-1", "1.0", "1 ", "1a2", "١", "１２"] {
            assert!(!is_unsigned_int(value), "accepted: {value:?}");
        }
    }

    fn slice<'a>(words: &'a [&'a str]) -> Vec<String> {
        words.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn unwraps_every_supported_wrapper_and_combinations() {
        let cases: &[(&[&str], &[&str])] = &[
            (&["nice", "cargo", "test"], &["cargo", "test"]),
            (&["nice", "-n", "10", "cargo", "test"], &["cargo", "test"]),
            (&["nice", "-n10", "cargo", "test"], &["cargo", "test"]),
            (&["nice", "-n", "-5", "cargo", "test"], &["cargo", "test"]),
            (&["nice", "-10", "cargo", "test"], &["cargo", "test"]),
            (&["nice", "--10", "cargo", "test"], &["cargo", "test"]),
            (
                &["nice", "--adjustment=10", "cargo", "test"],
                &["cargo", "test"],
            ),
            (
                &["nice", "--adjustment", "10", "cargo", "test"],
                &["cargo", "test"],
            ),
            (&["nice", "--", "cargo", "test"], &["cargo", "test"]),
            (&["ionice", "-c", "3", "cargo", "test"], &["cargo", "test"]),
            (
                &["ionice", "-c2", "-n7", "-t", "cargo", "test"],
                &["cargo", "test"],
            ),
            (&["ionice", "-tc3", "cargo", "test"], &["cargo", "test"]),
            (
                &["ionice", "--class=idle", "--ignore", "cargo", "test"],
                &["cargo", "test"],
            ),
            (&["timeout", "600", "cargo", "test"], &["cargo", "test"]),
            (&["timeout", "0.5s", "cargo", "test"], &["cargo", "test"]),
            (
                &[
                    "timeout",
                    "--preserve-status",
                    "--foreground",
                    "-k",
                    "5s",
                    "-s",
                    "TERM",
                    "-v",
                    "60",
                    "cargo",
                    "test",
                ],
                &["cargo", "test"],
            ),
            (
                &["timeout", "-vk5s", "--", "30m", "cargo", "test"],
                &["cargo", "test"],
            ),
            (&["stdbuf", "-oL", "cargo", "test"], &["cargo", "test"]),
            (
                &["stdbuf", "-i0", "-oL", "-e4K", "cargo", "test"],
                &["cargo", "test"],
            ),
            (
                &["stdbuf", "--output=L", "--error=1MiB", "cargo", "test"],
                &["cargo", "test"],
            ),
            (&["nohup", "cargo", "test"], &["cargo", "test"]),
            (&["nohup", "--", "cargo", "test"], &["cargo", "test"]),
            (&["setsid", "cargo", "test"], &["cargo", "test"]),
            (&["setsid", "-w", "-c", "cargo", "test"], &["cargo", "test"]),
            (&["setsid", "-fw", "cargo", "test"], &["cargo", "test"]),
            (&["chrt", "-o", "0", "cargo", "test"], &["cargo", "test"]),
            (&["chrt", "-b", "0", "cargo", "test"], &["cargo", "test"]),
            (&["chrt", "-fR", "50", "cargo", "test"], &["cargo", "test"]),
            (
                &[
                    "chrt", "-d", "-T", "1000", "-P", "2000", "-D", "2000", "0", "cargo", "test",
                ],
                &["cargo", "test"],
            ),
            (&["taskset", "0x3", "cargo", "test"], &["cargo", "test"]),
            (&["taskset", "03", "cargo", "test"], &["cargo", "test"]),
            (
                &["taskset", "-c", "0-3", "cargo", "test"],
                &["cargo", "test"],
            ),
            (
                &["taskset", "--cpu-list", "0,2-5:2", "cargo", "test"],
                &["cargo", "test"],
            ),
            (
                &["env", "A=1", "-i", "-u", "X", "-C", "dir", "cargo", "test"],
                &["cargo", "test"],
            ),
            (
                &["env", "-iu", "X", "-iC", "dir", "cargo", "test"],
                &["cargo", "test"],
            ),
            (&["env", "--", "A=1", "cargo", "test"], &["cargo", "test"]),
            (
                &[
                    "env", "A=1", "nice", "-n", "10", "timeout", "600", "cargo", "test",
                ],
                &["cargo", "test"],
            ),
            (
                &[
                    "nohup", "setsid", "-w", "taskset", "-c", "0-3", "chrt", "-b", "0", "ionice",
                    "-c", "3", "stdbuf", "-oL", "nice", "-n", "10", "python3", "-m", "pytest",
                ],
                &["python3", "-m", "pytest"],
            ),
        ];
        for (input, expected) in cases {
            let cmd = slice(input);
            let exp = slice(expected);
            assert_eq!(
                unwrap(&cmd),
                UnwrapOutcome::Unwrapped(exp.as_slice()),
                "échec pour {input:?}"
            );
        }
    }

    #[test]
    fn conservative_on_unknown_options_and_unreadable_forms() {
        for input in [
            &["nice"][..],
            &["nice", "-n", "10"][..],
            &["nice", "-n", "abc", "cargo", "test"][..],
            &["nice", "--unknown", "cargo", "test"][..],
            &["ionice"][..],
            &["ionice", "-p", "42"][..],
            &["ionice", "-P", "42"][..],
            &["ionice", "-u", "1000"][..],
            &["ionice", "-c", "bogus", "cargo", "test"][..],
            &["ionice", "-n", "8", "cargo", "test"][..],
            &["timeout"][..],
            &["timeout", "60"][..],
            &["timeout", "nope", "cargo", "test"][..],
            &["timeout", "--unknown", "60", "cargo", "test"][..],
            &["stdbuf"][..],
            &["stdbuf", "cargo", "test"][..],
            &["stdbuf", "-iL", "cargo", "test"][..],
            &["stdbuf", "-oZ", "cargo", "test"][..],
            &["nohup"][..],
            &["nohup", "--help"][..],
            &["nohup", "-x", "cargo", "test"][..],
            &["setsid"][..],
            &["setsid", "--unknown", "cargo", "test"][..],
            &["chrt"][..],
            &["chrt", "-p", "42"][..],
            &["chrt", "-m"][..],
            &["chrt", "-v", "-o", "0", "cargo", "test"][..],
            &["chrt", "-o", "bad", "cargo", "test"][..],
            &["taskset"][..],
            &["taskset", "-p", "42"][..],
            &["taskset", "xyz", "cargo", "test"][..],
            &["taskset", "-c", "0-3:0", "cargo", "test"][..],
            &["env"][..],
            &["env", "A=1"][..],
            &["env", "-S", "cargo test"][..],
            &["env", "-v", "cargo", "test"][..],
            &["nice", "-n", "10", "env", "-S", "cargo test"][..],
        ] {
            let cmd = slice(input);
            assert_eq!(
                unwrap(&cmd),
                UnwrapOutcome::Unreadable(cmd.as_slice()),
                "devait rester illisible : {input:?}"
            );
        }
    }

    #[test]
    fn excludes_output_adding_wrappers() {
        for (input, expected_rest) in [
            (
                &["time", "cargo", "test"][..],
                &["time", "cargo", "test"][..],
            ),
            (
                &["/usr/bin/time", "-v", "cargo", "test"][..],
                &["/usr/bin/time", "-v", "cargo", "test"][..],
            ),
            (
                &["strace", "-f", "cargo", "test"][..],
                &["strace", "-f", "cargo", "test"][..],
            ),
            (
                &["nice", "-n", "10", "time", "cargo", "test"][..],
                &["time", "cargo", "test"][..],
            ),
        ] {
            let cmd = slice(input);
            let exp = slice(expected_rest);
            assert_eq!(
                unwrap(&cmd),
                UnwrapOutcome::Excluded(exp.as_slice()),
                "devait être exclue : {input:?}"
            );
        }
    }

    #[test]
    fn detects_setsid_fork_flag() {
        assert!(inspect(&["setsid", "cargo", "build"]).forks_background());
        assert!(inspect(&["setsid", "-c", "cargo", "build"]).forks_background());
        assert!(inspect(&["setsid", "--", "cargo", "build"]).forks_background());
        assert!(inspect(&["setsid", "-f", "cargo", "build"]).forks_background());
        assert!(inspect(&["nice", "-n", "10", "setsid", "cargo", "build"]).forks_background());
        assert!(
            inspect(&["nice", "-n", "10", "setsid", "--fork", "cargo", "build"]).forks_background()
        );
        assert!(inspect(&["setsid", "-w", "setsid", "cargo", "build"]).forks_background());
        assert!(!inspect(&["setsid", "-w", "cargo", "build"]).forks_background());
        assert!(!inspect(&["setsid", "--wait", "cargo", "build"]).forks_background());
        assert!(!inspect(&["setsid", "-fw", "cargo", "build"]).forks_background());
        assert!(
            !inspect(&["nice", "-n", "10", "setsid", "-w", "cargo", "build"]).forks_background()
        );
    }

    #[test]
    fn wrapper_diagnostic_guard_catches_lost_timeout_lines_without_grep_false_positives() {
        let raw = "src/timeout:12:match\n/usr/bin/timeout: sending signal TERM to command 'rg'\n";
        let lost_out = "src/timeout:12:match\n";
        assert_eq!(
            lost_wrapper_diagnostic_line(&["timeout"], raw, lost_out),
            Some("/usr/bin/timeout: sending signal TERM to command 'rg'")
        );
        // Une ligne de recherche `src/timeout:12:match` n'est pas un diagnostic de `timeout`.
        let grep_raw = "src/timeout:12:match\nsrc/other.rs:1:match\n";
        let grep_grouped = "2 matching lines in 2F:\n\n[file] src/timeout (1):\n    12: match\n";
        assert_eq!(
            lost_wrapper_diagnostic_line(&["timeout"], grep_raw, grep_grouped),
            None
        );
    }
}
