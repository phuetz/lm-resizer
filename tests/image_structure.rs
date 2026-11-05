//! Synthetic image containers only; no external fixtures or image files.
use std::{io::Cursor, process::Command};

fn gif() -> Vec<u8> {
    // GIF89a, 1x1, two-color table, LZW clear/pixel/end, trailer.
    b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00\x3b".to_vec()
}
fn jpeg() -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(8, 6)
        .write_to(&mut bytes, image::ImageOutputFormat::Jpeg(80))
        .unwrap();
    bytes.into_inner()
}
fn inspect(bytes: &[u8]) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("synthetic.image");
    std::fs::write(&path, bytes).unwrap();
    Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("HOME", dir.path())
        .env("LM_RESIZER_STATE_DIR", dir.path().join("state"))
        .arg("image")
        .arg(&path)
        .arg("--json")
        .output()
        .unwrap()
}
fn rejects(cases: Vec<(&str, Vec<u8>)>) {
    let accepted: Vec<_> = cases
        .into_iter()
        .filter_map(|(name, bytes)| {
            let out = inspect(&bytes);
            if out.status.success() {
                Some(name)
            } else {
                assert!(
                    String::from_utf8_lossy(&out.stderr).contains("invalid"),
                    "{name}: {out:?}"
                );
                None
            }
        })
        .collect();
    assert!(
        accepted.is_empty(),
        "malformed images accepted: {accepted:?}"
    );
}

#[test]
fn image_structure_rejects_truncated_and_invalid_gif() {
    let valid = gif();
    let mut header_only = valid[..13].to_vec();
    header_only.push(0x3b);
    let mut bad_version = valid.clone();
    bad_version[3..6].copy_from_slice(b"99z");
    let mut zero_frame = valid.clone();
    zero_frame[24] = 0;
    let mut bad_lzw = valid.clone();
    bad_lzw[31] = 0xff;
    let mut no_pixels = valid.clone();
    no_pixels[31] = 0x2c; // clear/end, no pixel
    rejects(vec![
        (
            "12-byte huge header",
            b"GIF89a\xff\xff\xff\xff\x00\x00".to_vec(),
        ),
        (
            "12-byte zero header",
            b"GIF89a\x00\x00\x00\x00\x00\x00".to_vec(),
        ),
        ("no trailer", valid[..valid.len() - 1].to_vec()),
        ("trailer without frame", header_only),
        ("invalid version", bad_version),
        ("zero frame dimensions", zero_frame),
        ("invalid LZW codes", bad_lzw),
        ("missing pixel data", no_pixels),
    ]);
}

#[test]
fn image_structure_rejects_truncated_and_invalid_jpeg() {
    let valid = jpeg();
    let sof = vec![
        0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 0xff, 0xff, 0xff, 0xff, 1, 1, 0x11, 0,
    ];
    let mut fake_eoi = sof.clone();
    fake_eoi.extend_from_slice(&[0xff, 0xd9]);
    rejects(vec![
        ("SOF without data or EOI", sof),
        ("fake EOI after SOF", fake_eoi),
        ("real JPEG without EOI", valid[..valid.len() - 2].to_vec()),
        (
            "real JPEG truncated halfway",
            valid[..valid.len() / 2].to_vec(),
        ),
    ]);
}

#[test]
fn image_structure_preserves_valid_images_and_animated_gif() {
    let valid = gif();
    let mut animated = valid[..valid.len() - 1].to_vec();
    animated.extend_from_slice(&valid[19..]);
    let mut extended = valid[..19].to_vec();
    extended.extend_from_slice(b"\x21\xf9\x04\x01\x00\x00\x00\x00\x21\xfe\x03abc\x00");
    extended.extend_from_slice(&valid[19..]);
    for (bytes, format, width, height) in [
        (valid, "gif", 1, 1),
        (animated, "gif", 1, 1),
        (extended, "gif", 1, 1),
        (jpeg(), "jpeg", 8, 6),
    ] {
        let out = inspect(&bytes);
        assert!(out.status.success(), "{format}: {out:?}");
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["format"], format);
        assert_eq!(report["width"], width);
        assert_eq!(report["height"], height);
        assert_eq!(report["bytes"], bytes.len());
    }
}
