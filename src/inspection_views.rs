//! Explicit inspection commands for arbitrary producers and local manifests.
use anyhow::{Context, Result};
use regex::Regex;
use serde_json::{json, Value};
use std::{borrow::Cow, collections::BTreeMap, path::Path, sync::LazyLock};

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Mode {
    Raw,
    Errors,
    Tests,
    Summary,
}

/// Bilan d'AVA : `1 test failed`, `3 tests passed`, `2 known failures`, `1 test skipped`.
fn ava_total(text: &str) -> bool {
    let mut words = text.split_whitespace();
    words
        .next()
        .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
        && words
            .next()
            .is_some_and(|w| matches!(w, "test" | "tests" | "known" | "uncaught" | "unhandled"))
}

#[cfg(test)]
pub fn summarize(mode: Mode, raw: &str, exit: i32) -> String {
    summarize_view(mode, raw, exit).0
}

/// [`summarize_view`] for a capture whose first line is a decoding `notice` (non-UTF-8 bytes
/// shown escaped): the notice is always shown, right after the failure status, and never
/// counts as a retained diagnostic. Line selection and the token rule apply to `body` alone.
pub fn summarize_view_with_notice(
    mode: Mode,
    notice: &str,
    body: &str,
    exit: i32,
) -> (String, usize) {
    if matches!(mode, Mode::Raw) {
        return (format!("{notice}{body}"), 0);
    }
    let (view, omitted) = summarize_view(mode, body, exit);
    let status = format!("[FAIL] Command failed (exit code: {exit})\n");
    let view = match view.strip_prefix(status.as_str()) {
        Some(rest) if exit != 0 => format!("{status}{notice}{rest}"),
        _ => format!("{notice}{view}"),
    };
    (view, omitted)
}

