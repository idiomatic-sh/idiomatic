//! Replay the ordered calls on the actual mutable dictionary.
#![expect(
    clippy::inline_modules,
    reason = "native modules connect the package's prescribed Cargo suite and support paths"
)]

use core::convert::Infallible;
use divan::Bencher;
use factory::Call;
use instrumentation::Off;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::intern::types::TextIds;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId, TextLookup};
use std::hint;
use std::path::Path;
/// The benchmark and contract targets share the decoder for the crate-owned capture.
pub(crate) mod factory {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/support/intern/factory.rs"
    ));
}

/// Full reference sequence, including repeated spellings.
pub(crate) struct InternReplay;

/// Buffers and restored dictionary for one independent sample.
pub(crate) struct Input<D> {
    /// Measured symbol operations composed during case registration.
    subject: D,
    /// Restored subject of the measured operation.
    words: Dictionary,
    /// The actual ordered probe sequence.
    calls: Vec<Box<[u8]>>,
    /// Capacity reserved before the measured interval.
    ids: Vec<TextId>,
}

impl<D: InternServicePort> ReplayCase<RecordingKit, D> for InternReplay {
    const OPERATION: OperationId = OperationId::new("symbols.intern");
    type Prepared = Input<D>;
    type Expected = Vec<Call>;
    type Output<'a> = &'a Input<D>;

    fn prepare(
        capture: &Capture,
        kit: D,
    ) -> Result<Preparation<Input<D>, Self::Expected>, ReplayError> {
        let captured = factory::restore(capture)?;
        let ids = Vec::with_capacity(captured.calls.len());
        let calls = captured
            .calls
            .iter()
            .map(|call| call.spelling.clone())
            .collect();
        Ok(Preparation {
            prepared: Input {
                subject: kit,
                words: captured.words,
                calls,
                ids,
            },
            expected: captured.calls,
        })
    }

    fn run(state: &mut Input<D>) -> &Input<D> {
        let symbols = &state.subject;
        for call in &state.calls {
            state
                .ids
                .push(symbols.intern(&mut state.words, call.as_ref().into()));
        }
        state
    }

    fn verify<'a>(expected: &Self::Expected, actual: &'a Input<D>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let symbols = factory::symbols(Off);
        checks.check(
            "assigned-ids",
            (actual
                .ids
                .iter()
                .copied()
                .eq(expected.iter().map(|call| call.expected)))
            .then_some(())
            .ok_or_else(|| ReplayError::new("interned IDs differ from the reference capture")),
        );
        checks.check(
            "spelling-roundtrip",
            (actual.ids.len() == expected.len()
                && actual.ids.iter().zip(expected).all(|(&id, call)| {
                    symbols.text(&actual.words, id) == call.spelling.as_ref().into()
                }))
            .then_some(())
            .ok_or_else(|| {
                ReplayError::new("interned spelling differs from the reference capture")
            }),
        );
    }
}

/// Spellings in their observed order from the same Django capture.
#[expect(
    clippy::expect_used,
    reason = "Divan's registered growth functions cannot propagate an invalid capture; fail the target"
)]
pub(super) fn growth_words(count: u32) -> Vec<Box<[u8]>> {
    let capture = Capture::load(Path::new(factory::MANIFEST)).expect("pinned growth input");
    factory::restore(&capture)
        .expect("valid growth fixture")
        .calls
        .into_iter()
        .take(usize::try_from(count).unwrap_or(usize::MAX))
        .map(|call| call.spelling)
        .collect()
}

/// Fill the measured prefix before Divan begins timing a read operation.
pub(super) fn populated(words: &[Box<[u8]>]) -> Dictionary {
    let symbols = factory::symbols(Off);
    let mut dict = symbols.layer(&FrozenDictionary::default());
    for text in words {
        let _id = symbols.intern(&mut dict, text.as_ref().into());
    }
    dict
}

/// Measure intern at the supplied workload size.
pub(crate) fn intern(bench: Bencher<'_, '_>, count: u32) {
    let symbols = factory::symbols(Off);
    let words = growth_words(count);
    bench
        .with_inputs(|| symbols.layer(&FrozenDictionary::default()))
        .bench_local_refs(|dict| {
            for text in &words {
                let _id = hint::black_box(symbols.intern(dict, text.as_ref().into()));
            }
        });
}

/// Measure reserve at the supplied workload size.
pub(crate) fn reserve(bench: Bencher<'_, '_>, count: u32) {
    let symbols = factory::symbols(Off);
    let words = growth_words(count);
    bench
        .with_inputs(|| symbols.layer(&FrozenDictionary::default()))
        .bench_local_refs(|dict| {
            for text in &words {
                let _id = hint::black_box(symbols.reserve(dict, text.as_ref().into()));
            }
        });
}

/// Measure `intern_all` at the supplied workload size.
pub(crate) fn intern_all(bench: Bencher<'_, '_>, count: u32) {
    let symbols = factory::symbols(Off);
    let words = growth_words(count);
    bench
        .with_inputs(|| {
            (
                symbols.layer(&FrozenDictionary::default()),
                TextIds::from(Vec::with_capacity(words.len())),
            )
        })
        .bench_local_refs(|(dict, ids)| {
            let Ok(()) = symbols.intern_all(dict, words.iter().map(Ok::<_, Infallible>), ids);
            let _ids = hint::black_box(ids);
        });
}

