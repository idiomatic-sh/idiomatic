//! Reconstruct the actual read-only portion of the reference call stream.

use super::intern::builder::restore;
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, Preparation, ReplayCase, ReplayError};
use ryo_symbols::{Dictionary, Intern as _, Lookup as _, TextLookup};

/// Consecutive ordinary hits on the reference dictionary.
pub(crate) struct LookupReplay;

/// Reconstructed dictionary and its hit sequence.
pub(crate) struct Input {
    /// Restored subject of the measured operation.
    words: Dictionary,
    /// The actual ordered probe sequence.
    calls: Vec<Box<[u8]>>,
    /// Result buffer allocated during preparation.
    answers: Vec<TextLookup>,
}

impl<I: Instruments> ReplayCase<I> for LookupReplay {
    const OPERATION: OperationId = OperationId::new("symbols.lookup");
    type Prepared = Input;
    type Expected = Vec<TextLookup>;
    type Output<'a> = &'a [TextLookup];

    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Input, Vec<TextLookup>>, ReplayError> {
        let mut captured = restore(capture)?;
        let mut all = captured.calls.into_iter();
        for call in all.by_ref().take(captured.hits.start) {
            if captured.words.intern(call.spelling.as_ref().into()) != call.expected {
                return Err(ReplayError::new(
                    "lookup prestate differs from the reference",
                ));
            }
        }
        let calls: Vec<_> = all.take(captured.hits.len()).collect();
        let expected = calls
            .iter()
            .map(|call| TextLookup::Found(call.expected))
            .collect();
        let answers = Vec::with_capacity(calls.len());
        Ok(Preparation {
            prepared: Input {
                words: captured.words,
                calls: calls.into_iter().map(|call| call.spelling).collect(),
                answers,
            },
            expected,
        })
    }

    fn run(state: &mut Input) -> &[TextLookup] {
        for call in &state.calls {
            state.answers.push(state.words.find(call.as_ref().into()));
        }
        &state.answers
    }

    fn verify<'a>(
        expected: &Vec<TextLookup>,
        actual: &'a [TextLookup],
        checks: &mut ryo_replay::OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        checks.check(
            "lookup-replies",
            (actual == expected).then_some(()).ok_or_else(|| {
                ReplayError::new("lookup answers differ from the reference capture")
            }),
        );
    }
}

use super::intern::{growth_words, populated};
use divan::Bencher;
use ryo_symbols::{TextId, intern::service::freeze, lookup::service::same as same_body};
use std::hint::black_box;

/// Measure count at the supplied workload size.
pub(crate) fn count(bench: Bencher<'_, '_>, size: u32) {
    let dict = populated(&growth_words(size));
    bench.bench_local(|| {
        for _ in 0..size {
            let _count = black_box(black_box(&dict).count());
        }
    });
}

/// Measure find at the supplied workload size.
pub(crate) fn find(bench: Bencher<'_, '_>, size: u32) {
    let words = growth_words(size);
    let dict = populated(&words);
    bench.bench_local(|| {
        for text in &words {
            let _id = black_box(dict.find(text.as_ref().into()));
        }
    });
}

/// Measure text at the supplied workload size.
pub(crate) fn text(bench: Bencher<'_, '_>, size: u32) {
    let words = growth_words(size);
    let mut dict = populated(&words);
    let ids: Vec<TextId> = words
        .iter()
        .map(|word| dict.intern(word.as_ref().into()))
        .collect();
    bench.bench_local(|| {
        for &id in &ids {
            let _text = black_box(dict.text(id));
        }
    });
}

/// Measure same at the supplied workload size.
pub(crate) fn same(bench: Bencher<'_, '_>, size: u32) {
    let frozen = freeze(populated(&growth_words(size)));
    let cloned = frozen.clone();
    bench.bench_local(|| {
        for _ in 0..size {
            let _match = black_box(same_body(black_box(&frozen), black_box(&cloned)));
        }
    });
}