/// The `err`, `test` or `summary` view of `raw`, and the number of raw lines it
/// omits behind `[+N lines omitted]` markers (zero when the complete output is returned).
pub fn summarize_view(mode: Mode, raw: &str, exit: i32) -> (String, usize) {
    if matches!(mode, Mode::Raw) {
        return (raw.into(), 0);
    }
    let lines: Vec<&str> = raw.lines().collect();
    let uncolored: Vec<Cow<'_, str>> = lines.iter().map(|line| strip_ansi(line)).collect();
    let git_graph = uncolored.iter().any(|line| {
        let content = strip_git_graph_prefix(line);
        content != line.as_ref() && (git_commit_header(content) || git_oneline(content))
    });
    // Decide on graph-free, colour-free text, while `lines` remains untouched
    // for the user-facing view and tee recovery.
    let plain: Vec<Cow<'_, str>> = if git_graph {
        uncolored
            .iter()
            .map(|line| Cow::Owned(strip_git_graph_prefix(line).to_owned()))
            .collect()
    } else {
        uncolored
    };
    let mut keep = vec![false; lines.len()];
    let traceback_start = plain.iter().position(|line| {
        line.trim_start()
            .starts_with("Traceback (most recent call last):")
    });
    if let Some(start) = traceback_start {
        // Keep every frame through the terminal exception (including chained
        // tracebacks), without treating unrelated progress after it as a frame.
        let end = plain
            .iter()
            .enumerate()
            .skip(start)
            .rev()
            .find_map(|(i, line)| python_exception_line(line).then_some(i));
        keep[start..=end.unwrap_or(lines.len() - 1)].fill(true);
    }
    for (i, line) in plain.iter().enumerate() {
        let lower = line.to_ascii_lowercase();
        let diagnostic = [
            "error",
            "fatal",
            "panic",
            "traceback",
            "exception",
            "fail",
            "denied",
            "expected",
            "received",
            "assert",
            "not found",
            "missing",
            "warning",
            "symbol:",
            "location:",
        ]
        .iter()
        .any(|word| lower.contains(word))
            || diagnostic_line_pattern(line)
            || diagnostic_marker(line)
            || file_location(line)
            || structured_fact(line)
            || line.trim_start().starts_with('^');
        let test_signal = diagnostic
            || [
                "assert",
                "expected",
                "received",
                "test result:",
                "tests:",
                "test suites:",
                "test files",
                "short test summary",
                "= failures =",
            ]
            .iter()
            .any(|word| lower.contains(word));
        let selected = match mode {
            Mode::Errors => diagnostic,
            Mode::Tests => test_signal,
            Mode::Summary => diagnostic || test_signal,
            Mode::Raw => false,
        };
        if selected {
            keep[i] = true;
            if i > 0 {
                keep[i - 1] = true;
            }
            if i + 1 < lines.len() {
                keep[i + 1] = true;
            }
            // Compilers place source and caret lines after the location.
            if (file_location(line) || line.trim_start().starts_with("File "))
                && i + 2 < lines.len()
            {
                keep[i + 2] = true;
            }
            // Git's fatal diagnostics can carry a short usage example.
            if lower.contains("fatal") {
                for slot in keep.iter_mut().take((i + 5).min(lines.len())).skip(i) {
                    *slot = true;
                }
            }
        }
    }
    // Git's commit identity and message form a block before the diff/stat.
    // Keep merge parents and message trailers even when dates or paths later
    // in the output happen to trigger the generic diagnostic rules.
    let mut in_commit = false;
    let mut in_stat_section = false;
    for (i, line) in plain.iter().enumerate() {
        if git_commit_header(line) {
            in_commit = true;
            in_stat_section = false;
        } else if in_commit && line.trim() == "---" {
            in_stat_section = true;
        } else if in_commit
            && (line.starts_with("diff --git ") || (in_stat_section && git_stat_boundary(line)))
        {
            in_commit = false;
            in_stat_section = false;
        }
        if in_commit || git_oneline(line) || git_commit_metadata(line) {
            keep[i] = true;
        }
    }
    // An HTTP response is a structured block: every field has the same
    // `name: value` shape, regardless of the field name or value type.
    let mut in_http_headers = false;
    for (i, line) in plain.iter().enumerate() {
        if http_status(line) {
            in_http_headers = true;
        } else if in_http_headers && line.trim().is_empty() {
            in_http_headers = false;
        } else if in_http_headers
            && (http_header(line) || line.starts_with(' ') || line.starts_with('\t'))
        {
            keep[i] = true;
        } else if in_http_headers {
            in_http_headers = false;
        }
    }
    // CTest follows its result heading with an indented list of test names.
    // Keep the entire list, including successes, until its blank terminator.
    let mut in_test_list = false;
    for (i, line) in plain.iter().enumerate() {
        if line.trim_start().starts_with("The following tests ") && line.ends_with(':') {
            keep[i] = true;
            in_test_list = true;
        } else if in_test_list && line.trim().is_empty() {
            in_test_list = false;
        } else if in_test_list && (line.starts_with(' ') || line.starts_with('\t')) {
            keep[i] = true;
        } else {
            in_test_list = false;
        }
    }
    // the reference tool's error stream keeps every indented continuation in an open
    // diagnostic block, including the first blank line. Its independently
    // recognizable frames can also reopen a block far from the first error.
    let mut in_block = false;
    let mut blanks = 0;
    for (i, line) in plain.iter().enumerate() {
        if diagnostic_line_pattern(line) {
            keep[i] = true;
            in_block = true;
            blanks = 0;
        } else if in_block && line.trim().is_empty() {
            blanks += 1;
            if blanks == 1 {
                keep[i] = true;
            } else {
                in_block = false;
            }
        } else if in_block && (line.starts_with(' ') || line.starts_with('\t')) {
            keep[i] = true;
            blanks = 0;
        } else {
            in_block = false;
        }
    }
    // A true numeric total can precede a long trailing log. Its syntax,
    // rather than its distance from the end, distinguishes it from progress.
    for i in 0..lines.len() {
        if numeric_summary(&plain[i]) {
            keep[i] = true;
        }
    }
    // A patch's metadata and final context lines are useful even when a
    // nearby --stat line has caused the rest of a long patch to be reduced.
    if plain.iter().any(|line| line.starts_with("diff --git ")) {
        for (i, line) in plain.iter().enumerate() {
            if git_patch_metadata(line) {
                keep[i] = true;
            }
        }
        for slot in keep.iter_mut().rev().take(2) {
            *slot = true;
        }
    }
    // Chunked HTTP output may end in trailers after the blank line that
    // closes its header block. Keep a bounded tail, including curl's final
    // chunk and trailer lines.
    if plain
        .iter()
        .any(|line| line.eq_ignore_ascii_case("Transfer-Encoding: chunked"))
    {
        for i in (0..lines.len()).rev().take(5) {
            if http_header(&plain[i]) || plain[i].trim() == "0" {
                keep[i] = true;
            }
        }
    }
    // Long Git machine listings are repetitive. the reference tool keeps their first five
    // records and last two; keep those records plus any intervening diagnostic.
    let machine_rows: Vec<usize> = plain
        .iter()
        .enumerate()
        .filter_map(|(i, line)| git_machine_fact(line).then_some(i))
        .collect();
    if machine_rows.len() > 20 {
        for &i in &machine_rows[5..machine_rows.len() - 2] {
            let lower = plain[i].to_ascii_lowercase();
            if !["error", "fail", "warn", "panic", "fatal"]
                .iter()
                .any(|word| lower.contains(word))
            {
                keep[i] = false;
            }
        }
    }
    // Long `git log --oneline` histories are lists. Retain the first five
    // and last two identities shown by the reference tool, plus diagnostic subjects.
    let oneline_rows: Vec<usize> = plain
        .iter()
        .enumerate()
        .filter_map(|(i, line)| git_oneline(line).then_some(i))
        .collect();
    if git_graph && oneline_rows.len() > 10 {
        for &i in &oneline_rows[5..oneline_rows.len() - 2] {
            let lower = plain[i].to_ascii_lowercase();
            if !["error", "fail", "warn", "panic", "fatal"]
                .iter()
                .any(|word| lower.contains(word))
            {
                keep[i] = false;
            }
        }
    }
    // On a long patch the reference tool shows its head and tail. Commit and stat lines
    // occur before the first `diff --git` and have already been selected.
    if let Some(patch_start) = plain
        .iter()
        .position(|line| line.starts_with("diff --git "))
    {
        if lines.len() > 20 {
            for (i, slot) in keep
                .iter_mut()
                .enumerate()
                .take(lines.len() - 2)
                .skip(patch_start)
            {
                if i >= 5 {
                    *slot = false;
                }
            }
        }
    }
    // AVA écrit chaque échec sur un bloc (`✘ [fail]: titre`, message, valeur obtenue, extrait de la
    // source) que seuls les voisins immédiats d'un mot-clé auraient sauvé : le bloc entier reste,
    // jusqu'au bilan (`1 test failed`).
    if matches!(mode, Mode::Summary | Mode::Tests) {
        let mut open = false;
        for (i, line) in plain.iter().enumerate() {
            let text = line.trim_start();
            if text.starts_with("✘ [fail]") || text.starts_with("✖ [fail]") {
                open = true;
            } else if open && ava_total(text) {
                open = false;
            }
            if open {
                keep[i] = true;
            }
        }
    }
    // La fin d'un script porte souvent son verdict (« release check passed ») : la dernière ligne
    // non vide ne tombe pas avec les lignes sans signal.
    if matches!(mode, Mode::Summary) {
        if let Some(i) = lines.iter().rposition(|line| !line.trim().is_empty()) {
            keep[i] = true;
        }
    }
    let mut selected_lines = Vec::new();
    let mut omitted = 0;
    let mut omitted_total = 0;
    let mut retained = false;
    for ((line, plain_line), selected) in lines.iter().zip(&plain).zip(keep) {
        if selected {
            if omitted > 0 {
                selected_lines.push(format!("[+{omitted} lines omitted]"));
                omitted = 0;
            }
            selected_lines.push((*line).to_string());
            retained |= !plain_line.trim().is_empty();
        } else {
            omitted += 1;
            omitted_total += 1;
        }
    }
    if omitted > 0 {
        selected_lines.push(format!("[+{omitted} lines omitted]"));
    }
    let candidate = selected_lines.join("\n");
    let short_http =
        lines.len() <= 20 && raw.len() <= 2048 && plain.iter().any(|line| http_status(line));
    // Markers alone are not a view: when no line with content is retained
    // (an unrecognised diagnostic), the complete output is returned.
    let (body, omitted_lines) = if short_http
        || !retained
        || crate::token_metrics::TokenCounts::measure(raw, &candidate).tokens_saved <= 0
    {
        (raw.to_owned(), 0)
    } else {
        (format!("{candidate}\n"), omitted_total)
    };
    let view = if exit != 0 {
        format!("[FAIL] Command failed (exit code: {exit})\n{body}")
    } else {
        body
    };
    (view, omitted_lines)
}

