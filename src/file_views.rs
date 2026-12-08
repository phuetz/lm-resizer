//! Text-only filesystem views. Every displayed name and match is a source slice.
use std::sync::LazyLock;

enum Entry<'a> {
    Path(&'a str),
    Hit { number: &'a str, text: &'a str },
}
struct Record<'a> {
    group: &'a str,
    entry: Entry<'a>,
}

// Historic loss checks showed that the former limit of ten hid useful matches
// and file names even on modest outputs. Keep a bound for very large listings.
const RECORDS_PER_GROUP: usize = 200;
const PATH_GROUPS: usize = 200;
static SEARCH_ROW: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"^(.+?):([0-9]+):(.*)$").unwrap());

/// Whether the grouped path renderer's own limits discard any records.
pub(crate) fn paths_omit_records(raw: &str) -> bool {
    let mut groups = std::collections::HashMap::<&str, usize>::new();
    for path in raw.lines().filter(|line| !line.is_empty()) {
        if path.contains('\0') || path.starts_with("find:") || path == "[stderr]" {
            return false; // paths() returns the raw input for these layouts.
        }
        let group = path.rsplit_once('/').map_or(".", |(group, _)| group);
        *groups.entry(group).or_default() += 1;
    }
    groups.len() > PATH_GROUPS || groups.values().any(|count| *count > RECORDS_PER_GROUP)
}

/// Whether the search renderer removes a diagnostic boundary or exceeds its
/// per-file record limit; rearranging a path and line number is not an omission.
pub(crate) fn search_omits_records(raw: &str) -> bool {
    let mut groups = std::collections::HashMap::<&str, usize>::new();
    for line in raw.lines().filter(|line| !line.is_empty()) {
        if line == "[stderr]"
            || (line.starts_with("grep: ") && line.ends_with(": binary file matches"))
        {
            return true;
        }
        let Some(captures) = SEARCH_ROW.captures(line) else {
            return false; // search() returns the raw input for unknown layouts.
        };
        let path = captures.get(1).expect("path capture").as_str();
        let text = captures.get(3).expect("text capture").as_str();
        if SEARCH_ROW.is_match(text) || path.chars().all(|c| c.is_ascii_digit()) {
            return false;
        }
        *groups.entry(path).or_default() += 1;
    }
    groups.values().any(|count| *count > RECORDS_PER_GROUP)
}

// Stable sorting of a flat record stream preserves occurrence order inside
// each group. Both filesystem presentations share this layout, not a parser.
fn grouped_page(mut records: Vec<Record<'_>>, search: bool) -> String {
    records.sort_by_key(|record| record.group);
    let groups: Vec<_> = records.chunk_by(|a, b| a.group == b.group).collect();
    let mut fragments = vec![if search {
        format!(
            "{} matching line{} in {}F:\n\n",
            records.len(),
            if records.len() == 1 { "" } else { "s" },
            groups.len()
        )
    } else {
        format!("{} files in {} dirs:\n\n", records.len(), groups.len())
    }];
    let limit = if search { groups.len() } else { PATH_GROUPS };
    for group in &groups[..groups.len().min(limit)] {
        let name = group[0].group;
        fragments.push(if search {
            format!("[file] {name} ({}):\n", group.len())
        } else {
            format!("{name}/  ({})\n", group.len())
        });
        let (page, remaining) = group.split_at(group.len().min(RECORDS_PER_GROUP));
        fragments.extend(page.iter().map(|record| match record.entry {
            Entry::Path(name) => format!("  {name}\n"),
            Entry::Hit { number, text } => format!("  {number:>4}: {text}\n"),
        }));
        match (remaining.len(), search) {
            (0, false) => {}
            (0, true) => fragments.push("\n".into()),
            (n, false) => fragments.push(format!("  +{n}\n")),
            (n, true) => fragments.push(format!("  +{n} lines omitted\n\n")),
        }
    }
    if groups.len() > limit {
        fragments.push(format!("\n+{} more dirs\n", groups.len() - limit));
    }
    fragments.concat()
}

