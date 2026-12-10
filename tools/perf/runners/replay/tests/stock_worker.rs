//! Exercise the stock worker through genuine native registrations.
#![cfg(feature = "paired-inputs")]

use std::cell::RefCell;

use ryo_replay::benches::worker;

thread_local! {
    /// The native registrations encountered on this particular test thread.
    static OBSERVED: RefCell<Vec<(&'static str, u32)>> = const { RefCell::new(Vec::new()) };
}

#[divan::bench(name = "ordinary", args = [8, 32])]
fn ordinary(bencher: divan::Bencher<'_, '_>, size: u32) {
    OBSERVED.with_borrow_mut(|items| items.push(("ordinary", size)));
    bencher.bench_local(|| std::hint::black_box(size));
}

#[divan::bench(name = "prepared", args = [8, 32])]
fn prepared(bencher: divan::Bencher<'_, '_>, size: u32) {
    OBSERVED.with_borrow_mut(|items| items.push(("prepared", size)));
    bencher
        .with_inputs(|| [size])
        .bench_local_refs(|[value]| std::hint::black_box(*value));
}

#[test]
fn requested_registrations_run_in_order_on_the_calling_thread() -> std::io::Result<()> {
    let schedule = "prepared\t32\t1\t3\t4080\nordinary\t8\t3\t2\t0\nend\n";
    worker::run(
        &["ordinary", "prepared"],
        8,
        env!("CARGO_CRATE_NAME"),
        schedule.as_bytes(),
    )?;
    OBSERVED.with_borrow(|seen| assert_eq!(seen.as_slice(), [("prepared", 32), ("ordinary", 8)]));
    Ok(())
}

#[test]
fn invalid_requests_do_not_launch_registrations() {
    for (base, request) in [
        (0, "end\n"),
        (u32::MAX, "end\n"),
        (8, ""),
        (8, "ordinary\t8\t1\t0\n"),
        (8, "absent\t8\t1\t1\t0\n"),
        (8, "ordinary\t12\t1\t1\t0\n"),
        (8, "ordinary\t8\t0\t1\t0\n"),
        (8, "ordinary\t8\t1\t0\t0\n"),
        (8, "ordinary\t8\t4294967295\t2\t0\n"),
        (8, "ordinary\t8\t1\t1\t2\n"),
        (8, "ordinary\t8\t1\t1\t4096\n"),
        (8, "ordinary\t8\t1\t1\t0\textra\n"),
    ] {
        let result = worker::run(
            &["ordinary", "prepared"],
            base,
            env!("CARGO_CRATE_NAME"),
            request.as_bytes(),
        );
        assert!(
            matches!(result, Err(error) if matches!(error.kind(), std::io::ErrorKind::Other | std::io::ErrorKind::UnexpectedEof))
        );
    }
    OBSERVED.with_borrow(|seen| assert_eq!(seen.len(), 0));
}