/// The process status already carries the exact exit code. A failed test
/// verdict in the view makes an extra textual status line redundant.
pub(crate) fn failure_verdict(output: &str) -> bool {
    static COUNT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b[1-9][0-9]*\s+(?:failed|errors?)\b").unwrap());
    output.lines().any(|line| {
        let line = line.trim_start();
        line.starts_with("[FAIL]")
            || line.starts_with("FAILURES")
            || line.starts_with("FAILED ")
            || line.starts_with("test result: FAILED")
            || (line.starts_with("sh:") || line.starts_with("bash:"))
                && line.contains(": not found")
            || COUNT.is_match(line)
    })
}

pub(crate) fn strip_ansi(line: &str) -> Cow<'_, str> {
    static ANSI: LazyLock<Regex> = LazyLock::new(|| {
        // CSI colour/cursor controls and OSC title/hyperlink controls.
        Regex::new(r"(?:\x1b(?:\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\))|\x{009b}[0-?]*[ -/]*[@-~])").unwrap()
    });
    ANSI.replace_all(line, "")
}

fn diagnostic_marker(line: &str) -> bool {
    // Tool prefixes, diagnostic annotations and process signals are common
    // across ecosystems. Keep these lines even when their wording has no
    // English "error" or "fail" substring.
    static MARKER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)
            ^\s*(?:
                (?:[\w.-]+\s+)?(?:err!|warn!|error:|warning:|fatal:|panic:|note:|hint:|help:|caused\s+by:|reason:)
                |(?:segmentation\s+fault|bus\s+error|illegal\s+instruction|floating\s+point\s+exception|aborted|core\s+dumped|killed)(?:\s|\(|$)
                |terminated[ \t]*$
                |(?:signal\s+\d+|signal\s+[a-z][\w-]*)(?:\s|$)
                |goroutine\s+\d+\s+\[[^]]+\]:
            )
        ").unwrap()
    });
    MARKER.is_match(line)
}

fn numeric_summary(line: &str) -> bool {
    static TOTAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?ix)
            \b(?:\d+\s+(?:tests?|files?|packages?|records?|jobs?|suites?|passed|failed|errors?|warnings?|skipped|ignored|compiled|processed|added)|
                 (?:total|found|finished|results?|summary|tests?\s+run)\s*[:=]?\s*\d+|
                 \d+(?:\.\d+)?%\s+tests?\s+passed|
                 total\s+test\s+time\s*(?:\([^)]*\))?\s*=\s*\d+)\b
        ").unwrap()
    });
    TOTAL.is_match(line)
}

fn diagnostic_line_pattern(line: &str) -> bool {
    static GENERIC: LazyLock<Regex> = LazyLock::new(|| {
        // Matches common diagnostic keywords across English, French, German, and Spanish.
        Regex::new(
            r"(?i)(?:error[\s:\[]|\berr\b|warning[\s:\[]|\bwarn\b|failed|failure|exception|panic|\bechec\b|\béchec\b|\berreur\b|\bavertissement\b|\bfehler\b|\bfallo\b)",
        )
        .unwrap()
    });
    static LOCATION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"^(?:\s*--> .*:\d+:\d+$|Traceback.*$|\s*File ".*", line \d+.*$|\s*at .*:\d+:\d+.*$|.*\.go:\d+:.*$)"#).unwrap()
    });
    GENERIC.is_match(line) || LOCATION.is_match(line)
}

fn structured_fact(line: &str) -> bool {
    static FACT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix)^(?:
            \s*[a-z][a-z0-9-]*:\s*\d+(?:\s|$) # numeric HTTP header
            |HTTP/\d(?:\.\d)?\s+\d{3}(?:\s|$) # HTTP status
            |\s*(?:mode\s+change|create\s+mode|delete\s+mode|rename|copy|rewrite)(?:\s|$) # git diff --summary
            |\s*Start\s+\d+\s*:           # CTest test start
            |\s*\d+/\d+\s+Test\s+\x23\d+: # CTest test result
            |\s*(?:not\s+ok|ok)(?:\s+\d+)?(?:\s|$) # TAP result, numbering optional
            |\s*Bail\s+out!(?:\s|$) # TAP abort
            |\s*\d+(?:\.\d+)?%\s+\S.*$ # git diff --dirstat
        )",
        )
        .unwrap()
    });
    FACT.is_match(line) || git_stat_row(line) || git_machine_fact(line)
}

fn git_machine_fact(line: &str) -> bool {
    static FACT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?x)^(?:
              (?:\d+|-)\t(?:\d+|-)\t\S.* # git diff --numstat
              |[A-Z][0-9]*\t\S.* # git diff --name-status
              |:{1,2}[0-7]{6}\s+[0-7]{6}\s+[0-9a-f]{7,64}\s+[0-9a-f]{7,64}\s+[A-Z][0-9]*\t\S.* # git diff --raw
            )$",
        )
        .unwrap()
    });
    FACT.is_match(line)
}

fn git_stat_row(line: &str) -> bool {
    // A Git path may itself contain '|'. The separator is the last " | ".
    line.rsplit_once(" | ")
        .is_some_and(|(path, _value)| !path.trim().is_empty())
}

