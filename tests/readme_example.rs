//! L'exemple de « See it work » est une sortie réelle : la commande du README, rejouée, la redonne.
//! Chaque ligne du tableau qui le suit est rejouée aussi : ses comptes de jetons sont ceux du binaire.
use std::process::Command;

const READMES: [&str; 2] = ["README.md", "README.fr.md"];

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
fn first_readme_example_is_the_real_output() {
    for name in READMES {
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
    for name in READMES {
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
