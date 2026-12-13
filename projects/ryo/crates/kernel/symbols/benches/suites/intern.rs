//! Replay the ordered calls on the actual mutable dictionary.
#![expect(
    clippy::inline_modules,
    reason = "native modules connect the package's prescribed Cargo suite and support paths"
)]

/// The benchmark and contract targets share the decoder for the crate-owned capture.
pub(crate) mod builder {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/support/intern/builder.rs"
    ));
}

use builder::{Call, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, Preparation, ReplayCase, ReplayError};
use ryo_symbols::{Dictionaries as _, DictionaryFactory};
use ryo_symbols::{Dictionary, Intern as _, Lookup as _, TextId};

/// Full reference sequence, including repeated spellings.
pub(crate) struct InternReplay;

/// Buffers and restored dictionary for one independent sample.
pub(crate) struct Input {
    /// Restored subject of the measured operation.
    words: Dictionary<instrumentation::Off>,
    /// The actual ordered probe sequence.
    calls: Vec<Box<[u8]>>,
    /// Capacity reserved before the measured interval.
    ids: Vec<TextId>,
}

impl<I: Instruments> ReplayCase<I> for InternReplay {
    const OPERATION: OperationId = OperationId::new("symbols.intern");
    type Prepared = Input;
    type Expected = Vec<Call>;
    type Output<'a> = &'a Input;

    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Input, Self::Expected>, ReplayError> {
        let captured = restore(capture)?;
        let ids = Vec::with_capacity(captured.calls.len());
        let calls = captured
            .calls
            .iter()
            .map(|call| call.spelling.clone())
            .collect();
        Ok(Preparation {
            prepared: Input {
                words: captured.words,
                calls,
                ids,
            },
            expected: captured.calls,
        })
    }

    fn run(state: &mut Input) -> &Input {
        for call in &state.calls {
            state.ids.push(state.words.intern(call.as_ref().into()));
        }
        state
    }

    fn verify<'a>(
        expected: &Self::Expected,
        actual: &'a Input,
        checks: &mut ryo_replay::OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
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
                && actual
                    .ids
                    .iter()
                    .zip(expected)
                    .all(|(&id, call)| actual.words.text(id) == call.spelling.as_ref().into()))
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
    let capture =
        Capture::load(std::path::Path::new(builder::MANIFEST)).expect("pinned growth input");
    restore(&capture)
        .expect("valid growth fixture")
        .calls
        .into_iter()
        .take(usize::try_from(count).unwrap_or(usize::MAX))
        .map(|call| call.spelling)
        .collect()
}

/// Fill the measured prefix before Divan begins timing a read operation.
pub(super) fn populated(words: &[Box<[u8]>]) -> Dictionary<instrumentation::Off> {
    let mut dict = DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    for text in words {
        let _id = dict.intern(text.as_ref().into());
    }
    dict
}

use divan::Bencher;
use ryo_symbols::{FrozenDictionary, intern::service};
use std::hint::black_box;

/// Measure intern at the supplied workload size.
pub(crate) fn intern(bench: Bencher<'_, '_>, count: u32) {
    let words = growth_words(count);
    bench
        .with_inputs(|| {
            DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default())
        })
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
        .with_inputs(|| {
            DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default())
        })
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
        .with_inputs(|| {
            DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default())
        })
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
        .with_inputs(|| Vec::with_capacity(usize::try_from(count).unwrap_or(usize::MAX)))
        .bench_local_refs(|layers| {
            for _ in 0..count {
                layers.push(black_box(
                    DictionaryFactory::new(instrumentation::Off).layer(&frozen),
                ));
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
    let spellings = growth_words(count);
    let (prefix, suffix) = spellings.split_at(spellings.len() / 2);
    let base = service::freeze(populated(prefix));
    bench
        .with_inputs(|| {
            let mut worker = DictionaryFactory::new(instrumentation::Off).seeded(&base);
            for text in suffix {
                let _id = worker.intern(text.as_ref().into());
            }
            worker
        })
        .bench_local_refs(|worker| black_box(service::share(worker)));
}

/// Measure seeded at the supplied workload size.
pub(crate) fn seeded(bench: Bencher<'_, '_>, count: u32) {
    let frozen = service::freeze(populated(&growth_words(count)));
    bench.bench_local(|| black_box(DictionaryFactory::new(instrumentation::Off).seeded(&frozen)));
}

/// Replay the first ordinary insertion after the captured initial vocabulary.
pub(crate) struct InsertReplay;
impl ReplayCase<ryo_replay::RecordingKit> for InsertReplay {
    const OPERATION: OperationId = OperationId::new("symbols.intern.insert");
    type Prepared = (Dictionary<ryo_replay::ComponentKit>, Box<[u8]>);
    type Expected = Call;
    type Output<'a> = (&'a Dictionary<ryo_replay::ComponentKit>, TextId);
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Call>, ReplayError> {
        if capture.operation_count(Self::OPERATION)? != 1 {
            return Err(ReplayError::new("expected one insertion"));
        }
        let captured = restore(capture)?;
        let expected = captured
            .calls
            .into_iter()
            .find(|call| u64::from(u32::from(call.expected)) == captured.initial)
            .ok_or_else(|| ReplayError::new("no first insertion in capture"))?;
        let words = DictionaryFactory::new(kit.at_point("symbols.intern"))
            .layer(&ryo_symbols::freeze(captured.words));
        if words.find(expected.spelling.as_ref().into()) != ryo_symbols::TextLookup::Missing {
            return Err(ReplayError::new("first insertion already present"));
        }
        Ok(Preparation {
            prepared: (words, expected.spelling.clone()),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let id = state.0.intern(state.1.as_ref().into());
        (&state.0, id)
    }
    fn verify<'a>(expected: &Call, actual: Self::Output<'a>, checks: &mut ryo_replay::OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "inserted-id",
            (actual.1 == expected.expected)
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong new ID")),
        );
        checks.check(
            "inserted-spelling",
            (<&[u8]>::from(actual.0.text(expected.expected)) == expected.spelling.as_ref())
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong new spelling")),
        );
        checks.check(
            "inserted-membership",
            (actual.0.find(expected.spelling.as_ref().into())
                == ryo_symbols::TextLookup::Found(expected.expected))
            .then_some(())
            .ok_or_else(|| ReplayError::new("wrong new membership")),
        );
    }
}
