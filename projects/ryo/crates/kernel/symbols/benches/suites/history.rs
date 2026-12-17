//! Retain and query independent worker histories on the Django spellings.
use super::intern;
use super::intern::builder;
use super::intern::builder::Call;
use divan::Bencher;
use instrumentation::Off;
use ryo_replay::{Counterexample, OracleChecks, RecordingKit};
use ryo_symbols::history::interface::HistoryServicePort;
use ryo_symbols::history::types::{HistoryPart, WriterLine};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::{FragmentHistory, SpellingHash, TextBytes, VisibleSlots};
use ryo_symbols::probe::interface::ProbeServicePort as _;
use std::collections::HashSet;
use std::hint;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ryo_replay::{Capture, OperationId, Preparation, ReplayCase, ReplayError};
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId, TextLookup};

/// Replay derived siblings against the historical dictionary answers.
pub(crate) struct HistoryReplay;

/// Capture and buffers for a single pair of independent workers.
pub(crate) struct Input<D> {
    /// Measured symbol operations composed during case registration.
    subject: D,
    /// Two independent writes for each original intern call.
    workers: [Dictionary; 2],
    /// Original ordered byte inputs.
    calls: Vec<Box<[u8]>>,
    /// Read-before-write and assigned ID for each sibling.
    answers: Vec<[(TextLookup, TextId); 2]>,
    /// Immutable states retained at every 512-call boundary.
    views: Vec<[FrozenDictionary; 2]>,
}

/// Expected starting vocabulary size, per-call results, and first-insert count.
#[derive(Eq, PartialEq)]
pub(crate) struct ExpectedHistory {
    /// Original byte spellings and observed numeric results, kept out of the measured state.
    calls: Vec<Call>,
    /// Vocabulary count before the captured calls begin.
    initial: u64,
    /// Expected membership before interning and assigned ID for each call.
    answers: Vec<(TextLookup, TextId)>,
    /// Number of first-insert misses observed across the captured calls.
    misses: usize,
}

impl<D: InternServicePort> ReplayCase<RecordingKit, D> for HistoryReplay {
    const OPERATION: OperationId = OperationId::new("symbols.snapshot");
    type Prepared = Input<D>;
    type Expected = ExpectedHistory;
    type Output<'a> = &'a Input<D>;

    fn prepare(
        capture: &Capture,
        kit: D,
    ) -> Result<Preparation<Input<D>, Self::Expected>, ReplayError> {
        let symbols = builder::symbols(Off);
        let captured = builder::restore(capture)?;
        let source = symbols.freeze(captured.words);
        let initial = captured.initial;
        let mut next = initial;
        if captured.calls.is_empty() {
            return Err(ReplayError::new(
                "snapshot replay requires a non-empty capture",
            ));
        }
        let mut answers = Vec::with_capacity(captured.calls.len());
        let mut misses = 0_usize;
        for call in &captured.calls {
            let assigned = u64::from(u32::from(call.expected));
            if assigned > next {
                return Err(ReplayError::new(
                    "captured dictionary IDs must be contiguous",
                ));
            }
            let before = if assigned == next {
                next += 1;
                misses += 1;
                TextLookup::Missing
            } else {
                TextLookup::Found(call.expected)
            };
            answers.push((before, call.expected));
        }
        Ok(Preparation {
            prepared: Input {
                subject: kit,
                workers: [symbols.layer(&source), symbols.seeded(&source)],
                answers: Vec::with_capacity(captured.calls.len()),
                views: Vec::with_capacity(captured.calls.len().div_ceil(512)),
                calls: captured
                    .calls
                    .iter()
                    .map(|call| call.spelling.clone())
                    .collect(),
            },
            expected: ExpectedHistory {
                calls: captured.calls,
                initial,
                answers,
                misses,
            },
        })
    }