pub fn search(raw: &str) -> String {
    let parsed: Option<Vec<Record<'_>>> = raw
        .lines()
        .filter(|s| {
            !s.is_empty()
                && *s != "[stderr]"
                && !(s.starts_with("grep: ") && s.ends_with(": binary file matches"))
        })
        .map(|line| {
            let captures = SEARCH_ROW.captures(line)?;
            let (path, number, text) = (
                captures.get(1)?.as_str(),
                captures.get(2)?.as_str(),
                captures.get(3)?.as_str(),
            );
            if SEARCH_ROW.is_match(text) || path.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            Some(Record {
                group: path,
                entry: Entry::Hit { number, text },
            })
        })
        .collect();
    match parsed {
        Some(records) if !records.is_empty() => {
            let count = records.len();
            let view = grouped_page(records, true);
            if count < 3 {
                return view;
            }
            let (view, restored) =
                lm_resizer_core::transforms::diagnostic_gate::reinject_lost_failure_lines(
                    raw, &view,
                );
            if restored == 0 || view.len() < raw.len() {
                view
            } else {
                raw.into()
            }
        }
        _ => raw.into(),
    }
}

pub fn paths(raw: &str) -> String {
    let parsed: Option<Vec<Record<'_>>> = raw
        .lines()
        .filter(|s| !s.is_empty())
        .map(|path| {
            if path.contains('\0') || path.starts_with("find:") || path == "[stderr]" {
                return None;
            }
            let (group, name) = path.rsplit_once('/').unwrap_or((".", path));
            Some(Record {
                group,
                entry: Entry::Path(name),
            })
        })
        .collect();
    match parsed {
        Some(records) if !records.is_empty() => {
            let view = grouped_page(records, false);
            if view.len() < raw.len() {
                view
            } else {
                raw.into()
            }
        }
        _ => raw.into(),
    }
}

pub fn tree(raw: &str) -> String {
    // Keep tree's totals while shortening its standard four-column connectors.
    // Unknown layouts must stay literal: otherwise names or errors may be lost.
    static ROW: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"^((?:[│ \u{a0}][ \u{a0}]{3})*)[├└]── (.*)$").unwrap());
    static SUMMARY: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"^\d+ director(?:y|ies)(?:, \d+ files?)?$").unwrap());
    let mut rows: Vec<_> = raw.lines().collect();
    while rows.last().is_some_and(|s| s.is_empty()) {
        rows.pop();
    }
    let summary = rows.last().filter(|s| SUMMARY.is_match(s)).copied();
    if summary.is_some() {
        rows.pop();
    }
    while rows.last().is_some_and(|s| s.is_empty()) {
        rows.pop();
    }
    if rows.len() < 2 {
        return raw.to_owned();
    }
    let mut out = vec![rows[0].to_owned()];
    for row in &rows[1..] {
        let Some(caps) = ROW.captures(row) else {
            return raw.to_owned();
        };
        // Leading whitespace in a name would be confused with nesting.
        if caps[2].chars().next().is_none_or(char::is_whitespace) {
            return raw.to_owned();
        }
        let depth = caps[1].chars().count() / 4 + 1;
        out.push(format!("{}{}", "  ".repeat(depth), &caps[2]));
    }
    if let Some(summary) = summary {
        out.push(String::new());
        out.push(summary.to_owned());
    }
    out.join("\n") + "\n"
}

