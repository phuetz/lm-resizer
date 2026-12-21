//! Synthetic producer for portable end-to-end capture tests.
use std::io::{self, Read, Write};

fn main() {
    let mode = std::env::var("LMR_REPRISE_MODE").unwrap();
    let mut out = io::stdout().lock();
    match mode.as_str() {
        "nul-error" => {
            for i in 0..200 {
                writeln!(out, "compilation de l'unite {i:03} en cours").unwrap();
            }
            out.write_all(b"octet parasite: \0\nerror: undefined reference at src/facture.c:42\n")
                .unwrap();
            std::process::exit(2);
        }
        "dense-error" => {
            out.write_all(&vec![0xff; 600]).unwrap();
            out.write_all(b"\nerror: diagnostic must remain visible at src/facture.c:42\n")
                .unwrap();
            std::process::exit(2);
        }
        "print0" => {
            for i in 0..100 {
                write!(out, "src/module_{i:03}.rs\0").unwrap();
            }
        }
        "print0-short" => {
            for i in 0..200 {
                write!(out, "a/{i:03}\0").unwrap();
            }
        }
        "find-many" => {
            for i in 0..205 {
                writeln!(
                    out,
                    "src/a_very_long_common_directory_for_the_fixture/module_{i:03}.rs"
                )
                .unwrap();
            }
        }
        "search-many" => {
            for i in 0..205 {
                writeln!(
                    out,
                    "src/a_very_long_common_directory_for_the_fixture/file.rs:{i}:needle {i}"
                )
                .unwrap();
            }
        }
        "status" => {
            write!(out, "On branch main\nYour branch is up to date with 'origin/main'.\n\nnothing to commit, working tree clean\n").unwrap();
        }
        "status-simple" => {
            write!(
                out,
                "On branch main\nnothing to commit, working tree clean\n"
            )
            .unwrap();
        }
        "git-diff" => {
            out.write_all(include_bytes!("../../bench/corpus/git_diff.txt"))
                .unwrap();
        }
        "table" => {
            write!(out, "NAME                     READY   STATUS    RESTARTS   AGE\nweb-6d4cf56db6-2xkqp     1/1     Running   0          3d\nweb-6d4cf56db6-9mzlt     1/1     Running   0          3d\ndb-0                     1/1     Running   1          9d\n").unwrap();
        }
        "cargo-fail" => {
            write!(out, "   Compiling fixture v0.1.0\nerror[E0308]: mismatched types\n --> src/lib.rs:1:25\n  |\n1 | pub fn total() -> i64 {{ String::from(\"1\") }}\n  |                   ---   ^^^^^^^^^^^^^^^^^ expected `i64`, found `String`\n  |                   |\n  |                   expected `i64` because of return type\n  |\nFor more information about this error, try `rustc --explain E0308`.\nerror: could not compile `fixture` (lib) due to 1 previous error\n").unwrap();
            std::process::exit(101);
        }
        "cargo-prefixed" => {
            write!(out, "[FAIL] Command failed (exit code: 101)\nerror[E0308]: mismatched types\n --> src/lib.rs:1:25\n  |\nerror: could not compile `fixture` (lib) due to 1 previous error\n").unwrap();
            std::process::exit(101);
        }
        "binary" => {
            let bytes: Vec<u8> = (0..400).flat_map(|_| 0u8..=255).collect();
            out.write_all(&bytes).unwrap();
        }
        // `cat <file>`: the exact bytes of a real file, such as this compiled program.
        "cat" => {
            let path = std::env::args_os().nth(1).unwrap();
            out.write_all(&std::fs::read(path).unwrap()).unwrap();
        }
        // 300 000 pseudo-random bytes from a fixed seed (xorshift64*), the same
        // generator as `seeded_bytes` in `tests/reprise_contract.rs`.
        "random" => {
            out.write_all(&seeded_bytes(0x5eed_1234_abcd_0001, 300_000))
                .unwrap();
        }
        // `×` (C3 97) inside binary bytes.
        "cross" => {
            let mut bytes: Vec<u8> = (0..400).flat_map(|_| 0u8..=255).collect();
            bytes.extend_from_slice("×".as_bytes());
            out.write_all(&bytes).unwrap();
        }
        // A 40-character hexadecimal word between NULs, as in `/usr/bin/git`:
        // it looked like a commit hash and lifted the bound.
        "hex-word" => {
            let mut bytes: Vec<u8> = (0..400).flat_map(|_| 0u8..=255).collect();
            bytes.push(0);
            bytes.extend_from_slice(&[b'0'; 40]);
            bytes.push(0);
            out.write_all(&bytes).unwrap();
        }
        // The word `error` on a line of its own inside binary bytes, success.
        "word-error" => {
            let block: Vec<u8> = (0..200).flat_map(|_| 0u8..=255).collect();
            out.write_all(&block).unwrap();
            out.write_all(b"\nerror\n").unwrap();
            out.write_all(&block).unwrap();
        }
        // A failed command whose binary output holds one readable diagnostic.
        "binary-fail" => {
            let block: Vec<u8> = (0..200).flat_map(|_| 0u8..=255).collect();
            out.write_all(&block).unwrap();
            out.write_all(b"\nerror: undefined reference to `facture_total' in src/x.c:42\n")
                .unwrap();
            out.write_all(&block).unwrap();
            std::process::exit(3);
        }
        // A failed command with more readable diagnostics than the bounded view holds.
        "binary-many-fail" => {
            out.write_all(&vec![0xff; 4000]).unwrap();
            for i in 0..12 {
                write!(
                    out,
                    "\nerror: diagnostic {i:02} {} at src/module_{i:02}.c:{}\n",
                    "x".repeat(120),
                    40 + i
                )
                .unwrap();
                out.write_all(&vec![0xfe; 300]).unwrap();
            }
            std::process::exit(4);
        }
        "live" => {
            #[cfg(windows)]
            std::fs::write(std::env::var_os("LMR_REPRISE_READY").unwrap(), b"ready").unwrap();
            out.write_all(b"ETUDE_STDOUT\n").unwrap();
            out.flush().unwrap();
            io::stderr().write_all(b"ETUDE_STDERR\n").unwrap();
            io::stderr().flush().unwrap();
            let mut input = [0u8; 1];
            let _ = io::stdin().read(&mut input);
            std::process::exit(7);
        }
        "summary" => {
            for i in 0..100 {
                writeln!(out, "INFO boring event {i:03}").unwrap();
            }
            writeln!(out, "ERROR summary diagnostic").unwrap();
        }
        _ => panic!("unknown synthetic fixture"),
    }
}

fn seeded_bytes(mut state: u64, len: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(len);
    while bytes.len() < len {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let word = state.wrapping_mul(0x2545_f491_4f6c_dd1d);
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.truncate(len);
    bytes
}
