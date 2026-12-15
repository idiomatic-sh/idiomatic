//! Formatting uses the worker's caller-owned buffer, including the longest fractions.
use crate::subject::{Decoded as _, FloatBits, FloatBuffer, ProjectInputsServicePort as _};
use dhat::Profiler;
use instrumentation::Off;
use std::hint::black_box;

ryo_replay::allocation_cases! {
    fn binary64_spelling_reuses_the_supplied_buffer() {
        measure_spelling();
    }
}

fn measure_spelling() {
    let _profiler = Profiler::builder().testing().build();
    let mut buffer = FloatBuffer::default();
    let before = crate::blocks();
    let decoder = crate::subject::factory::new(Off).decoded();
    for (bits, length) in [
        ((-0.0_f64).to_bits(), 4),
        (1_u64, 326),
        (f64::MAX.to_bits(), 311),
    ] {
        let text = decoder.binary64_text(FloatBits::from(black_box(bits)), &mut buffer);
        assert_eq!(<&str>::from(text).len(), length);
    }
    assert_eq!(
        crate::blocks(),
        before,
        "decoder setup and spelling must not allocate"
    );
}