pub fn listing(command: &[String], raw: &str) -> String {
    static ROW: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"^([dl-][rwxStTs-]{9})[+@.]?\s+\d+\s+.+?\s+(\d+)\s+(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\s+\d{1,2}\s+(?:\d{2}:\d{2}|\d{4})\s(.*)$").unwrap()
    });
    let detailed = command
        .iter()
        .skip(1)
        .any(|s| s.starts_with('-') && !s.starts_with("--") && s.contains(['l', 'n', 'g', 'o']));
    let all = command.iter().skip(1).any(|s| {
        s == "--all"
            || s == "--almost-all"
            || (s.starts_with('-') && !s.starts_with("--") && s.contains(['a', 'A']))
    });
    let mut hidden = 0;
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    for line in raw.lines() {
        if line.starts_with("total ") || line.is_empty() {
            continue;
        }
        let Some(caps) = ROW.captures(line) else {
            return raw.to_owned();
        };
        let mode = caps[1].as_bytes();
        let name = &caps[3];
        if name == "." || name == ".." {
            continue;
        }
        let noise = ".DS_Store .cache .eggs .git .idea .mypy_cache .next .nyc_output .pytest_cache .tox .turbo .venv .vercel .vs .vscode *.egg-info Thumbs.db __pycache__ build coverage dist env node_modules target venv";
        if !all && noise.split_whitespace().any(|entry| entry == name) {
            hidden += 1;
            continue;
        }
        // Extended permissions cannot be represented faithfully in three digits.
        if mode.iter().any(|c| matches!(c, b's' | b'S' | b't' | b'T')) {
            return raw.to_owned();
        }
        let mut prefix = String::new();
        if detailed {
            for chunk in mode[1..].chunks(3) {
                let digit = chunk
                    .iter()
                    .zip([4, 2, 1])
                    .filter(|(c, _)| **c != b'-')
                    .map(|(_, n)| n)
                    .sum::<u8>();
                prefix.push(char::from(b'0' + digit));
            }
            prefix.push_str("  ");
        }
        if mode[0] == b'd' {
            dirs.push(format!("{prefix}{name}/\n"));
        } else {
            let Ok(size) = caps[2].parse::<u64>() else {
                return raw.to_owned();
            };
            let unit = (size.checked_ilog2().unwrap_or(0) / 10).min(3);
            let shown = match unit {
                0 => format!("{size}B"),
                _ => format!(
                    "{:.1}{}",
                    size as f64 / (1u64 << (10 * unit)) as f64,
                    ["B", "K", "M", "G"][unit as usize]
                ),
            };
            files.push(format!("{prefix}{name}  {shown}\n"));
        }
    }
    if dirs.is_empty() && files.is_empty() && hidden == 0 {
        return raw.to_owned();
    }
    dirs.extend(files);
    let extra = dirs.len().saturating_sub(50);
    dirs.truncate(50);
    let mut output = if dirs.is_empty() {
        "(empty)\n".to_string()
    } else {
        dirs.concat()
    };
    match (extra, hidden) {
        (0, 0) => {}
        (0, n) => output.push_str(&format!("... ({n} filtered)\n")),
        (n, 0) => output.push_str(&format!("... ({n} more)\n")),
        (n, h) => output.push_str(&format!("... ({n} more, {h} filtered)\n")),
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_keeps_the_literal_line_number() {
        let raw = (179..199)
            .map(|n| format!("source.rs:{n}:error_{n}()\n"))
            .collect::<String>();
        let view = search(&raw);
        assert!(view.starts_with("20 matching lines in 1F:\n"));
        assert!(view.contains("179: error_179()"));
        assert!(view.contains("198: error_198()"));
    }
    #[test]
    fn search_retains_diagnostics_context_and_ambiguous_colons() {
        for raw in [
            "a:179:ok\ngrep: forbidden\n",
            "a:179:some:path:99:ambiguous\n",
            "a-178-before\na:179:match\n",
        ] {
            assert_eq!(search(raw), raw);
        }
    }
    #[test]
    fn avis_binaires_ne_sont_pas_des_diagnostics_de_recherche() {
        let mut raw = (1..=500)
            .map(|i| format!("src/file.rs:{i}:ordinary match with repeated context\n"))
            .collect::<String>();
        raw.push_str("grep: fastapi/__pycache__/exceptions.cpython-311.pyc: binary file matches\n");
        let view = super::search(&raw);
        assert!(view.len() < raw.len());
        assert!(view.contains("+300"));
        assert!(
            !view.contains("exceptions.cpython"),
            "avis binaire réinjecté : {view}"
        );
        raw.push_str("src/file.rs:501:ERROR: broken\n");
        let view = super::search(&raw);
        assert!(view.contains("ERROR: broken"));
        assert!(!view.contains("exceptions.cpython"));
    }

    #[test]
    fn binary_notices_do_not_prevent_grouping_text_matches() {
        let raw = "a.rs:179:match\n\n[stderr]\ngrep: a.bin: binary file matches\n";
        assert_eq!(
            search(raw),
            "1 matching line in 1F:\n\n[file] a.rs (1):\n   179: match\n\n"
        );
        let error = "a.rs:179:match\n\n[stderr]\ngrep: secret: Permission denied\n";
        assert_eq!(search(error), error);
    }
    #[test]
    fn moderate_search_and_find_keep_all_matches_and_indentation() {
        let raw = (1..=40)
            .map(|n| format!("src/long-name.rs:{n}:    fn entry_{n}()\n"))
            .collect::<String>();
        let view = search(&raw);
        for n in 1..=40 {
            assert!(view.contains(&format!("{n}:     fn entry_{n}()")), "{view}");
        }
        assert!(!view.contains("lines omitted"));

        let paths_raw = (0..30)
            .map(|n| format!("lib/reporters/file_{n}.js\n"))
            .collect::<String>();
        let paths_view = paths(&paths_raw);
        for n in 0..30 {
            assert!(paths_view.contains(&format!("file_{n}.js")), "{paths_view}");
        }
    }
    #[test]
    fn names_that_look_like_dates_are_not_reparsed() {
        let raw = "-rw-r--r-- 1 user user 12030 Oct  3 08:45 Nov 10 2025 report.txt\n";
        assert_eq!(
            listing(&["ls".into(), "-ln".into()], raw),
            "644  Nov 10 2025 report.txt  11.7K\n"
        );
    }
    #[test]
    fn tree_retains_totals_and_nesting_with_compact_connectors() {
        let raw = "src\n└── directories and files.txt\n\n1 directory, 1 file\n";
        assert_eq!(
            tree(raw),
            "src\n  directories and files.txt\n\n1 directory, 1 file\n"
        );
        let nbsp = ".\n├── docs\n│\u{a0}\u{a0} ├── _static\n│\u{a0}\u{a0} │\u{a0}\u{a0} └── logo.svg\n│\u{a0}\u{a0} └── conf.py\n└── uv.lock\n\n2 directories, 3 files\n";
        assert_eq!(tree(nbsp), ".\n  docs\n    _static\n      logo.svg\n    conf.py\n  uv.lock\n\n2 directories, 3 files\n");
        let unknown = ".\n├── a\nerror opening dir\n";
        assert_eq!(tree(unknown), unknown);
        let directories_only = ".\n└── docs\n\n1 directory\n";
        assert_eq!(tree(directories_only), ".\n  docs\n\n1 directory\n");
        let ambiguous_name = ".\n└──  leading-space\n\n0 directories, 1 file\n";
        assert_eq!(tree(ambiguous_name), ambiguous_name);
    }
    #[test]
    fn listing_bounds_rows_and_respects_all() {
        let raw = "drwxr-xr-x 1 user user 4096 Oct  3 08:45 node_modules\n".to_string()
            + &(0..75)
                .map(|n| format!("-rw-r--r-- 1 user user 42 Oct  3 08:45 file_{n}\n"))
                .collect::<String>();
        let view = listing(&["ls".into(), "-l".into()], &raw);
        assert!(view.contains("... (25 more, 1 filtered)"));
        assert!(!view.contains("node_modules"));
        let all = listing(&["ls".into(), "-la".into()], &raw);
        assert!(all.contains("node_modules/"));
        assert!(all.contains("... (26 more)"));
    }
    #[test]
    fn recursive_ls_keeps_section_paths_and_errors() {
        let raw = ".:\nfile\n\n./sub:\nfile\nls: forbidden\n";
        assert_eq!(listing(&["ls".into(), "-R".into()], raw), raw);
    }
}

#[cfg(test)]
mod user_finish_regressions {
    #[test]
    fn search_counts_omitted_matches_explicitly() {
        let raw = (1..=210)
            .map(|n| format!("src/example.rs:{n}:needle\n"))
            .collect::<String>();
        let view = super::search(&raw);
        assert!(view.contains("+10 lines omitted"), "{view}");
    }
}
