//! Exercise the file loan and its reusable buffers across successive lookups.
use super::interface::{CaptureDictionaryServicePort, CaptureDictionarySessionServicePort as _};
use super::types::{CaptureLookup, SlotOrdinal};
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::operator_catalog::concepts::capture_walk::interface::CaptureWalkServicePort;
use crate::operator_catalog::concepts::capture_walk::types::{PathFragment, PatternFragment};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::service_test::{Calls, ScanRecorder};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::lookup::types::{TextBytes, TextCount};
use ryo_table::table::types::CellKind;
#[test]
fn capture_dictionary_recovers_after_invalid_keys_and_a_non_utf8_spelling() {
    verify_calls(&Recorder::default(), &Recorder::default());
}

#[test]
fn shared_recorder_distinguishes_all_lookups_from_only_successful_walks() {
    let events = Recorder::default();
    verify_calls(&events, &events);
}

fn verify_calls(lookups: &Recorder, walks: &Recorder) {
    let traversal = crate::operator_catalog::concepts::capture_walk::factory::new(ScanRecorder {
        scope: "path splits",
        events: walks.clone(),
    });
    check(&super::factory::new(
        ScanRecorder {
            scope: "symbol lookup",
            events: lookups.clone(),
        },
        traversal,
    ));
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
fn check<P>(policy: &P)
where
    P: CaptureDictionaryServicePort<
            Kit = ScanRecorder,
            Traversal: CaptureWalkServicePort<Kit = ScanRecorder>,
        >,
{
    assert_eq!(policy.observer().scope, "symbol lookup");
    assert_eq!(policy.traversal().observer().scope, "path splits");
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
        let CaptureLookup::Examined(symbol) = dictionary
            .match_groups(u64::from(u32::from(valid)).into(), CellKind::Symbol)
            .unwrap()
        else {
            panic!("valid path should be examined")
        };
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
