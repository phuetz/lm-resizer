mod support;

use sha2::{Digest, Sha256};

#[test]
fn distinct_short_captures_keep_their_own_content_addressed_archives() {
    let dir = support::sandbox();
    let mut utf16 = vec![0xff, 0xfe];
    for unit in "OUT début\r\nERROR erreur utile été résumé\r\n".encode_utf16() {
        utf16.extend_from_slice(&unit.to_le_bytes());
    }
    let dual = b"OUT begin\r\nERROR \xc3\xa9t\xc3\xa9\r\nOUT end\0\r\n".to_vec();

    for (mode, expected) in [("dual", &dual), ("utf16", &utf16), ("dual", &dual)] {
        let out = support::lm(dir.path())
            .args(["exec", "--json", "--"])
            .arg(support::producer())
            .arg(mode)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(23), "{mode}: {out:?}");
        let report = support::report(&out);
        let digest = format!("{:x}", Sha256::digest(expected));
        assert_eq!(report["tee_hint"], format!("[raw: {}]", &digest[..12]));
        assert_eq!(support::recovered(dir.path(), &report), *expected);
        assert_eq!(
            std::fs::read(dir.path().join("state/tee").join(format!("{digest}.log"))).unwrap(),
            *expected
        );
    }
}
