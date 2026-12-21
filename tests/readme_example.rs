//! L'exemple de « See it work » est une sortie réelle : la commande du guide, rejouée, la redonne.
//! Chaque ligne du tableau qui le suit est rejouée aussi : ses comptes de jetons sont ceux du binaire.
use std::process::Command;

const GUIDES: [&str; 2] = ["docs/GUIDE.md", "docs/GUIDE.fr.md"];

fn readme(name: &str) -> String {
    std::fs::read_to_string(format!("{}/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn tool_output(command: &str, exit_code: &str, input: &str, json: bool) -> std::process::Output {
    let state = tempfile::tempdir().unwrap();
    let mut args = vec![
        "tool-output",
        "--command",
        command,
        "--exit-code",
        exit_code,
        "--input",
        input,
    ];
    if json {
        args.push("--json");
    }
    Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("LM_RESIZER_STATE_DIR", state.path())
        .env("LM_RESIZER_TRACKING", "0")
        .args(args)
        .output()
        .unwrap()
}

/// `` `x` `` → `x` (une cellule du tableau est un seul segment de code).
fn code(cell: &str) -> &str {
    cell.trim()
        .strip_prefix('`')
        .unwrap()
        .strip_suffix('`')
        .unwrap()
}

#[test]
fn guide_example_is_the_real_output() {
    for name in GUIDES {
        let text = readme(name);
        let start = text.find("~~~console\n$ ").expect("bloc console") + "~~~console\n".len();
        let block = &text[start..text[start..].find("~~~").unwrap() + start];
        let (command, expected) = block.split_once('\n').unwrap();
        let command = command.strip_prefix("$ lm-resizer ").unwrap();
        let (head, input) = command.split_once(" --input ").unwrap();
        let producer = head
            .strip_prefix("tool-output --command '")
            .and_then(|rest| rest.strip_suffix('\''))
            .expect("tool-output --command '<commande>'");
        let out = tool_output(producer, "0", input.trim(), false);
        assert!(out.stderr.is_empty(), "{name}: {out:?}");
        assert_eq!(String::from_utf8(out.stdout).unwrap(), expected, "{name}");
    }
}

#[test]
fn every_row_of_the_see_it_work_table_is_replayed() {
    for name in GUIDES {
        let text = readme(name);
        let section = &text[text.find("~~~console\n$ ").expect("bloc console")..];
        let table = &section[section.find("\n| Capture |").expect("tableau") + 1..];
        let rows: Vec<&str> = table
            .lines()
            .take_while(|line| line.starts_with('|'))
            .skip(2)
            .collect();
        assert!(rows.len() >= 4, "{name}: {rows:?}");
        for row in rows {
            let cells: Vec<&str> = row.trim_matches('|').split(" | ").collect();
            let input = code(cells[0]);
            let (command, exit_code) = cells[1].rsplit_once(", ").unwrap();
            let (command, exit_code) = (code(command), code(exit_code));
            let out = tool_output(command, exit_code, input, true);
            let report: serde_json::Value = serde_json::from_slice(&out.stdout)
                .unwrap_or_else(|err| panic!("{name}: {row}: {err}: {out:?}"));
            assert_eq!(
                report["original_tokens"].to_string(),
                cells[2].trim(),
                "{name}: {row}"
            );
            assert_eq!(
                report["compressed_tokens"].to_string(),
                cells[3].trim(),
                "{name}: {row}"
            );
            assert_eq!(report["token_count_method"], "exact", "{name}: {row}");
            assert_eq!(
                out.status.code().unwrap().to_string(),
                exit_code,
                "{name}: {row}"
            );
        }
    }
}

/// `1234567` → `1,234,567` (anglais) ou `1 234 567` (français).
fn grouped(count: &serde_json::Value, separator: char) -> String {
    let digits = count.as_u64().unwrap().to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(digit);
    }
    out
}

/// L'avant/après du README court est un extrait : chaque ligne montrée existe, dans cet ordre.
#[test]
fn short_readme_example_and_figures_are_replayed() {
    for (name, separator) in [("README.md", ','), ("README.fr.md", ' ')] {
        let text = readme(name).replace(['\u{a0}', '\u{202f}'], " ");
        let start = text.find("~~~console\n$ ").expect("bloc console") + "~~~console\n".len();
        let block = &text[start..text[start..].find("~~~").unwrap() + start];
        let (command, excerpt) = block.split_once('\n').unwrap();
        let (head, input) = command.split_once(" --input ").unwrap();
        let producer = head
            .strip_prefix("$ lm-resizer tool-output --command '")
            .and_then(|rest| rest.strip_suffix('\''))
            .expect("tool-output --command '<commande>'");
        let shown = tool_output(producer, "0", input.trim(), false);
        let shown = String::from_utf8(shown.stdout).unwrap();
        let mut real = shown.lines();
        for line in excerpt.lines().filter(|line| *line != "…") {
            assert!(
                real.any(|candidate| candidate == line),
                "{name}: absent ou déplacé : {line}"
            );
        }
        assert_eq!(real.next(), None, "{name}: la dernière ligne montrée");

        let source =
            std::fs::read_to_string(format!("{}/{}", env!("CARGO_MANIFEST_DIR"), input.trim()))
                .unwrap();
        let sample = text.split("~~~json\n").nth(1).expect("bloc json");
        let sample = sample.split("~~~").next().unwrap();
        assert!(source.contains(sample), "{name}: bloc JSON d'origine");
        assert!(text.contains(&source.matches("\"id\"").count().to_string()));

        let figures = |command: &str, exit_code: &str, input: &str| {
            let out = tool_output(command, exit_code, input, true);
            let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(report["token_count_method"], "exact", "{input}");
            (
                grouped(&report["original_tokens"], separator),
                grouped(&report["compressed_tokens"], separator),
            )
        };
        let sheet = std::fs::read_to_string(format!(
            "{}/docs/plaquette/source/contenu.mjs",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let on_sheet = |before: &str, after: &str| {
            let cells = format!("{before}</td><td class=\"n\">{after}</td>");
            assert!(sheet.contains(&cells), "plaquette: {before} et {after}");
        };
        let short = std::fs::read_to_string(format!(
            "{}/docs/plaquette/source/sortie-courte.txt",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        assert_eq!(
            shown.trim_end(),
            short.trim_end(),
            "plaquette: sortie courte"
        );
        let (before, after) = figures(producer, "0", input.trim());
        on_sheet(&before, &after);
        let sentence = text
            .lines()
            .find(|line| line.contains(&before) && line.contains(&after));
        assert!(sentence.is_some(), "{name}: {before} et {after}");
        for (command, exit_code, input) in [
            (
                "cargo metadata --format-version 1 --no-deps",
                "0",
                "fixtures/json-real/cargo-metadata.json",
            ),
            (
                "curl -s https://api.github.com/repos/serde-rs/json/tags?per_page=8",
                "0",
                "fixtures/json-real/github-tags.json",
            ),
            ("cargo test", "101", "bench/corpus/cargo_fail.txt"),
        ] {
            let (before, after) = figures(command, exit_code, input);
            let row = format!("]({input}) | {before} | {after} |");
            assert!(text.contains(&row), "{name}: ligne attendue {row}");
            on_sheet(&before, &after);
        }
    }
}
