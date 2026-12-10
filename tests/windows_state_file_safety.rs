#![cfg(windows)]

mod support;

use sha2::{Digest, Sha256};
use std::fs;
use support::*;

const RAW: &[u8] = b"OUT begin\r\nERROR \xc3\xa9t\xc3\xa9\r\nOUT end\0\r\n";

fn archive_name() -> String {
    format!("{:x}.log", Sha256::digest(RAW))
}

#[test]
fn a_hard_link_in_place_of_a_tee_archive_is_refused() {
    let dir = sandbox();
    let state = dir.path().join("state");
    let tee = state.join("tee");
    fs::create_dir_all(&tee).unwrap();
    let outside = dir.path().join("outside-archive.txt");
    fs::write(&outside, b"KEEP-ME\r\n").unwrap();
    fs::hard_link(&outside, tee.join(archive_name())).unwrap();

    let out = lm(dir.path())
        .args(["exec", "--json", "--"])
        .arg(producer())
        .arg("dual")
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(23), "{out:?}");
    assert_eq!(fs::read(&outside).unwrap(), b"KEEP-ME\r\n");
    let value = report(&out);
    assert!(value["tee_hint"].is_null(), "{value}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("archive tee refusée"),
        "{out:?}"
    );
}

#[test]
fn a_hard_link_in_place_of_the_ccr_store_is_refused() {
    let dir = sandbox();
    let state = dir.path().join("state");
    fs::create_dir_all(&state).unwrap();
    let outside = dir.path().join("outside-store.sqlite3");
    fs::write(&outside, b"").unwrap();
    fs::hard_link(&outside, state.join("ccr.sqlite3")).unwrap();

    let out = lm(dir.path())
        .args(["exec", "--json", "--"])
        .arg(producer())
        .arg("dual")
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(23), "{out:?}");
    assert_eq!(
        fs::metadata(&outside).unwrap().len(),
        0,
        "la base extérieure a été modifiée: {out:?}"
    );
}
