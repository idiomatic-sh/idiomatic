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
use ryo_replay::{Capture, OperationId, Preparation, RecordingKit, ReplayCase, ReplayError};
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

    fn prepare(
        capture: &Capture,
        _kit: RecordingKit,
    ) -> Result<Preparation<Input, Vec<TextId>>, ReplayError> {
        let captured = restore(capture)?;
        let ids = Vec::with_capacity(captured.calls.len());
        let expected = captured.calls.iter().map(|call| call.expected).collect();
        Ok(Preparation {
            prepared: Input {
                words: captured.words,
                calls: captured.calls,
                ids,
            },
            expected,
        })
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
pub(super) fn populated(words: &[Box<[u8]>]) -> Dictionary {
    let mut dict = service::layer(&FrozenDictionary::default());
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
        .with_inputs(|| Vec::with_capacity(usize::try_from(count).unwrap_or(usize::MAX)))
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
    let spellings = growth_words(count);
    let (prefix, suffix) = spellings.split_at(spellings.len() / 2);
    let base = service::freeze(populated(prefix));
    bench
        .with_inputs(|| {
            let mut worker = service::seeded(&base);
            for text in suffix {
                let _id = worker.intern(text.as_ref().into());
            }
            worker
        })
        .bench_local_refs(|worker| black_box(service::share(worker)));
}

/// Freeze and retain a view after each new spelling while a worker keeps writing.
/// Distinct spellings from the captured Django calls force every iteration to actually append.
pub(crate) fn retained_shares(bench: Bencher<'_, '_>, count: u32) {
    let input = distinct_growth_words(count);
    let needed = input.len();
    bench
        .with_inputs(|| {
            (
                service::layer(&FrozenDictionary::default()),
                Vec::with_capacity(needed),
            )
        })
        .bench_local_refs(|(worker, views)| {
            for text in &input {
                let _id = black_box(worker.intern(text.as_ref().into()));
                views.push(black_box(service::share(worker)));
            }
        });
}

/// Measure seeded at the supplied workload size.
pub(crate) fn seeded(bench: Bencher<'_, '_>, count: u32) {
    let frozen = service::freeze(populated(&growth_words(count)));
    bench.bench_local(|| black_box(service::seeded(&frozen)));
}

/// Keep the first occurrence of each real spelling in capture order.
fn distinct_growth_words(count: u32) -> Vec<Box<[u8]>> {
    let mut seen = std::collections::HashSet::new();
    let words = growth_words(u32::MAX);
    let needed = usize::try_from(count).unwrap_or(usize::MAX);
    let distinct: Vec<_> = words
        .iter()
        .map(AsRef::<[u8]>::as_ref)
        .filter(|&word| seen.insert(word))
        .take(needed)
        .map(Box::<[u8]>::from)
        .collect();
    assert_eq!(distinct.len(), needed, "enough distinct captured spellings");
    distinct
}

/// Sixteen workers branch from the same N-1 fragmented seed; eight snapshots per worker
/// cross multiple private carry boundaries. The interval includes the seed's first normalization.
pub(crate) fn shared_seed_workers(bench: Bencher<'_, '_>, count: u32) {
    const WORKERS: usize = 16;
    const EDITS: usize = 8;
    let words = distinct_growth_words(count + 127);
    let (seed_input, edits) = words.split_at(usize::try_from(count - 1).unwrap_or_default());
    bench
        .with_inputs(|| {
            let mut worker = service::layer(&FrozenDictionary::default());
            for word in seed_input {
                let _id = worker.intern(word.as_ref().into());
                let _snapshot = service::share(&worker);
            }
            (service::freeze(worker), Vec::with_capacity(WORKERS * EDITS))
        })
        .bench_local_refs(|(seed, results)| {
            for calls in edits.as_chunks::<EDITS>().0 {
                let mut worker = service::layer(seed);
                for call in calls {
                    let _id = black_box(worker.intern(call.as_ref().into()));
                    results.push(black_box(service::share(&worker)));
                }
            }
        });
}

/// Start each generation as a fresh worker over its predecessor's frozen dictionary.
pub(crate) fn single_child_layers(bench: Bencher<'_, '_>, count: u32) {
    let words = distinct_growth_words(count + 256);
    let (initial, additions) = words.split_at(256);
    let root = service::freeze(populated(initial));
    bench
        .with_inputs(|| (root.clone(), Vec::with_capacity(additions.len())))
        .bench_local_refs(|(parent, held)| {
            for text in additions {
                let mut worker = service::layer(parent);
                let _id = black_box(worker.intern(text.as_ref().into()));
                let child = black_box(service::freeze(worker));
                held.push(std::mem::replace(parent, child));
            }
        });
}
