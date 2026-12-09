//! Unit tests for `scan` data transfer types and newtype conversions.

use super::concepts::answers::types::RowKeeping;
use super::concepts::outcomes::types::{
    BindingPlace, FileAnswers, OpenCounters, PartialRead, PartialRelation, RuleAnswer, RuleCount,
    RuleOutcome, ScanCounters,
};
use super::errors::PartialCause;
use super::types::{
    BindingLayout, ExecutablePermission, FileBytes, FileLanguage, FileRead, HostSource,
    InputReadFailure, ManifestRole, ProjectNotes, RequestPlace, Selection, SelectionNumber,
    SyntaxGate,
};
use instrumentation::Off;
use ryo_operators::HostedNumber;
use ryo_relations::{Missing, RelationName};
use ryo_store::{ColumnPoolService, Store};
use ryo_table::Count;

#[test]
fn newtype_conversions_roundtrip() {
    let bytes = FileBytes::from(&b"hello"[..]);
    assert_eq!(<&[u8]>::from(bytes), b"hello");

    let fail = InputReadFailure::from("io denied".to_owned());
    assert_eq!(fail.as_ref(), "io denied");
    assert_eq!(String::from(fail.clone()), "io denied");

    let sel = SelectionNumber::from(7_u32);
    assert_eq!(u32::from(sel), 7_u32);

    let req = RequestPlace::from(3_u32);
    assert_eq!(u32::from(req), 3_u32);

    let rc = RuleCount::from(11_u64);
    assert_eq!(u64::from(rc), 11_u64);

    let cause = PartialCause::from("truncated".to_owned());
    assert_eq!(cause.as_ref(), "truncated");
    assert_eq!(String::from(cause), "truncated");
}

#[test]
fn file_answers_clear_and_defaults_work() {
    type TestStore = Store<ColumnPoolService<Off>, Off>;
    let mut answers = FileAnswers::<TestStore>::default();
    answers.rules.push(RuleOutcome {
        binding: BindingPlace(Count::from(0_usize)),
        answer: RuleAnswer::Empty {
            partial: vec![PartialRead {
                relation: PartialRelation::Named(RelationName::from("r".to_owned())),
                cause: PartialCause::from("partial".to_owned()),
                lacking: Missing::Any,
            }],
        },
    });
    assert_eq!(answers.rules.len(), 1_usize);
    answers.clear();
    assert!(answers.rules.is_empty());

    let counters = ScanCounters::default();
    assert_eq!(usize::from(counters.files_lent), 0_usize);
    assert_eq!(u64::from(counters.evaluated), 0_u64);

    let open = OpenCounters::default();
    assert_eq!(usize::from(open.requirement_bindings), 0_usize);
    assert_eq!(usize::from(open.requirement_programs), 0_usize);

    let host_src = HostSource {
        supplier: Count::from(0_usize),
        table: HostedNumber::from(1_u32),
    };
    assert_eq!(usize::from(host_src.supplier), 0_usize);
    assert_eq!(BindingLayout::NoneNeeded, BindingLayout::NoneNeeded);
    assert_eq!(Selection::Individual, Selection::Individual);
    assert_eq!(FileLanguage::Unclaimed, FileLanguage::Unclaimed);
    assert_eq!(SyntaxGate::AcceptedOnly, SyntaxGate::AcceptedOnly);
    assert_eq!(RowKeeping::EveryRow, RowKeeping::EveryRow);
    assert_eq!(
        ProjectNotes::Wanted {
            manifest: ManifestRole::Manifest
        },
        ProjectNotes::Wanted {
            manifest: ManifestRole::Manifest
        }
    );
    let read = FileRead::Available {
        bytes: FileBytes::from(&b"x"[..]),
        executable: ExecutablePermission::Executable,
    };
    assert!(matches!(read, FileRead::Available { .. }));
}