/// Measure base at the supplied workload size.
pub(crate) fn base(bench: Bencher<'_, '_>, count: u32) {
    let symbols = factory::symbols(Off);
    let words = populated(&growth_words(count));
    bench.bench_local(|| {
        for _ in 0..count {
            let _base = hint::black_box(symbols.base(hint::black_box(&words)));
        }
    });
}

/// Measure layer at the supplied workload size.
pub(crate) fn layer(bench: Bencher<'_, '_>, count: u32) {
    let symbols = factory::symbols(Off);
    let frozen = symbols.freeze(populated(&growth_words(count)));
    bench
        .with_inputs(|| Vec::with_capacity(usize::try_from(count).unwrap_or(usize::MAX)))
        .bench_local_refs(|layers| {
            for _ in 0..count {
                layers.push(hint::black_box(symbols.layer(&frozen)));
            }
        });
}

/// Measure clear at the supplied workload size.
pub(crate) fn clear(bench: Bencher<'_, '_>, count: u32) {
    let symbols = factory::symbols(Off);
    let input = growth_words(count);
    bench
        .with_inputs(|| populated(&input))
        .bench_local_refs(|words| symbols.clear(hint::black_box(words)));
}

/// Measure freeze at the supplied workload size.
pub(crate) fn freeze(bench: Bencher<'_, '_>, count: u32) {
    let symbols = factory::symbols(Off);
    let input = growth_words(count);
    bench
        .with_inputs(|| populated(&input))
        .bench_local_values(|dict| hint::black_box(symbols.freeze(dict)));
}

/// Measure share at the supplied workload size.
pub(crate) fn share(bench: Bencher<'_, '_>, count: u32) {
    let symbols = factory::symbols(Off);
    let spellings = growth_words(count);
    let (prefix, suffix) = spellings.split_at(spellings.len() / 2);
    let base = symbols.freeze(populated(prefix));
    bench
        .with_inputs(|| {
            let mut worker = symbols.seeded(&base);
            for text in suffix {
                let _id = symbols.intern(&mut worker, text.as_ref().into());
            }
            worker
        })
        .bench_local_refs(|worker| hint::black_box(symbols.share(worker)));
}

/// Measure seeded at the supplied workload size.
pub(crate) fn seeded(bench: Bencher<'_, '_>, count: u32) {
    let symbols = factory::symbols(Off);
    let frozen = symbols.freeze(populated(&growth_words(count)));
    bench.bench_local(|| hint::black_box(symbols.seeded(&frozen)));
}

/// Replay the first ordinary insertion after the captured initial vocabulary.
pub(crate) struct InsertReplay;
impl<D: InternServicePort> ReplayCase<RecordingKit, D> for InsertReplay {
    const OPERATION: OperationId = OperationId::new("symbols.intern.insert");
    type Prepared = (Dictionary, Box<[u8]>, D);
    type Expected = Call;
    type Output<'a> = (&'a Dictionary, TextId);
    fn prepare(
        capture: &Capture,
        kit: D,
    ) -> Result<Preparation<Self::Prepared, Call>, ReplayError> {
        let symbols = factory::symbols(Off);
        if capture.operation_count(<Self as ReplayCase<RecordingKit, D>>::OPERATION)? != 1 {
            return Err(ReplayError::new("expected one insertion"));
        }
        let captured = factory::restore(capture)?;
        let expected = captured
            .calls
            .into_iter()
            .find(|call| u64::from(u32::from(call.expected)) == captured.initial)
            .ok_or_else(|| ReplayError::new("no first insertion in capture"))?;
        let source = symbols.freeze(captured.words);
        let image = symbols.snapshot_frozen(&source).map_err(|error| {
            ReplayError::new(format!("failed to capture dictionary: {error:?}"))
        })?;
        let restored = symbols.restore_frozen(image).map_err(|error| {
            ReplayError::new(format!("failed to restore captured dictionary: {error:?}"))
        })?;
        if symbols.count(&restored) != symbols.count(&source) {
            return Err(ReplayError::new("snapshot changed slot count"));
        }
        let words = symbols.layer(&restored);
        if symbols.find(&words, expected.spelling.as_ref().into()) != TextLookup::Missing {
            return Err(ReplayError::new("first insertion already present"));
        }
        Ok(Preparation {
            prepared: (words, expected.spelling.clone(), kit),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let symbols = &state.2;
        let id = symbols.intern(&mut state.0, state.1.as_ref().into());
        (&state.0, id)
    }
    fn verify<'a>(expected: &Call, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let symbols = factory::symbols(Off);
        checks.check(
            "inserted-id",
            (actual.1 == expected.expected)
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong new ID")),
        );
        checks.check(
            "inserted-spelling",
            (<&[u8]>::from(symbols.text(actual.0, expected.expected))
                == expected.spelling.as_ref())
            .then_some(())
            .ok_or_else(|| ReplayError::new("wrong new spelling")),
        );
        checks.check(
            "inserted-membership",
            (symbols.find(actual.0, expected.spelling.as_ref().into())
                == TextLookup::Found(expected.expected))
            .then_some(())
            .ok_or_else(|| ReplayError::new("wrong new membership")),
        );
    }
}
