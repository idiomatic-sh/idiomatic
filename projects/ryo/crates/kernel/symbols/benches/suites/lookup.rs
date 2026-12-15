//! Reconstruct the actual read-only portion of the reference call stream.

use super::intern::builder::restore;

use ryo_replay::{Capture, OperationId, Preparation, ReplayCase, ReplayError};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{BodyMatch, TextId, TextLookup};

/// Consecutive ordinary hits on the reference dictionary.
pub(crate) struct LookupReplay;

/// Reconstructed dictionary and its hit sequence.
pub(crate) struct Input<D> {
    /// Measured symbol operations composed during case registration.
    subject: D,
    /// Restored subject of the measured operation.
    words: Dictionary,
    /// The actual ordered probe sequence.
    calls: Vec<Box<[u8]>>,
    /// Result buffer allocated during preparation.
    answers: Vec<TextLookup>,
}

impl<D: ryo_symbols::intern::interface::InternServicePort> ReplayCase<ryo_replay::RecordingKit, D>
    for LookupReplay
{
    const OPERATION: OperationId = OperationId::new("symbols.lookup");
    type Prepared = Input<D>;
    type Expected = Vec<TextLookup>;
    type Output<'a> = &'a [TextLookup];

    fn prepare(
        capture: &Capture,
        kit: D,
    ) -> Result<Preparation<Input<D>, Vec<TextLookup>>, ReplayError> {
        let symbols = ryo_symbols::factory::new(instrumentation::Off);
        let mut captured = restore(capture)?;
        let mut all = captured.calls.into_iter();
        for call in all.by_ref().take(captured.hits.start) {
            if symbols.intern(&mut captured.words, call.spelling.as_ref().into()) != call.expected {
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
                subject: kit,
                words: captured.words,
                calls: calls.into_iter().map(|call| call.spelling).collect(),
                answers,
            },
            expected,
        })
    }

    fn run(state: &mut Input<D>) -> &[TextLookup] {
        let symbols = &state.subject;
        for call in &state.calls {
            state
                .answers
                .push(symbols.find(&state.words, call.as_ref().into()));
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

use std::hint::black_box;

/// Measure count at the supplied workload size.
pub(crate) fn count(bench: Bencher<'_, '_>, size: u32) {
    let symbols = ryo_symbols::factory::new(instrumentation::Off);
    let dict = populated(&growth_words(size));
    bench.bench_local(|| {
        for _ in 0..size {
            let _count = black_box(symbols.count(black_box(&dict)));
        }
    });
}

/// Measure find at the supplied workload size.
pub(crate) fn find(bench: Bencher<'_, '_>, size: u32) {
    let symbols = ryo_symbols::factory::new(instrumentation::Off);
    let words = growth_words(size);
    let dict = populated(&words);
    bench.bench_local(|| {
        for text in &words {
            let _id = black_box(symbols.find(&dict, text.as_ref().into()));
        }
    });
}

/// Measure text at the supplied workload size.
pub(crate) fn text(bench: Bencher<'_, '_>, size: u32) {
    let symbols = ryo_symbols::factory::new(instrumentation::Off);
    let words = growth_words(size);
    let mut dict = populated(&words);
    let ids: Vec<TextId> = words
        .iter()
        .map(|word| symbols.intern(&mut dict, word.as_ref().into()))
        .collect();
    bench.bench_local(|| {
        for &id in &ids {
            let _text = black_box(symbols.text(&dict, id));
        }
    });
}

/// Measure same at the supplied workload size.
pub(crate) fn same(bench: Bencher<'_, '_>, size: u32) {
    let symbols = ryo_symbols::factory::new(instrumentation::Off);
    let frozen = symbols.freeze(populated(&growth_words(size)));
    let cloned = frozen.clone();
    bench.bench_local(|| {
        for _ in 0..size {
            let _match = black_box(BodyMatch::from((black_box(&frozen), black_box(&cloned))));
        }
    });
}

/// Resolve the first known hit after replaying the original insertion prefix.
pub(crate) struct FindReplay;
impl<D: ryo_symbols::intern::interface::InternServicePort> ReplayCase<ryo_replay::RecordingKit, D>
    for FindReplay
{
    const OPERATION: OperationId = OperationId::new("symbols.lookup.hit");
    type Prepared = (Dictionary, Box<[u8]>, D);
    type Expected = super::intern::builder::Call;
    type Output<'a> = (&'a Dictionary, TextLookup);
    fn prepare(
        capture: &Capture,
        kit: D,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let symbols = ryo_symbols::factory::new(instrumentation::Off);
        if capture.operation_count(<Self as ReplayCase<ryo_replay::RecordingKit, D>>::OPERATION)?
            != 1
        {
            return Err(ReplayError::new("expected one lookup"));
        }
        let captured = restore(capture)?;
        let mut words = symbols.layer(&symbols.freeze(captured.words));
        let mut calls = captured.calls.into_iter();
        for call in calls.by_ref().take(captured.hits.start) {
            if symbols.intern(&mut words, call.spelling.as_ref().into()) != call.expected {
                return Err(ReplayError::new("wrong lookup prestate"));
            }
        }
        let expected = calls
            .next()
            .ok_or_else(|| ReplayError::new("missing lookup hit"))?;
        Ok(Preparation {
            prepared: (words, expected.spelling.clone(), kit),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let symbols = &state.2;
        (&state.0, symbols.find(&state.0, state.1.as_ref().into()))
    }
    fn verify<'a>(
        expected: &Self::Expected,
        actual: Self::Output<'a>,
        checks: &mut ryo_replay::OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        let symbols = ryo_symbols::factory::new(instrumentation::Off);
        checks.check(
            "found-id",
            (actual.1 == TextLookup::Found(expected.expected))
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong lookup answer")),
        );
        checks.check(
            "found-spelling",
            (<&[u8]>::from(symbols.text(actual.0, expected.expected))
                == expected.spelling.as_ref())
            .then_some(())
            .ok_or_else(|| ReplayError::new("wrong spelling")),
        );
    }
}

impl ryo_replay::Counterexample<LookupReplay> for TextLookup {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = match *self {
            Self::Missing => Self::Found(0_u32.into()),
            Self::Found(_) => Self::Missing,
        };
        Ok(())
    }
}
