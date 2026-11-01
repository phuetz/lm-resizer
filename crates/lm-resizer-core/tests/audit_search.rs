use lm_resizer_core::{
    transforms::{detect_content_type, ContentType},
    LmResizer,
};
#[test]
fn iso_logs_are_not_search_results() {
    let text = (0..100)
        .map(|n| {
            format!(
                "2026-10-24T04:00:{:02}Z INFO worker request id={n}\n",
                n % 60
            )
        })
        .collect::<String>();
    assert_eq!(
        detect_content_type(&text).content_type,
        ContentType::BuildOutput
    );
}
#[test]
fn default_pipeline_offloads_clustered_search_with_recovery() {
    let text = (0..200)
        .map(|n| format!("src/main.rs:{}: pub fn operation_{n}() {{}}\n", n + 1))
        .collect::<String>();
    let report = LmResizer::new().compress(&text, "operation_150");
    assert!(
        report.compressed_bytes < report.original_bytes,
        "{report:?}"
    );
    assert!(
        !report.cache_keys.is_empty(),
        "original must be recoverable"
    );
}
