//! Replay the ordered calls on the actual mutable dictionary.

use crate::builder::{Call, restore};
use ryo_replay::{Capture, OperationId, RecordingKit, ReplayCase, ReplayError};
use ryo_symbols::{Dictionary, Intern as _, TextId};

/// Full reference sequence, including repeated spellings.
pub(crate) struct InternReplay;

/// Buffers and restored dictionary for one independent sample.
pub(crate) struct Input {
    /// Restored subject of the measured operation.
    words: Dictionary,
    /// The actual ordered probe sequence.
    calls: Vec<Call>,
    /// Capacity reserved before the measured interval.
    ids: Vec<TextId>,
}

impl ReplayCase<RecordingKit> for InternReplay {
    const OPERATION: OperationId = OperationId::new("symbols.intern");
    type Prepared = Input;
    type Expected = Vec<TextId>;
    type Output<'a> = &'a [TextId];

    fn prepare(capture: &Capture, _kit: RecordingKit) -> Result<(Input, Vec<TextId>), ReplayError> {
        let captured = restore(capture)?;
        let ids = Vec::with_capacity(captured.calls.len());
        let expected = captured.calls.iter().map(|call| call.expected).collect();
        Ok((
            Input {
                words: captured.words,
                calls: captured.calls,
                ids,
            },
            expected,
        ))
    }

    fn run(state: &mut Input) -> &[TextId] {
        for call in &state.calls {
            state
                .ids
                .push(state.words.intern(call.spelling.as_ref().into()));
        }
        &state.ids
    }

    fn verify<'a>(expected: &Vec<TextId>, actual: &'a [TextId]) -> Result<(), ReplayError>
    where
        Self::Prepared: 'a,
    {
        if actual == expected {
            Ok(())
        } else {
            Err(ReplayError::new(
                "interned IDs differ from the reference capture",
            ))
        }
    }
}

use crate::{growth_words, populated};
use divan::Bencher;
use ryo_symbols::{FrozenDictionary, intern::service};
use std::hint::black_box;

/// Measure intern at the supplied workload size.
pub(crate) fn intern(bench: Bencher<'_, '_>, count: u32) {
    let words = growth_words(count);
    bench
        .with_inputs(|| service::layer(&FrozenDictionary::default()))
        .bench_local_refs(|dict| {
            for text in &words {
                let _id = black_box(dict.intern(text.as_ref().into()));
            }
        });
}

/// Measure reserve at the supplied workload size.
pub(crate) fn reserve(bench: Bencher<'_, '_>, count: u32) {
    let words = growth_words(count);
    bench
        .with_inputs(|| service::layer(&FrozenDictionary::default()))
        .bench_local_refs(|dict| {
            for text in &words {
                let _id = black_box(dict.reserve(text.as_ref().into()));
            }
        });
}

/// Measure `intern_all` at the supplied workload size.
pub(crate) fn intern_all(bench: Bencher<'_, '_>, count: u32) {
    let words = growth_words(count);
    bench
        .with_inputs(|| service::layer(&FrozenDictionary::default()))
        .bench_local_refs(|dict| {
            let Ok(()) =
                dict.intern_all(words.iter().map(Ok::<_, core::convert::Infallible>), |id| {
                    let _id = black_box(id);
                });
        });
}

/// Measure base at the supplied workload size.
pub(crate) fn base(bench: Bencher<'_, '_>, count: u32) {
    let words = populated(&growth_words(count));
    bench.bench_local(|| {
        for _ in 0..count {
            let _base = black_box(service::base(black_box(&words)));
        }
    });
}

/// Measure layer at the supplied workload size.
pub(crate) fn layer(bench: Bencher<'_, '_>, count: u32) {
    let frozen = service::freeze(populated(&growth_words(count)));
    bench
        .with_inputs(|| {
            Vec::with_capacity(usize::try_from(count).expect("bounded growth workload"))
        })
        .bench_local_refs(|layers| {
            for _ in 0..count {
                layers.push(black_box(service::layer(&frozen)));
            }
        });
}

/// Measure clear at the supplied workload size.
pub(crate) fn clear(bench: Bencher<'_, '_>, count: u32) {
    let input = growth_words(count);
    bench
        .with_inputs(|| populated(&input))
        .bench_local_refs(|words| service::clear(black_box(words)));
}

/// Measure freeze at the supplied workload size.
pub(crate) fn freeze(bench: Bencher<'_, '_>, count: u32) {
    let input = growth_words(count);
    bench
        .with_inputs(|| populated(&input))
        .bench_local_values(|dict| black_box(service::freeze(dict)));
}

/// Measure share at the supplied workload size.
pub(crate) fn share(bench: Bencher<'_, '_>, count: u32) {
    let input = populated(&growth_words(count));
    bench.bench_local(|| black_box(service::share(&input)));
}

/// Measure seeded at the supplied workload size.
pub(crate) fn seeded(bench: Bencher<'_, '_>, count: u32) {
    let frozen = service::freeze(populated(&growth_words(count)));
    bench.bench_local(|| black_box(service::seeded(&frozen)));
}
