//! Provider registrations for the mixed native workload.
#[divan::bench]
fn fixed(bencher: divan::Bencher<'_, '_>) {
    super::OBSERVED.with_borrow_mut(|items| items.push(("fixed", 0)));
    bencher.bench_local(|| std::hint::black_box(0_u32));
}

#[divan::bench(args = ["named"])]
fn operation(bencher: divan::Bencher<'_, '_>, name: &str) {
    super::OBSERVED.with_borrow_mut(|items| items.push(("named", 0)));
    bencher.bench_local(|| std::hint::black_box(name));
}