fn git_stat_boundary(line: &str) -> bool {
    line.rsplit_once(" | ").is_some_and(|(path, value)| {
        !path.trim().is_empty()
            && (value.trim_start().starts_with("Bin ")
                || value.trim_start().starts_with("Unmerged")
                || value
                    .trim_start()
                    .starts_with(|ch: char| ch.is_ascii_digit()))
    })
}

fn strip_git_graph_prefix(line: &str) -> &str {
    static PREFIX: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[|*/\\_ .-]*[|*/\\_][|*/\\_.-]* +").unwrap());
    PREFIX
        .find(line)
        .map_or(line, |matched| &line[matched.end()..])
}

fn git_commit_header(line: &str) -> bool {
    static HEADER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^commit [0-9a-fA-F]{4,64}(?: \([^\r\n]*\))?$").unwrap());
    HEADER.is_match(line)
}

fn git_commit_metadata(line: &str) -> bool {
    static FIELD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:Merge|Author|AuthorDate|Commit|CommitDate|Date):\s+\S.*$").unwrap()
    });
    FIELD.is_match(line)
}

fn git_oneline(line: &str) -> bool {
    static ONELINE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[0-9a-fA-F]{4,64}\s+(?:\([^\r\n]*\)\s+)?\S.*$").unwrap());
    ONELINE.is_match(line)
}

fn git_patch_metadata(line: &str) -> bool {
    static META: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:diff --git |(?:dis)?similarity index |index [0-9a-fA-F]|old mode |new mode |new file mode |deleted file mode |rename from |rename to |copy from |copy to |--- |\+\+\+ |@@)").unwrap()
    });
    META.is_match(line)
}

fn http_status(line: &str) -> bool {
    static STATUS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^HTTP/\d(?:\.\d)?\s+\d{3}(?:\s|$)").unwrap());
    STATUS.is_match(line)
}

fn http_header(line: &str) -> bool {
    static HEADER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[!#$%&'*+.^_`|~0-9A-Za-z-]+:.*$").unwrap());
    HEADER.is_match(line)
}

fn python_exception_line(line: &str) -> bool {
    static EXCEPTION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[A-Za-z_][\w.]*(?:Error|Exception|Warning|Interrupt|Exit):(?:\s|$)").unwrap()
    });
    EXCEPTION.is_match(line)
}

fn file_location(line: &str) -> bool {
    let bytes = line.as_bytes();
    bytes.windows(2).enumerate().any(|(i, pair)| {
        pair[0] == b':' && pair[1].is_ascii_digit() && i > 0 && bytes[i - 1] != b'/'
    })
}

pub fn json_schema(raw: &str) -> Result<String> {
    fn schema(v: &Value) -> Value {
        match v {
            Value::Object(map) => {
                Value::Object(map.iter().map(|(k, v)| (k.clone(), schema(v))).collect())
            }
            Value::Array(items) => {
                let mut types = Vec::new();
                for item in items {
                    let s = schema(item);
                    if !types.contains(&s) {
                        types.push(s);
                    }
                }
                json!({"length":items.len(),"items":types})
            }
            Value::Null => json!("null"),
            Value::Bool(_) => json!("boolean"),
            Value::Number(_) => json!("number"),
            Value::String(_) => json!("string"),
        }
    }
    let value: Value = serde_json::from_str(raw).context("invalid JSON input")?;
    Ok(format!(
        "JSON schema (values in tee):\n{}\n",
        serde_json::to_string(&schema(&value))?
    ))
}

pub fn dependencies(path: &Path) -> Result<String> {
    let files = if path.is_file() {
        vec![path.to_path_buf()]
    } else {
        [
            "Cargo.toml",
            "package.json",
            "requirements.txt",
            "pyproject.toml",
        ]
        .iter()
        .map(|p| path.join(p))
        .filter(|p| p.is_file())
        .collect()
    };
    anyhow::ensure!(!files.is_empty(), "no supported dependency manifest found");
    let mut out = String::new();
    for file in files {
        let raw = std::fs::read_to_string(&file)?;
        out.push_str(&format!(
            "{}\n",
            file.file_name().unwrap().to_string_lossy()
        ));
        match file.file_name().and_then(|s| s.to_str()).unwrap_or("") {
            "package.json" => {
                let value: Value = serde_json::from_str(&raw)?;
                for group in [
                    "dependencies",
                    "devDependencies",
                    "peerDependencies",
                    "optionalDependencies",
                ] {
                    if let Some(deps) = value[group].as_object() {
                        for (name, version) in deps {
                            out.push_str(&format!("  {group}: {name} {version}\n"));
                        }
                    }
                }
            }
            "requirements.txt" => {
                for line in raw
                    .lines()
                    .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
                {
                    out.push_str(&format!("  {line}\n"));
                }
            }
            _ => {
                let value: toml::Value = toml::from_str(&raw)?;
                fn visit(value: &toml::Value, prefix: &str, out: &mut String) {
                    if let Some(table) = value.as_table() {
                        for (key, value) in table {
                            let path = if prefix.is_empty() {
                                key.clone()
                            } else {
                                format!("{prefix}.{key}")
                            };
                            if key.ends_with("dependencies") || key == "optional-dependencies" {
                                out.push_str(&format!("  {path}: {value}\n"));
                            } else {
                                visit(value, &path, out);
                            }
                        }
                    }
                }
                visit(&value, "", &mut out);
            }
        }
    }
    Ok(out)
}

