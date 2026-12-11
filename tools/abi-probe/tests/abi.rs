use std::collections::BTreeSet;

use boxdd_abi_probe as probe;

#[test]
fn c_and_rust_calls_report_the_expected_box2d_version() {
    const EXPECTED: (i32, i32, i32) = (3, 3, 0);

    assert_eq!(probe::c_version(), EXPECTED);
    assert_eq!(probe::rust_version(), EXPECTED);
}

#[test]
fn every_callback_typedef_crosses_c_and_rust_with_exact_sentinels() {
    const EXPECTED_CALLBACKS: [&str; 18] = [
        "b2AllocCallbackFcn",
        "b2AssertCallbackFcn",
        "b2CastResultCallbackFcn",
        "b2CustomFilterCallbackFcn",
        "b2EnqueueTaskCallbackFcn",
        "b2FinishTaskCallbackFcn",
        "b2FreeCallbackFcn",
        "b2FrictionCallbackFcn",
        "b2LogCallbackFcn",
        "b2OverlapResultCallbackFcn",
        "b2PlaneResultCallbackFcn",
        "b2PreContinuousCallbackFcn",
        "b2PreSolveCallbackFcn",
        "b2RestitutionCallbackFcn",
        "b2TaskCallbackFcn",
        "b2TreeBoxCastCallbackFcn",
        "b2TreeQueryCallbackFcn",
        "b2TreeRayCastCallbackFcn",
    ];

    let callback_names = probe::callback_names();
    assert_eq!(callback_names.len(), EXPECTED_CALLBACKS.len());
    assert_eq!(
        callback_names.iter().copied().collect::<BTreeSet<_>>(),
        EXPECTED_CALLBACKS.into_iter().collect::<BTreeSet<_>>()
    );

    let results = probe::callback_probe_results();
    assert_eq!(results.len(), callback_names.len());
    for (expected_name, result) in callback_names.iter().zip(&results) {
        assert_eq!(result.name, *expected_name);
        assert_eq!(result.call_count, 1, "{} call count", result.name);
        assert_eq!(
            result.argument_match_count, 1,
            "{} sentinel arguments",
            result.name
        );
        assert!(result.return_matched, "{} sentinel return", result.name);
        let expected_nested_calls = u32::from(result.name == "b2EnqueueTaskCallbackFcn");
        assert_eq!(
            result.nested_call_count, expected_nested_calls,
            "{} nested callback count",
            result.name
        );
    }
}

#[test]
fn linked_library_matches_the_selected_precision_and_rejects_the_opposite_header_mode() {
    assert_eq!(probe::is_double_precision(), boxdd_sys::IS_DOUBLE_PRECISION);
    assert!(probe::precision_matches());
    assert!(!probe::mixed_precision_matches());
}
