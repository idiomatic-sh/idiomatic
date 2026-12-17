//! Formatting uses the worker's caller-owned buffer, including the longest fractions.
use crate::subject::author::concepts::decoded::interface::DecodedServicePort as _;
use crate::subject::author::concepts::decoded::types::{FloatBits, FloatBuffer};
use crate::subject::project::concepts::inputs::interface::ProjectInputsServicePort as _;
use dhat::Profiler;
use instrumentation::Off;
use std::hint;

ryo_replay::allocation_cases! {
    fn binary64_spelling_reuses_the_supplied_buffer() {
        measure_spelling();
    }
}

/// Check the extremes and the zero sign without allocating an expected string.
fn measure_spelling() {
    let _profiler = Profiler::builder().testing().build();
    let mut buffer = FloatBuffer::default();
    let before = crate::blocks();
    let retained = crate::live_bytes();
    let decoder = crate::subject::factory::new(Off).decoded();
    for (bits, length) in [
        ((-0.0_f64).to_bits(), 4),
        (1_u64, 326),
        (f64::MAX.to_bits(), 311),
    ] {
        let text = decoder.binary64_text(FloatBits::from(hint::black_box(bits)), &mut buffer);
        assert_eq!(<&str>::from(text).len(), length);
    }
    assert_eq!(
        crate::live_bytes(),
        retained,
        "no spelling may retain heap storage"
    );
    assert_eq!(
        crate::blocks(),
        before,
        "decoder setup and spelling must not allocate"
    );
}