pub fn environment(
    vars: impl IntoIterator<Item = (String, String)>,
    filter: Option<&str>,
) -> String {
    let sorted: BTreeMap<_, _> = vars.into_iter().collect();
    let mut out = String::new();
    for (key, value) in sorted {
        if filter.is_some_and(|s| !key.contains(s)) {
            continue;
        }
        let upper = key.to_ascii_uppercase();
        let secret = [
            "TOKEN",
            "SECRET",
            "PASSWORD",
            "PASSWD",
            "KEY",
            "CREDENTIAL",
            "AUTH",
            "COOKIE",
        ]
        .iter()
        .any(|s| upper.contains(s))
            || upper
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|part| part == "PASS")
            || upper.contains("PASSPHRASE")
            || value.contains("://") && value.contains('@');
        let value = if secret {
            "[redacted]".into()
        } else if value.chars().count() > 120 {
            value.chars().take(117).collect::<String>() + "..."
        } else {
            value
        };
        out.push_str(&format!(
            "{key}={}\n",
            value.replace('\n', "\\n").replace('\r', "\\r")
        ));
    }
    out
}
// Only unambiguous, single-file line counts; byte counts and multi-file headers
// must keep their original command semantics.
pub fn head_read(command: &[String]) -> Option<(String, usize)> {
    if command.first().map(String::as_str) != Some("head") {
        return None;
    }
    match &command[1..] {
        [flag, n, file] if flag == "-n" && !file.starts_with('-') => {
            Some((file.clone(), n.parse().ok()?))
        }
        [flag, file] if flag.starts_with('-') && !file.starts_with('-') => {
            Some((file.clone(), flag[1..].parse().ok()?))
        }
        [file] if !file.starts_with('-') => Some((file.clone(), 10)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn environment_never_prints_credentials() {
        let out = environment(
            [
                ("API_TOKEN".into(), "secret value".into()),
                ("DATABASE_URL".into(), "postgres://user:password@db".into()),
                ("LANG".into(), "C".into()),
                ("DB_PASS".into(), "hidden".into()),
                ("PASS".into(), "hidden too".into()),
            ],
            None,
        );
        assert_eq!(
            out,
            "API_TOKEN=[redacted]\nDATABASE_URL=[redacted]\nDB_PASS=[redacted]\nLANG=C\nPASS=[redacted]\n"
        );
    }
    #[test]
    fn reduced_inspections_mark_every_omission_and_failure_status() {
        let raw = format!(
            "{}error: broken\ncontext\n{}test result: FAILED\n",
            "ordinary progress\n".repeat(30),
            "more progress\n".repeat(30)
        );
        for mode in [Mode::Errors, Mode::Tests, Mode::Summary] {
            let out = summarize(mode, &raw, 7);
            assert!(
                out.starts_with("[FAIL] Command failed (exit code: 7)"),
                "{out}"
            );
            assert!(out.contains(" lines omitted]"), "{out}");
        }
    }
    #[test]
    fn unrecognised_output_falls_back_to_complete_output_not_markers_alone() {
        let numbers = (1..=40).map(|n| format!("{n}\n")).collect::<String>();
        for (raw, exit) in [
            (
                "the flux capacitor is misaligned and the warp core is offline\n\
                 please rotate the dilithium crystals before retrying\n",
                2,
            ),
            (numbers.as_str(), 3),
            (numbers.as_str(), 0),
        ] {
            for mode in [Mode::Errors, Mode::Tests] {
                let expected = if exit == 0 {
                    raw.to_string()
                } else {
                    format!("[FAIL] Command failed (exit code: {exit})\n{raw}")
                };
                assert_eq!(summarize(mode, raw, exit), expected);
                assert_eq!(summarize_view(mode, raw, exit).1, 0);
            }
        }
    }
    #[test]
    fn reduced_view_counts_the_lines_its_markers_announce() {
        let raw = format!(
            "{}error: broken\ncontext\n{}test result: FAILED\n",
            "ordinary progress\n".repeat(30),
            "more progress\n".repeat(30)
        );
        for mode in [Mode::Errors, Mode::Tests, Mode::Summary] {
            let (out, omitted) = summarize_view(mode, &raw, 7);
            let announced: usize = out
                .lines()
                .filter_map(|line| {
                    line.strip_prefix("[+")?
                        .strip_suffix(" lines omitted]")?
                        .parse::<usize>()
                        .ok()
                })
                .sum();
            assert!(omitted > 0, "{out}");
            assert_eq!(omitted, announced, "{out}");
            let shown = out.lines().count() - 1 - out.matches(" lines omitted]").count();
            assert_eq!(shown + omitted, raw.lines().count(), "{out}");
        }
    }
    #[test]
    fn generic_failure_keeps_its_paragraph_and_status() {
        let raw="progress successful\n\nERROR invoice failed\nExpected 42, got 43\n\ncompleted progress\n";
        let out = summarize(Mode::Errors, raw, 7);
        assert!(out.contains("Expected 42, got 43"));
        assert!(out.starts_with("[FAIL] Command failed (exit code: 7)"));
        assert_eq!(
            summarize(Mode::Errors, "unusual diagnostic", 7),
            "[FAIL] Command failed (exit code: 7)\nunusual diagnostic"
        );
    }
    #[test]
    fn failed_test_verdict_includes_process_exit_code() {
        for raw in [
            "Pytest: 0 passed, 1 failed\nFailures:\n1. [FAIL] invoice\n",
            "test result: FAILED. 0 passed; 1 failed; 0 ignored\n",
            "Tests: 1 failed, 2 passed, 3 total\n",
            "sh: 1: hereby: not found\n",
        ] {
            assert!(failure_verdict(raw));
            assert_eq!(
                summarize(Mode::Tests, raw, 1),
                format!("[FAIL] Command failed (exit code: 1)\n{raw}")
            );
        }
        assert!(!failure_verdict("Tests: 0 failed, 2 passed\n"));
        assert!(summarize(Mode::Tests, "all tests passed\n", 3)
            .starts_with("[FAIL] Command failed (exit code: 3)"));
    }
    #[test]
    fn generic_errors_keep_source_carets_and_full_traceback() {
        let traceback = "noise\nTraceback (most recent call last):\n  File \"app.py\", line 8, in a\n    a()\n  File \"app.py\", line 5, in b\n    return c()\n  File \"app.py\", line 2, in c\n    raise ValueError('deep boom')\nValueError: deep boom\n";
        let view = summarize(Mode::Errors, traceback, 1);
        for line in [
            "    a()",
            "    return c()",
            "    raise ValueError('deep boom')",
            "ValueError: deep boom",
        ] {
            assert!(view.contains(line), "missing traceback line: {line}");
        }
        let syntax = "noise\n  File \"bad.py\", line 1\n    def broken(:\n               ^\nSyntaxError: invalid syntax\n";
        let view = summarize(Mode::Errors, syntax, 1);
        assert!(view.contains("    def broken(:"));
        assert!(view.contains("               ^"));
    }
    #[test]
    fn generic_errors_keep_missing_header_and_compiler_details() {
        let raw = "progress\nerror: first problem\nat step compile\nmissing header stdio.h\n12 files checked\n";
        assert!(summarize(Mode::Errors, raw, 1).contains("missing header stdio.h"));
        let java = "Bad.java:1: error: cannot find symbol\n  int x = missing;\n          ^\n  symbol:   variable missing\n  location: class Bad\n1 error\n";
        let view = summarize(Mode::Errors, java, 1);
        for line in [
            "          ^",
            "symbol:   variable missing",
            "location: class Bad",
        ] {
            assert!(view.contains(line), "missing compiler detail: {line}");
        }
    }
    #[test]
    fn generic_views_keep_prefixed_diagnostics_signals_and_distant_advice() {
        let noise = "progress step\n".repeat(30);
        for (line, exit) in [
            ("npm ERR! code ELIFECYCLE", 1),
            ("yarn WARN! deprecated package", 0),
            ("Segmentation fault (core dumped)", 139),
            ("Bus error (core dumped)", 135),
            ("Illegal instruction (core dumped)", 132),
            ("note: this binding is intentionally distant", 0),
            ("hint: inspect the dependency graph", 1),
            ("help: consider changing this to a borrow", 1),
            ("Caused by: inaccessible registry", 1),
            ("goroutine 1 [running]:", 2),
        ] {
            let raw = format!("{noise}{line}\n{noise}done\n");
            for mode in [Mode::Errors, Mode::Tests, Mode::Summary] {
                let out = summarize(mode, &raw, exit);
                assert!(out.contains(line), "lost {line}");
                if exit != 0 {
                    assert!(out.starts_with(&format!("[FAIL] Command failed (exit code: {exit})")));
                }
            }
        }
    }
    #[test]
    fn terminated_process_is_kept_between_distant_diagnostics() {
        let noise = "progress step\n".repeat(30);
        let raw = format!("error: first\n{noise}Terminated\n{noise}error: last\n");
        for mode in [Mode::Errors, Mode::Tests, Mode::Summary] {
            let view = summarize(mode, &raw, 143);
            assert!(view.lines().any(|line| line == "Terminated"), "{view}");
        }
        assert!(!super::diagnostic_marker("Terminated connection normally"));
    }

    /// Sortie réelle d'AVA (recette du 08/10/2026) : un test en échec.
    const AVA_FAILURE: &str = include_str!("../tests/fixtures/ava_failure.txt");

    #[test]
    fn an_ava_failure_block_keeps_its_assertion_value_and_source_line() {
        let view = summarize(Mode::Summary, AVA_FAILURE, 1);
        for fact in [
            "✘ [fail]: main",
            "test.js:14",
            "14:   t.false(isPlainObject({}));",
            "15:   t.true(isPlainObject({foo: true}));",
            "Value is not `false`:",
            "  true",
            "1 test failed",
        ] {
            assert!(view.contains(fact), "manque {fact:?} dans\n{view}");
        }
    }
    #[test]
    fn final_totals_do_not_pull_in_numbered_progress() {
        let raw = format!(
            "warning: check configuration\n{}12 files checked\n",
            (1..=30)
                .map(|n| format!("progress phase {n}: preparing files\n"))
                .collect::<String>()
        );
        let out = summarize(Mode::Summary, &raw, 0);
        assert!(out.contains("warning: check configuration"));
        assert!(out.contains("12 files checked"));
        assert!(!out.contains("progress phase 30:"));
    }
    #[test]
    fn traceback_stops_at_last_exception_and_keeps_chained_frames() {
        let raw = format!(
            "Traceback (most recent call last):\n  File \"a.py\", line 1, in a\n    b()\nValueError: root\n\nDuring handling of the above exception, another exception occurred:\n\nTraceback (most recent call last):\n  File \"a.py\", line 5, in b\n    raise RuntimeError('wrap')\nRuntimeError: wrap\n{}",
            "progress after crash\n".repeat(30)
        );
        let out = summarize(Mode::Errors, &raw, 1);
        assert!(out.contains("ValueError: root"));
        assert!(out.contains("RuntimeError: wrap"));
        assert!(out.contains("    b()"));
        assert_eq!(out.matches("progress after crash").count(), 1);
    }
    #[test]
    fn generic_views_keep_locations_test_totals_file_stats_and_numeric_headers() {
        let noise = "progress phase\n".repeat(25);
        for (line, mode) in [
            ("  File \"bad.py\", line 17, in <module>", Mode::Errors),
            ("100% tests passed, 0 tests failed out of 1", Mode::Tests),
            ("Total Test time (real) =   0.12 sec", Mode::Summary),
            (" tracked.txt | 2 +-", Mode::Summary),
            (" logo.png | Bin 1234 -> 5678 bytes", Mode::Summary),
            ("Content-Length: 31", Mode::Summary),
            ("1/2 Test #1: alpha ... Passed", Mode::Summary),
            ("not ok 2 - total", Mode::Tests),
            ("23 records processed", Mode::Summary),
        ] {
            let raw = format!("{noise}{line}\n{noise}");
            assert!(summarize(mode, &raw, 0).contains(line), "lost {line}");
        }
    }
    #[test]
    fn git_stat_keeps_any_value_after_a_path() {
        let noise = "progress phase\n".repeat(25);
        for line in [
            " conflict.txt | Unmerged",
            " old name.txt => new name.txt | 0",
            " {old => new}/logo.png | Bin 12 -> 8 bytes",
            " module | Submodule abcd..efgh",
            " mode change.txt | Mode 100644 => 100755",
            " path with spaces.txt | arbitrary future status",
            " a|b.txt | 2 +-",
            " dir | with | pipes.txt | Unmerged",
        ] {
            let raw = format!("{noise}{line}\n0 files changed\n{noise}");
            assert!(
                summarize(Mode::Summary, &raw, 0).contains(line),
                "lost {line}"
            );
        }
    }
    #[test]
    fn http_headers_use_field_shape_within_response() {
        let raw = format!(
            "HTTP/2 200\nTransfer-Encoding: chunked\nETag: abc-123\nX-Trace-Id: 42a\n\n{}",
            "progress phase\n".repeat(30)
        );
        let out = summarize(Mode::Summary, &raw, 0);
        assert!(out.contains("Transfer-Encoding: chunked"));
        assert!(out.contains("ETag: abc-123"));
        assert!(out.contains("X-Trace-Id: 42a"));
        assert!(!out.contains("progress phase\nprogress phase\nprogress phase"));
    }
    #[test]
    fn http_headers_keep_empty_values_token_names_and_folds() {
        let raw = format!(
            "HTTP/1.1 200 OK\nContent-Type: text/plain\nX-Request-Id:\nX_Request_Id: abc\nX-Long: hello\n world\nETag: \"abc-123\"\n\n{}",
            "progress phase\n".repeat(30)
        );
        let out = summarize(Mode::Summary, &raw, 0);
        for expected in [
            "X-Request-Id:",
            "X_Request_Id: abc",
            " world",
            "ETag: \"abc-123\"",
        ] {
            assert!(out.contains(expected), "lost {expected}");
        }
    }
    #[test]
    fn git_summary_and_unnumbered_tap_lines_survive_distant_noise() {
        let noise = "progress phase\n".repeat(30);
        for line in [
            " mode change 100755 => 100644 executable file.sh",
            " create mode 100644 new name.txt",
            " delete mode 100644 old name.txt",
            " rename {old => new}/logo.png (100%)",
            " copy old.txt => copy.txt (100%)",
            "ok - bare result",
            "not ok - bare mismatch",
            "Bail out! parser died",
        ] {
            let raw = format!("{noise}{line}\n{noise}");
            assert!(
                summarize(Mode::Summary, &raw, 1).contains(line),
                "lost {line}"
            );
        }
    }
    #[test]
    fn git_machine_formats_and_ctest_result_list_survive_distant_noise() {
        let noise = "progress phase\n".repeat(30);
        for line in [
            "2\t1\ta|b.txt",
            "-\t-\tlogo image.bin",
            "R100\told name.txt\tnew name.txt",
            ":100644 100644 1234567 89abcde M\ta|b.txt",
            "  12.5% bulk/dir 1/",
        ] {
            let raw = format!("{noise}{line}\n{noise}");
            assert!(
                summarize(Mode::Summary, &raw, 0).contains(line),
                "lost {line}"
            );
        }
        let raw = format!("The following tests passed:\n\tPass\n\tAnother test\n\n{noise}");
        let out = summarize(Mode::Tests, &raw, 0);
        assert!(out.contains("\tPass"));
        assert!(out.contains("\tAnother test"));
    }
    #[test]
    fn long_git_machine_listing_keeps_head_tail_and_middle_diagnostic() {
        let raw = (0..30)
            .map(|n| {
                if n == 15 {
                    "1\t1\tbulk/error-file.txt\n".to_owned()
                } else {
                    format!("1\t1\tbulk/file {n}.txt\n")
                }
            })
            .collect::<String>();
        let out = summarize(Mode::Summary, &raw, 0);
        for path in [
            "file 0.txt",
            "file 4.txt",
            "error-file.txt",
            "file 28.txt",
            "file 29.txt",
        ] {
            assert!(out.contains(path), "lost {path}");
        }
        assert!(!out.contains("file 20.txt"));
    }
    #[test]
    fn git_commit_identity_merge_parents_and_message_trailer_survive_stat() {
        let raw = format!(
            "commit 0123456789abcdef (HEAD -> main, tag: v1)\nMerge: abcdef1 1234567\nAuthor: A <a@example.com>\nDate: Mon Oct 5 14:05:50 2026 +0200\n\n    Merge the branch\n\n    Co-Authored-By: B <b@example.com>\n\n---\n file.txt | 2 +-\n 1 file changed\n{}",
            "progress phase\n".repeat(30)
        );
        let out = summarize(Mode::Summary, &raw, 0);
        for expected in [
            "commit 0123456789abcdef (HEAD -> main, tag: v1)",
            "Merge: abcdef1 1234567",
            "Author: A <a@example.com>",
            "Date: Mon Oct 5 14:05:50 2026 +0200",
            "    Merge the branch",
            "    Co-Authored-By: B <b@example.com>",
            "file.txt | 2 +-",
        ] {
            assert!(out.contains(expected), "lost {expected}");
        }
    }
    #[test]
    fn git_oneline_short_sha_and_decoration_survive_long_history() {
        let raw = (0..30)
            .map(|i| {
                format!(
                    "{:08x} (tag: release-{i}) Subject {i}\n",
                    i + 0xabcde000_u32
                )
            })
            .collect::<String>();
        let out = summarize(Mode::Summary, &raw, 0);
        assert!(out.contains("abcde000 (tag: release-0) Subject 0"));
        assert!(out.contains("abcde01d (tag: release-29) Subject 29"));
    }
    #[test]
    fn git_graph_prefixes_keep_commit_identity_and_message_with_pipe() {
        for (prefix, expected) in [
            ("* ", "commit 5262"),
            ("| ", "Author: A"),
            ("|\\  ", "Merge: abcdef1 1234567"),
            ("/ ", "Date: Mon Oct 5"),
            ("* | ", "commit abcdef1"),
            ("*-------.   ", "commit abcdef1234567"),
        ] {
            assert!(strip_git_graph_prefix(&format!("{prefix}{expected}")).starts_with(expected));
        }
        let raw = format!(
            "* commit 5262 (HEAD -> main)\n| Merge: abcdef1 1234567\n| Author: A <a@example.com>\n| Date: Mon Oct 5 14:05:50 2026 +0200\n|\n|     fix | the parser\n|     Co-Authored-By: B <b@example.com>\n|\n| ---\n| file.txt | 2 +-\n| 1 file changed\n{}",
            "progress phase\n".repeat(30)
        );
        let out = summarize(Mode::Summary, &raw, 0);
        for expected in [
            "* commit 5262 (HEAD -> main)",
            "| Merge: abcdef1 1234567",
            "|     fix | the parser",
            "|     Co-Authored-By: B <b@example.com>",
            "| file.txt | 2 +-",
        ] {
            assert!(out.contains(expected), "lost {expected}");
        }
    }
    #[test]
    fn long_git_graph_oneline_keeps_head_tail_and_original_prefixes() {
        let raw = (0..30)
            .map(|i| {
                format!(
                    "| * {:08x} (tag: release-{i}) Subject {i}\n",
                    i + 0xabcde000_u32
                )
            })
            .collect::<String>();
        let out = summarize(Mode::Summary, &raw, 0);
        assert!(out.contains("| * abcde000 (tag: release-0) Subject 0"));
        assert!(out.contains("| * abcde01d (tag: release-29) Subject 29"));
        assert!(!out.contains("Subject 20"));
    }
    #[test]
    fn short_http_response_keeps_its_body() {
        let raw = "HTTP/1.1 200 OK\nContent-Length: 5\n\nhello\n";
        assert_eq!(summarize(Mode::Summary, raw, 0), raw);
    }
    #[test]
    fn patch_metadata_tail_and_chunked_trailers_survive_reduction() {
        let noise = "body line\n".repeat(30);
        let patch = format!(
            "file.txt | 80 +-\ndiff --git a/file.txt b/file.txt\nindex abcdef1..1234567 100644\ndissimilarity index 100%\n--- a/file.txt\n+++ b/file.txt\n@@ -1,2 +1,2 @@\n{noise}+last added line\n+final added line\n"
        );
        let out = summarize(Mode::Summary, &patch, 0);
        for expected in [
            "dissimilarity index 100%",
            "diff --git",
            "+last added line",
            "+final added line",
        ] {
            assert!(out.contains(expected), "lost {expected}");
        }
        let http = format!(
            "HTTP/1.1 200 OK\nTransfer-Encoding: chunked\n\n{noise}helloX-Checksum: abc\n0\n"
        );
        assert!(summarize(Mode::Summary, &http, 0).contains("helloX-Checksum: abc"));
    }
    #[test]
    fn ansi_decoration_does_not_change_diagnostic_or_fact_selection() {
        let noise = "progress phase\n".repeat(25);
        for (line, fact, mode) in [
            (
                "\x1b[0;32m100% tests passed\x1b[0;0m out of 1",
                "100% tests passed out of 1",
                Mode::Tests,
            ),
            (
                "\x1b[33m logo.png | Bin 1234 -> 5678 bytes\x1b[0m",
                " logo.png | Bin 1234 -> 5678 bytes",
                Mode::Summary,
            ),
            (
                "\x1b[31m  File \"bad.py\", line 7\x1b[0m",
                "  File \"bad.py\", line 7",
                Mode::Errors,
            ),
            (
                "\x1b[33mContent-Length: 31\x1b[0m",
                "Content-Length: 31",
                Mode::Summary,
            ),
            (
                "\x1b[33mwarning: unused value\x1b[0m",
                "warning: unused value",
                Mode::Errors,
            ),
        ] {
            let raw = format!("{noise}{line}\n{noise}");
            let shown = summarize(mode, &raw, 0);
            assert!(strip_ansi(&shown).contains(fact), "lost {fact}");
        }
    }
    #[test]
    fn small_error_block_falls_back_to_complete_output_when_marker_costs_more() {
        let raw = format!(
            "error: invalid value\n{}\n  help: inspect it\n\n\n  unrelated tail\n",
            "  context without a keyword\n".repeat(8)
        );
        let out = summarize(Mode::Errors, &raw, 1);
        assert_eq!(out, format!("[FAIL] Command failed (exit code: 1)\n{raw}"));
    }
    #[test]
    fn generic_error_blocks_keep_indented_continuations_until_second_blank() {
        let raw = format!(
            "error: invalid value\n{}\n  help: inspect it\n\n\n{}",
            "  context without a keyword\n".repeat(8),
            "  unrelated tail\n".repeat(20)
        );
        let out = summarize(Mode::Errors, &raw, 1);
        assert!(out.contains("  help: inspect it"));
        assert!(out.contains("  context without a keyword"));
        assert!(!out.contains("  unrelated tail"));
    }
    #[test]
    fn schema_has_every_heterogeneous_variant() {
        let out = json_schema(r#"{"items":[{"a":1},{"b":true},null]}"#).unwrap();
        assert!(out.contains("number"));
        assert!(out.contains("boolean"));
        assert!(out.contains("null"));
        assert!(out.contains("\"length\":3"));
    }

    #[test]
    fn generic_summary_keeps_non_english_diagnostics() {
        let mut raw = String::new();
        for i in 0..300 {
            raw.push_str(&format!("ok   doc{i}.pdf  ouverture 12ms rendu 30ms\n"));
        }
        raw.push_str("first line\n");
        let base = raw.clone();

        let raw_without = format!("{base}last line\n");
        let expected_without = summarize(Mode::Summary, &raw_without, 0);

        for case in [
            "doc90.pdf rendu echec",
            "doc90.pdf rendu échec",
            "doc90.pdf erreur de rendu",
            "doc90.pdf Fehler beim Rendern",
            "doc90.pdf rendu failed",
            "doc90.pdf un avertissement",
            "doc90.pdf fallo en el sistema",
        ] {
            let raw_with = format!("{base}{case}\nlast line\n");
            let result = summarize(Mode::Summary, &raw_with, 0);
            assert!(result.contains(case), "lost diagnostic: {case}");
        }

        assert_eq!(expected_without, summarize(Mode::Summary, &raw_without, 0));
    }
}
