//! Discovery and execution must agree, and failure must reach the process boundary.
use crate::run_allocations;
use std::sync::atomic::{AtomicUsize, Ordering};

static CALLS: AtomicUsize = AtomicUsize::new(0);

crate::allocation_cases! {
    fn counted_case() {
        let _previous=CALLS.fetch_add(1,Ordering::SeqCst);
    }
    fn failing_case() {
        panic!("the allocation case failed");
    }
}

#[test]
fn discovery_never_runs_a_case_and_exact_dispatch_runs_only_once() {
    let list = ["--list", "--format", "terse"];
    run_allocations(ALLOCATION_CASES, list.map(String::from)).expect("discovery");
    run_allocations(
        ALLOCATION_CASES,
        ["--list", "--format", "terse", "--ignored"].map(String::from),
    )
    .expect("discover ignored cases");
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
    run_allocations(
        ALLOCATION_CASES,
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
        assert!(run_allocations(ALLOCATION_CASES, args.into_iter().map(String::from)).is_err());
    }
    assert!(run_allocations(&[], ["--list".to_owned()]).is_err());
    assert!(
        run_allocations(
            &[ALLOCATION_CASES[0], ALLOCATION_CASES[0]],
            ["--list".to_owned()]
        )
        .is_err()
    );
}

#[test]
#[should_panic(expected = "the allocation case failed")]
fn case_failure_reaches_the_test_runner() {
    run_allocations(
        ALLOCATION_CASES,
        ["--exact", "allocations_test::failing_case"].map(String::from),
    )
    .expect("selection");
}