    fn run(state: &mut Input<D>) -> &Input<D> {
        let symbols = &state.subject;
        for (index, batch) in state.calls.chunks(512).enumerate() {
            state
                .views
                .push(state.workers.each_ref().map(|words| symbols.share(words)));
            let [left, right] = &mut state.workers;
            let (first, second) = if index.is_multiple_of(2) {
                (left, right)
            } else {
                (right, left)
            };
            for call in batch {
                let spelling = call.as_ref().into();
                let earlier = (
                    symbols.find(&*first, spelling),
                    symbols.intern(first, spelling),
                );
                let later = (
                    symbols.find(&*second, spelling),
                    symbols.intern(second, spelling),
                );
                state.answers.push([earlier, later]);
            }
        }
        state
    }

    fn verify<'a>(expected: &Self::Expected, actual: &'a Input<D>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let symbols = builder::symbols(Off);
        let answered = actual.answers.len() == expected.answers.len()
            && actual.calls.len() == expected.answers.len();
        let membership = actual
            .answers
            .iter()
            .zip(&expected.answers)
            .all(|(both, (before, _))| both.iter().all(|(observed, _)| observed == before));
        let ids = actual
            .answers
            .iter()
            .zip(&expected.answers)
            .all(|(both, (_, id))| both.iter().all(|(_, observed)| observed == id));
        let spellings = expected.calls.iter().all(|call| {
            actual
                .workers
                .iter()
                .all(|worker| symbols.text(worker, call.expected) == call.spelling.as_ref().into())
        });
        let mut check = |name, matched: bool, message| {
            checks.check(
                name,
                matched
                    .then_some(())
                    .ok_or_else(|| ReplayError::new(message)),
            );
        };
        check(
            "sibling-membership",
            answered && membership,
            "a sibling saw the wrong membership before interning",
        );
        check(
            "sibling-assigned-ids",
            answered && ids,
            "a sibling assigned a different ID",
        );
        check(
            "sibling-spellings",
            answered && spellings,
            "a sibling ID did not resolve to the original bytes",
        );

        let complete = actual.views.len() == expected.answers.len().div_ceil(512);
        let mut limits_match = complete;
        let mut membership_matches = complete;
        let mut bytes_match = complete;
        let mut limit = expected.initial;
        for (views, batch) in actual.views.iter().zip(expected.answers.chunks(512)) {
            for snapshot in views {
                limits_match &= u64::from(symbols.count(snapshot)) == limit;
                for call in &expected.calls {
                    let spelling = call.spelling.as_ref().into();
                    let visible = u64::from(u32::from(call.expected)) < limit;
                    let answer = if visible {
                        TextLookup::Found(call.expected)
                    } else {
                        TextLookup::Missing
                    };
                    membership_matches &= symbols.find(snapshot, spelling) == answer;
                    if visible {
                        bytes_match &= symbols.text(snapshot, call.expected) == spelling;
                    }
                }
            }
            limit += batch
                .iter()
                .filter(|(before, _)| *before == TextLookup::Missing)
                .fold(0_u64, |count, _| count + 1);
        }
        check(
            "snapshot-id-limits",
            limits_match,
            "a snapshot retained the wrong prefix length",
        );
        check(
            "snapshot-membership",
            answered && membership_matches,
            "a snapshot exposed the wrong ID or visibility",
        );
        check(
            "snapshot-spellings",
            answered && bytes_match,
            "a visible snapshot ID returned different bytes",
        );
        check(
            "first-insert-count",
            actual
                .answers
                .iter()
                .filter(|both| both[0].0 == TextLookup::Missing)
                .count()
                == expected.misses
                && actual
                    .answers
                    .iter()
                    .filter(|both| both[1].0 == TextLookup::Missing)
                    .count()
                    == expected.misses,
            "each worker must observe the captured count of first-insert misses",
        );
    }
}

/// Freeze and retain a view after each new spelling while a worker keeps writing.
/// Distinct spellings from the captured Django calls force every iteration to actually append.
pub(crate) fn retained_shares(bench: Bencher<'_, '_>, count: u32) {
    let symbols = builder::symbols(Off);
    let input = distinct_growth_words(count);
    let needed = input.len();
    bench
        .with_inputs(|| {
            (
                symbols.layer(&FrozenDictionary::default()),
                Vec::with_capacity(needed),
            )
        })
        .bench_local_refs(|(worker, views)| {
            for text in &input {
                let _id = hint::black_box(symbols.intern(worker, text.as_ref().into()));
                views.push(hint::black_box(symbols.share(worker)));
            }
        });
}

