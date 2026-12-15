//! Discovery and execution must agree, and failure must reach the process boundary.
use crate::allocations::{dispatch, run_child};
use std::sync::atomic::{AtomicUsize, Ordering};

fn select_cases(
    groups: &[crate::allocations::Group<'_>],
    args: impl IntoIterator<Item = String>,
) -> std::io::Result<()> {
    dispatch(groups, args, std::io::sink())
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
    dispatch(&[ALLOCATION_CASES], list.map(String::from), &mut out).expect("discovery");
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
        vec!["--exact"],
        vec!["--exact", "missing"],
        vec!["--list", "--exact", "allocations_test::counted_case"],
        vec!["--skip"],
        vec!["--include-ignored", "--ignored"],
        vec!["--test-threads=0"],
        vec!["--color", "unknown"],
        vec!["--exact", "missing", "--skip", "missing"],
        vec!["--format", "terse"],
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
        &mut out,
    )
    .expect("filtered discovery");
    assert_eq!(out, b"allocations_test::counted_case: test\n");
    out.clear();
    dispatch(
        &[ALLOCATION_CASES],
        ["unrelated"].map(String::from),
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
    if std::env::var_os("RYO_ALLOCATION_FAILURE_CHILD").is_some() {
        fail();
    }
    let current = std::thread::current();
    let name = current.name().expect("named library test");
    let mut command = std::process::Command::new(std::env::current_exe().expect("test executable"));
    let _command = command.env("RYO_ALLOCATION_FAILURE_CHILD", "1");
    let error = run_child(command, name, false, &mut Vec::new()).expect_err("child failed");
    assert!(error.to_string().contains("the allocation case failed"));
}
