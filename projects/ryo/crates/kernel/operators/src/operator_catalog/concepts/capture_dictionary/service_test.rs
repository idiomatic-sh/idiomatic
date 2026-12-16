//! Exercise the file loan and its reusable buffers across successive lookups.
use super::interface::{CaptureDictionaryServicePort, CaptureDictionarySessionServicePort as _};
use super::types::{CaptureLookup, SlotOrdinal};
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::execution_policies::service_test::{Loans, TracePolicy};
use crate::operator_catalog::concepts::capture_walk::interface::{
    CaptureWalkServicePort, CaptureWalkSessionServicePort,
};
use crate::operator_catalog::concepts::capture_walk::types::{
    PathFragment, PatternFragment, SlotRange,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::service_test::{Calls, ScanRecorder};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::lookup::types::{TextBytes, TextCount};
use ryo_table::table::types::{CellKind, Count};
use std::fmt::Debug;
use std::sync::Arc;
use std::sync::atomic::Ordering;

#[test]
fn capture_dictionary_recovers_after_invalid_keys_and_a_non_utf8_spelling() {
    let lookups = Recorder::default();
    let walks = Recorder::default();
    check(&super::factory::new(
        recorder("symbol lookup", &lookups),
        traversal(&walks),
    ));
    verify_calls(&lookups, &walks);
}

#[test]
fn shared_recorder_distinguishes_all_lookups_from_only_successful_walks() {
    let events = Recorder::default();
    check(&super::factory::new(
        recorder("symbol lookup", &events),
        traversal(&events),
    ));
    verify_calls(&events, &events);
}

fn recorder(scope: &'static str, events: &Recorder) -> ScanRecorder {
    ScanRecorder {
        scope,
        events: events.clone(),
    }
}

fn traversal(
    events: &Recorder,
) -> TracePolicy<impl CaptureWalkServicePort<Kit = ScanRecorder> + Clone + Send + Sync> {
    TracePolicy {
        inner: crate::operator_catalog::concepts::capture_walk::factory::new(recorder(
            "path splits",
            events,
        )),
        calls: Arc::default(),
        limit: 2,
    }
}

/// A loan counted at construction, before any recursion or consumption.
pub(crate) struct Opened<T>(T);

impl<W: CaptureWalkServicePort> CaptureWalkServicePort for TracePolicy<W> {
    type Kit = W::Kit;
    fn observer(&self) -> &Self::Kit {
        self.inner.observer()
    }
    type Walk<'a, Visit>
        = Opened<W::Walk<'a, Visit>>
    where
        Self: 'a,
        Visit: FnMut(&[SlotRange]);
}

impl<'a, W, Path, Stack, Visit, T> From<(&'a TracePolicy<W>, Path, Path, Stack, Visit)>
    for Opened<T>
where
    T: From<(&'a W, Path, Path, Stack, Visit)>,
{
    fn from(
        (policy, path, separators, slots, visit): (&'a TracePolicy<W>, Path, Path, Stack, Visit),
    ) -> Self {
        assert!(policy.calls.fetch_add(1, Ordering::Relaxed) < policy.limit);
        Self(T::from((&policy.inner, path, separators, slots, visit)))
    }
}

impl<T: CaptureWalkSessionServicePort> CaptureWalkSessionServicePort for Opened<T> {
    fn walk(&mut self, pattern: PatternFragment<'_>, position: Count) {
        self.0.walk(pattern, position);
    }
}

fn verify_calls(lookups: &Recorder, walks: &Recorder) {
    // The two refusals and two unavailable spellings are still dictionary calls.
    assert_eq!(
        lookups,
        &Calls(
            "ryo_operators::operator_catalog::concepts::capture_dictionary::service::match_groups",
            6
        )
    );
    // Only the valid symbol and the real file path reach the traversal.
    assert_eq!(
        walks,
        &Calls(
            "ryo_operators::operator_catalog::concepts::capture_walk::service::walk",
            2
        )
    );
}
fn check(
    policy: &impl CaptureDictionaryServicePort<
        Kit = ScanRecorder,
        Traversal: CaptureWalkServicePort<Kit = ScanRecorder> + Debug + PartialEq<Loans>,
    >,
) {
    assert_eq!(policy.observer().scope, "symbol lookup");
    assert_eq!(policy.traversal().observer().scope, "path splits");
    assert_eq!(policy.traversal(), &Loans(0));
    check_lookups(policy);
    assert_eq!(policy.traversal(), &Loans(2));
}

fn check_lookups<P>(policy: &P)
where
    P: CaptureDictionaryServicePort<Traversal: Debug + PartialEq<Loans>>,
{
    let mut work = crate::test_operations::workload(OperatorName::Capture, 1, Off).unwrap();
    let file = &mut work.context;
    let malformed = file.intern_word([0xff].as_slice().into());
    let valid = file.intern_word("é/green".as_bytes().into());
    let first_missing = u32::try_from(u64::from(TextCount::from(file.words()))).unwrap();
    let absent = u32::from(file.absent_word());
    assert_ne!(first_missing, absent);
    let order = [Some(SlotOrdinal(1)), None, Some(SlotOrdinal(0))];
    let (result, path) = {
        let mut dictionary = P::Session::from((
            policy,
            file,
            PatternFragment("{head}/{tail}"),
            PathFragment("/"),
            order.as_slice(),
        ));
        assert!(matches!(
            dictionary.match_groups(u64::MAX.into(), CellKind::Symbol),
            Err(OperatorFault::UnboundCaptureText)
        ));
        assert!(matches!(
            dictionary.match_groups(u64::from(first_missing).into(), CellKind::Symbol),
            Err(OperatorFault::UnboundCaptureText)
        ));
        assert!(matches!(
            dictionary
                .match_groups(u64::from(u32::from(malformed)).into(), CellKind::Symbol)
                .unwrap(),
            CaptureLookup::Unavailable
        ));
        assert!(matches!(
            dictionary
                .match_groups(u64::from(absent).into(), CellKind::Symbol)
                .unwrap(),
            CaptureLookup::Unavailable
        ));
        assert_eq!(policy.traversal(), &Loans(0));
        let CaptureLookup::Examined(symbol) = dictionary
            .match_groups(u64::from(u32::from(valid)).into(), CellKind::Symbol)
            .unwrap()
        else {
            panic!("valid path should be examined")
        };
        assert_eq!(policy.traversal(), &Loans(1));
        let CaptureLookup::Examined(path_groups) = dictionary
            .match_groups(0_u64.into(), CellKind::File)
            .unwrap()
        else {
            panic!("valid path should be examined")
        };
        (symbol, path_groups)
    };
    assert_eq!(usize::from(result.matches), 1);
    assert_eq!(usize::from(path.matches), 1);
    let words = work.context.words();
    let segments: Vec<&[u8]> = path
        .ids
        .iter()
        .map(|&id| TextBytes::from(&words[id]).into())
        .collect();
    assert_eq!(segments, [b"input.py".as_slice(), b"", b"django"]);
    let actual: Vec<&[u8]> = result
        .ids
        .iter()
        .map(|&id| TextBytes::from(&words[id]).into())
        .collect();
    assert_eq!(actual, [b"green".as_slice(), b"", "é".as_bytes()]);
}
