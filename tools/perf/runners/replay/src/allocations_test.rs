//! Discovery and execution must agree, and failure must reach the process boundary.
use crate::allocations::dispatch;
fn select_cases(
    groups: &[crate::allocations::Group<'_>],
    args: impl IntoIterator<Item = String>,
) -> std::io::Result<()> {
    dispatch(groups, args, std::io::sink())
}
use std::sync::atomic::{AtomicUsize, Ordering};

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
        vec!["--ignored"],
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