/// Keep the first occurrence of each real spelling in capture order.
fn distinct_growth_words(count: u32) -> Vec<Box<[u8]>> {
    let mut seen = HashSet::new();
    let words = intern::growth_words(u32::MAX);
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
    let symbols = builder::symbols(Off);
    let words = distinct_growth_words(count + 127);
    let (seed_input, edits) = words.split_at(usize::try_from(count - 1).unwrap_or_default());
    bench
        .with_inputs(|| {
            let mut worker = symbols.layer(&FrozenDictionary::default());
            for word in seed_input {
                let _id = symbols.intern(&mut worker, word.as_ref().into());
                let _snapshot = symbols.share(&worker);
            }
            (symbols.freeze(worker), Vec::with_capacity(WORKERS * EDITS))
        })
        .bench_local_refs(|(seed, results)| {
            for calls in edits.as_chunks::<EDITS>().0 {
                let mut worker = symbols.layer(seed);
                for call in calls {
                    let _id = hint::black_box(symbols.intern(&mut worker, call.as_ref().into()));
                    results.push(hint::black_box(symbols.share(&worker)));
                }
            }
        });
}

/// Start each generation as a fresh worker over its predecessor's frozen dictionary.
pub(crate) fn single_child_layers(bench: Bencher<'_, '_>, count: u32) {
    let symbols = builder::symbols(Off);
    let words = distinct_growth_words(count + 256);
    let (initial, additions) = words.split_at(256);
    let root = symbols.freeze(intern::populated(initial));
    bench
        .with_inputs(|| (root.clone(), Vec::with_capacity(additions.len())))
        .bench_local_refs(|(parent, held)| {
            for text in additions {
                let mut worker = symbols.layer(parent);
                let _id = hint::black_box(symbols.intern(&mut worker, text.as_ref().into()));
                let child = hint::black_box(symbols.freeze(worker));
                held.push(std::mem::replace(parent, child));
            }
        });
}

/// Observe the selected history across a child publication and a subsequent read.
/// This decorator runs during verification only, outside the measured replay.
#[derive(Clone)]
struct ObservedHistory<H> {
    /// The production membership index.
    inner: H,
    /// The child published its parent's sealed suffix.
    published: Arc<AtomicBool>,
    /// A historical lookup returned the captured parent ID.
    found: Arc<AtomicBool>,
    /// ID assigned by the captured reference.
    expected: TextId,
}

impl<H: HistoryServicePort> HistoryServicePort for ObservedHistory<H> {
    type Instruments = H::Instruments;

    fn publish_history(
        &self,
        prior: &FragmentHistory,
        part: HistoryPart<'_>,
        line: WriterLine,
    ) -> FragmentHistory {
        let history = self.inner.publish_history(prior, part, line);
        self.published.store(true, Ordering::Relaxed);
        history
    }

    fn historical_find(
        &self,
        history: &FragmentHistory,
        text: TextBytes<'_>,
        hash: SpellingHash,
        limit: VisibleSlots,
    ) -> TextLookup {
        let answer = self.inner.historical_find(history, text, hash, limit);
        if answer == TextLookup::Found(self.expected) {
            self.found.store(true, Ordering::Relaxed);
        }
        answer
    }
}

/// Advancing the branch must move its newest ordinary spelling into history.
fn verify_child(parent: &FrozenDictionary, newest: &Call) -> Result<(), ReplayError> {
    let observed = ObservedHistory {
        inner: ryo_symbols::history::factory::new(Off),
        published: Arc::default(),
        found: Arc::default(),
        expected: newest.expected,
    };
    let lookup = ryo_symbols::lookup::factory::new(Off, observed);
    let history = lookup.history().clone();
    let symbols = ryo_symbols::factory::new(Off, lookup);
    let mut child = symbols.layer(parent);
    let text = TextBytes::from(newest.spelling.as_ref());
    let _reserved = symbols.reserve(&mut child, text);
    let frozen = symbols.freeze(child);
    history.found.store(false, Ordering::Relaxed);
    if !history.published.load(Ordering::Relaxed)
        || symbols.find(&frozen, text) != TextLookup::Found(newest.expected)
        || !history.found.load(Ordering::Relaxed)
    {
        return Err(ReplayError::new(
            "child failed to recover the captured ID from history",
        ));
    }
    Ok(())
}

