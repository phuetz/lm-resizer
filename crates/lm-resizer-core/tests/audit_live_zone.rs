use lm_resizer_core::ccr::{compute_key, CcrStore, InMemoryCcrStore};
use lm_resizer_core::transforms::live_zone::{
    compress_openai_chat_live_zone_with_ccr, compress_openai_responses_live_zone_with_ccr,
    AuthMode, LiveZoneOutcome,
};
use serde_json::json;
#[test]
fn repetitive_prose_is_recoverable_on_both_openai_routes() {
    let prose =
        "The worker is waiting for the next task and has no further information to report.\n"
            .repeat(100);
    let chat = serde_json::to_vec(&json!({"messages":[{"role":"user","content":"summarize"},{"role":"tool","content":prose}]})).unwrap();
    let responses = serde_json::to_vec(
        &json!({"input":[{"type":"function_call_output","call_id":"c1","output":prose}]}),
    )
    .unwrap();
    let store = InMemoryCcrStore::new();
    for outcome in [
        compress_openai_chat_live_zone_with_ccr(&chat, AuthMode::Payg, "gpt-4o", Some(&store)),
        compress_openai_responses_live_zone_with_ccr(
            &responses,
            AuthMode::Payg,
            "gpt-4o",
            Some(&store),
        ),
    ] {
        let LiveZoneOutcome::Modified { new_body, .. } = outcome.unwrap() else {
            panic!("prose must compress")
        };
        assert!(new_body.get().contains("<<ccr:"));
        assert!(new_body.get().contains("same line repeated"));
        assert_eq!(
            store.get(&compute_key(prose.as_bytes())).as_deref(),
            Some(prose.as_str())
        );
    }
    for mode in [AuthMode::OAuth, AuthMode::Subscription] {
        assert!(matches!(
            compress_openai_chat_live_zone_with_ccr(&chat, mode, "gpt-4o", Some(&store)).unwrap(),
            LiveZoneOutcome::NoChange { .. }
        ));
        assert!(matches!(
            compress_openai_responses_live_zone_with_ccr(&responses, mode, "gpt-4o", Some(&store))
                .unwrap(),
            LiveZoneOutcome::NoChange { .. }
        ));
    }
}
