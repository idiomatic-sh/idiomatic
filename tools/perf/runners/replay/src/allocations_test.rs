//! Discovery and execution must agree, and failure must reach the process boundary.
use crate::allocations::{dispatch, parse_bmf_samples, run_child, write_bmf_json};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

fn select_cases(
    groups: &[crate::allocations::Group<'_>],
    args: impl IntoIterator<Item = String>,
) -> std::io::Result<()> {
    dispatch(groups, args, None, std::io::sink())
}

static CALLS: AtomicUsize = AtomicUsize::new(0);

fn increment(count: usize) {
    let _previous = CALLS.fetch_add(count, Ordering::SeqCst);
}
fn fail() {
    panic!("the allocation case failed");
}
crate::allocation_cases! {
    fn counted_case() {
        increment(1);
    }
    fn failing_case() {
        fail();
    }
}

#[test]
fn discovery_never_runs_a_case_and_exact_dispatch_runs_only_once() {
    let list = ["--list", "--format", "terse"];
    let mut out = Vec::new();
    dispatch(&[ALLOCATION_CASES], list.map(String::from), None, &mut out).expect("discovery");
    assert_eq!(
        out,
        b"allocations_test::counted_case: test\nallocations_test::failing_case: test\n"
    );
    select_cases(
        &[ALLOCATION_CASES],
        ["--list", "--format", "terse", "--ignored"].map(String::from),
    )
    .expect("discover ignored cases");
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
    select_cases(
        &[ALLOCATION_CASES],
        ["--exact", "allocations_test::counted_case", "--nocapture"].map(String::from),
    )
    .expect("exact");
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

#[test]
fn malformed_or_empty_allocation_selection_is_an_error() {
    for args in [
        vec!["--unknown"],
        vec!["--skip"],
        vec!["--include-ignored", "--ignored"],
        vec!["--test-threads=0"],
        vec!["--color", "unknown"],
    ] {
        assert!(select_cases(&[ALLOCATION_CASES], args.into_iter().map(String::from)).is_err());
    }
    assert!(crate::run_allocations(&[]).is_err());
    assert!(select_cases(&[ALLOCATION_CASES, ALLOCATION_CASES], ["--list".to_owned()]).is_err());
}

#[test]
#[should_panic(expected = "the allocation case failed")]
fn case_failure_reaches_the_test_runner() {
    select_cases(
        &[ALLOCATION_CASES],
        ["--exact", "allocations_test::failing_case"].map(String::from),
    )
    .expect("selection");
}

#[test]
fn cargo_filters_select_matching_names_and_allow_no_matches() {
    let mut out = Vec::new();
    dispatch(
        &[ALLOCATION_CASES],
        ["--list", "counted"].map(String::from),
        None,
        &mut out,
    )
    .expect("filtered discovery");
    assert_eq!(out, b"allocations_test::counted_case: test\n");
    out.clear();
    dispatch(
        &[ALLOCATION_CASES],
        ["unrelated"].map(String::from),
        None,
        &mut out,
    )
    .expect("no matching cases");
    assert_eq!(out, b"test result: ok. 0 passed; 0 failed\n");
}

#[test]
fn cargo_flags_do_not_turn_option_values_into_filters() {
    for args in [
        &[
            "--list",
            "--skip",
            "failing",
            "--test-threads",
            "3",
            "--color",
            "never",
            "-q",
        ][..],
        &[
            "--list",
            "--include-ignored",
            "--skip=failing",
            "--test-threads=4",
            "--show-output",
            "--color=auto",
        ][..],
    ] {
        let mut out = Vec::new();
        dispatch(
            &[ALLOCATION_CASES],
            args.iter().copied().map(String::from),
            None,
            &mut out,
        )
        .expect("filtered cases");
        assert_eq!(out, b"allocations_test::counted_case: test\n");
    }
}

#[test]
fn a_successful_process_without_a_case_receipt_fails_each_selection() {
    // The library test executable has no libtest entries for the two macro
    // cases. It exits successfully with zero matches for each exact filter.
    let failure = select_cases(&[ALLOCATION_CASES], [])
        .expect_err("missing receipts")
        .to_string();
    assert!(failure.contains("counted_case did not complete"));
    assert!(failure.contains("failing_case did not complete"));
    assert!(failure.contains("0 passed; 2 failed"));
}

#[test]
fn a_nonzero_subprocess_status_propagates_the_case_failure() {
    let current = std::thread::current();
    let name = current.name().expect("named library test");
    if std::env::var_os("RYO_ALLOCATION_FAILURE_CHILD").is_some() {
        assert_eq!(std::env::var("RYO_ALLOCATION_CHILD").as_deref(), Ok(name));
        let path = format!("allocations::{name}");
        crate::run_allocations(&[&[(&path, fail)]]).expect("run requested child");
        panic!("failure case did not run");
    }
    let mut command = std::process::Command::new(std::env::current_exe().expect("test executable"));
    let _command = command.env("RYO_ALLOCATION_FAILURE_CHILD", "1");
    let error = run_child(command, name, false, &mut Vec::new()).expect_err("child failed");
    assert!(error.to_string().contains("the allocation case failed"));
}
#[test]
fn exact_filters_only_select_matching_whole_names() {
    for args in [
        &["--exact", "counted"][..],
        &["other", "--exact", "--format=terse"][..],
        &[
            "--exact",
            "other",
            "allocations_test::counted_case",
            "--skip",
            "allocations_test::counted_case",
        ][..],
    ] {
        let mut out = Vec::new();
        dispatch(
            &[ALLOCATION_CASES],
            args.iter().copied().map(String::from),
            None,
            &mut out,
        )
        .expect("empty selection");
        assert_eq!(out, b"test result: ok. 0 passed; 0 failed\n");
    }
    let mut out = Vec::new();
    dispatch(
        &[ALLOCATION_CASES],
        [
            "--exact",
            "--list",
            "--format=terse",
            "allocations_test::counted_case",
            "other",
            "--skip",
            "counted",
        ]
        .map(String::from),
        None,
        &mut out,
    )
    .expect("selected");
    assert_eq!(out, b"allocations_test::counted_case: test\n");
}

#[test]
fn the_child_protocol_rejects_unknown_names_and_mismatched_selections() {
    for name in ["missing", "allocations_test::counted_case"] {
        assert!(
            dispatch(
                &[ALLOCATION_CASES],
                ["--exact", "missing", "--nocapture"].map(String::from),
                Some(name),
                std::io::sink()
            )
            .is_err()
        );
    }
}

#[test]
fn bmf_parser_and_formatter_emit_valid_sorted_json_and_reject_incomplete_records() {
    let mut samples = BTreeMap::new();
    let count = parse_bmf_samples(
        "noise\nRYO_DHAT_BMF\tbeta/case\tmax-bytes=128\ttotal-blocks=4\ttotal-bytes=512\nRYO_DHAT_BMF\talpha/case\tmax-bytes=0\ttotal-blocks=0\ttotal-bytes=0\ntest x ... ok\n",
        "case",
        &mut samples,
    )
    .expect("valid BMF lines");
    assert_eq!(count, 2);
    let mut out = Vec::new();
    write_bmf_json(&samples, &mut out).expect("write BMF JSON");
    let text = String::from_utf8(out).expect("utf8");
    assert!(text.contains("\"alpha/case\""));
    assert!(text.contains("\"max-bytes\": { \"value\": 128 }"));
    assert!(text.contains("\"total-blocks\": { \"value\": 4 }"));
    assert!(text.contains("\"total-bytes\": { \"value\": 512 }"));
    assert!(text.find("\"alpha/case\"") < text.find("\"beta/case\""));

    for bad in [
        "RYO_DHAT_BMF\tbad/missing\tmax-bytes=1\ttotal-blocks=2\n",
        "RYO_DHAT_BMF\tbad/dup\tmax-bytes=1\ttotal-blocks=2\ttotal-bytes=3\tmax-bytes=4\n",
        "RYO_DHAT_BMF\tbad/unknown\tmax-bytes=1\ttotal-blocks=2\ttotal-bytes=3\textra=4\n",
        "RYO_DHAT_BMF\tbad name\tmax-bytes=1\ttotal-blocks=2\ttotal-bytes=3\n",
        "RYO_DHAT_BMF\talpha/case\tmax-bytes=0\ttotal-blocks=0\ttotal-bytes=0\n",
    ] {
        assert!(
            parse_bmf_samples(bad, "case", &mut samples).is_err(),
            "expected error for {bad:?}"
        );
    }
}