/// Index a shared suffix while publishing a child of a retained snapshot.
pub(crate) struct PublishReplay;
impl<D: InternServicePort> ReplayCase<RecordingKit, D> for PublishReplay {
    const OPERATION: OperationId = OperationId::new("symbols.history.publish");
    type Prepared = (Dictionary, FrozenDictionary, D);
    type Expected = (Vec<Call>, Call);
    type Output<'a> = (FrozenDictionary, &'a FrozenDictionary);
    fn prepare(
        capture: &Capture,
        kit: D,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let symbols = builder::symbols(Off);
        if capture.operation_count(<Self as ReplayCase<RecordingKit, D>>::OPERATION)? != 1 {
            return Err(ReplayError::new("expected one history publication"));
        }
        let captured = builder::restore(capture)?;
        let mut words = symbols.layer(&symbols.freeze(captured.words));
        let mut next = captured.initial;
        let mut inserted = Vec::new();
        for call in captured.calls {
            if u64::from(u32::from(call.expected)) == next {
                inserted.push(call);
                next += 1;
                if inserted.len() == 4 {
                    break;
                }
            }
        }
        if inserted.len() != 4 {
            return Err(ReplayError::new("need four captured insertions"));
        }
        let newest = inserted
            .pop()
            .ok_or_else(|| ReplayError::new("missing child spelling"))?;
        for (index, call) in inserted.iter().enumerate() {
            if index == 1 {
                let _seed = symbols.share(&words);
            }
            if symbols.intern(&mut words, call.spelling.as_ref().into()) != call.expected {
                return Err(ReplayError::new("wrong parent slot"));
            }
        }
        let retained = symbols.share(&words);
        if symbols.intern(&mut words, newest.spelling.as_ref().into()) != newest.expected {
            return Err(ReplayError::new("wrong child slot"));
        }
        Ok(Preparation {
            prepared: (words, retained, kit),
            expected: (inserted, newest),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let symbols = &state.2;
        (symbols.share(&state.0), &state.1)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let symbols = builder::symbols(Off);
        let found = |view: &FrozenDictionary, call: &Call| {
            symbols.find(view, call.spelling.as_ref().into()) == TextLookup::Found(call.expected)
        };
        let spelled = |view: &FrozenDictionary, call: &Call| {
            <&[u8]>::from(symbols.text(view, call.expected)) == call.spelling.as_ref()
        };
        checks.check(
            "published-membership",
            expected
                .0
                .iter()
                .all(|call| found(&actual.0, call))
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong historical ID")),
        );
        checks.check(
            "published-spelling",
            expected
                .0
                .iter()
                .all(|call| spelled(&actual.0, call))
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong historical spelling")),
        );
        checks.check(
            "newest-membership",
            (found(&actual.0, &expected.1) && spelled(&actual.0, &expected.1))
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong newest suffix")),
        );
        checks.check("child-history", verify_child(&actual.0, &expected.1));
        checks.check(
            "retained-prefix",
            (expected
                .0
                .iter()
                .all(|call| found(actual.1, call) && spelled(actual.1, call))
                && symbols.find(actual.1, expected.1.spelling.as_ref().into())
                    == TextLookup::Missing)
                .then_some(())
                .ok_or_else(|| ReplayError::new("changed retained view")),
        );
    }
}

impl<Owner: ?Sized> Counterexample<Owner> for ExpectedHistory {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.misses ^= 1;
        Ok(())
    }
}

impl<Owner: ?Sized> Counterexample<Owner> for Call {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.expected = (u32::from(self.expected) ^ 1).into();
        Ok(())
    }
}
