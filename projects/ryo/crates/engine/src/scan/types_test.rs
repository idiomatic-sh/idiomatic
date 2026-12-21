//! Unit tests for `scan` data transfer types and newtype conversions.
use super::errors::PartialCause;
use super::types::FileAnswers;
use super::types::OpenCounters;
use super::types::RuleCount;
use super::types::RuleOutcome;
use super::types::ScanCounters;
use super::types::{
    BindingLayout, ExecutablePermission, FileBytes, FileLanguage, FileRead, HostSource,
    InputReadFailure, ManifestRole, ProjectNotes, RequestPlace, ScanCount, ScanLanguage,
    ScanOutcome, ScanPoint, SelectionNumber, SyntaxGate,
};
use crate::answers::types::RowKeeping;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::BindingPlace;
use crate::scan::types::CarrySource;
use crate::scan::types::PartialRead;
use crate::scan::types::PartialRelation;
use crate::scan::types::RuleAnswer;
use core::fmt::Debug;
use instrumentation::{CountName, OutcomeName, PointName};
use ryo_operators::prepare::types::HostedNumber;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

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
    type TestStore = Store;
    let mut answers = FileAnswers::<<TestStore as Tables>::Answers>::default();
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
    answers.rules.clear();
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
    assert_eq!(SelectionNumber::from(0_u32), SelectionNumber::from(0_u32));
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

#[test]
fn closed_vocabulary_mappings_cover_all_scan_points_counts_and_outcomes() {
    assert_eq!(
        <&str>::from(OutcomeName::from(ScanOutcome::NoTable)),
        "no_table"
    );
    let points = [
        (ScanPoint::Open, &b"execute.open"[..]),
        (ScanPoint::OpenHostTables, b"execute.open.host_tables"),
        (ScanPoint::OpenSeeded, b"execute.open.seeded"),
        (ScanPoint::OpenTree, b"execute.open.tree"),
        (ScanPoint::Share, b"execute.share"),
        (ScanPoint::ShareCatalog, b"execute.share.catalog"),
        (ScanPoint::ShareCrossings, b"execute.share.crossings"),
        (ScanPoint::ShareUpfront, b"execute.share.upfront"),
        (ScanPoint::ScanGroupEntries, b"execute.scan.group_entries"),
        (ScanPoint::ScanResetFacts, b"execute.scan.reset_facts"),
        (ScanPoint::Scan, b"execute.scan"),
        (ScanPoint::ScanBind, b"execute.scan.bind"),
        (ScanPoint::ScanDemand, b"execute.scan.demand"),
        (ScanPoint::ScanReadParse, b"execute.scan.read_parse"),
        (ScanPoint::ScanContents, b"execute.scan.contents"),
        (ScanPoint::ScanFill, b"execute.scan.fill"),
        (ScanPoint::ScanChecks, b"execute.scan.checks"),
        (ScanPoint::ScanPublish, b"execute.scan.publish"),
        (ScanPoint::ScanNamed, b"execute.scan.named"),
        (ScanPoint::ScanEvaluation, b"execute.scan.evaluation"),
        (ScanPoint::ScanProjectTables, b"execute.scan.project_tables"),
        (ScanPoint::ScanClear, b"execute.scan.clear"),
        (ScanPoint::ScanNextFile, b"execute.scan.next_file"),
        (ScanPoint::RuleBinding, b"execute.rule.binding"),
        (ScanPoint::RuleFrame, b"execute.rule.frame"),
        (ScanPoint::RuleCoverage, b"execute.rule.coverage"),
        (ScanPoint::RuleEvaluate, b"execute.rule.evaluate"),
        (ScanPoint::RuleFrontier, b"execute.rule.frontier"),
        (ScanPoint::FactFill, b"execute.facts.fill"),
        (ScanPoint::RuleCarry, b"execute.rule.carry"),
        (ScanPoint::CarryGather, b"execute.carry.gather"),
        (ScanPoint::RuleLocate, b"execute.rule.locate"),
        (ScanPoint::Close, b"execute.close"),
    ];
    for (variant, expected) in points {
        let name: PointName = variant.into();
        assert_eq!(<&'static str>::from(name).as_bytes(), expected);
    }

    assert_eq!(
        <&'static str>::from(CountName::from(ScanCount::RuleOrdinal)).as_bytes(),
        b"rule_ordinal"
    );
    assert_eq!(
        <&'static str>::from(CountName::from(ScanCount::RowsIn)).as_bytes(),
        b"rows_in"
    );
    assert_eq!(
        <&'static str>::from(CountName::from(ScanCount::RowsOut)).as_bytes(),
        b"rows_out"
    );

    assert_eq!(
        <&'static str>::from(OutcomeName::from(ScanOutcome::Complete)),
        "complete"
    );
    assert_eq!(
        <&'static str>::from(OutcomeName::from(ScanOutcome::Partial)),
        "partial"
    );
    assert_eq!(
        <&'static str>::from(OutcomeName::from(ScanOutcome::Skipped)).as_bytes(),
        b"skipped"
    );
    assert_eq!(
        <&'static str>::from(OutcomeName::from(ScanOutcome::Certified)).as_bytes(),
        b"certified"
    );
    assert_eq!(
        <&'static str>::from(OutcomeName::from(ScanOutcome::Productive)).as_bytes(),
        b"productive"
    );
    assert_eq!(
        <&'static str>::from(OutcomeName::from(ScanOutcome::Empty)).as_bytes(),
        b"empty"
    );
    assert_eq!(
        <&'static str>::from(OutcomeName::from(ScanOutcome::Refused)).as_bytes(),
        b"refused"
    );
}

#[test]
fn borrowed_scan_handles_are_copyable_and_debuggable_without_a_recorder() {
    fn require_traits<T>()
    where
        T: Copy + Debug,
    {
    }
    require_traits::<ScanLanguage<'_>>();
    require_traits::<CarrySource<'_>>();
}

#[test]
fn partial_read_variants_match_expected_relation_forms() {
    let rel = Relation::FilesystemLine;
    let cat = PartialRead {
        relation: PartialRelation::Catalog(rel),
        cause: PartialCause::from("part".to_owned()),
        lacking: Missing::Any,
    };
    assert_eq!(cat.relation, PartialRelation::Catalog(rel));

    let named = PartialRead {
        relation: PartialRelation::Named(RelationName::from("ext".to_owned())),
        cause: PartialCause::from("missing".to_owned()),
        lacking: Missing::Any,
    };
    assert!(!matches!(named.relation, PartialRelation::Catalog(_)));
}

#[test]
fn file_answers_and_counters_behave_as_expected() {
    type TestStore = Store;
    let mut answers = FileAnswers::<<TestStore as Tables>::Answers>::default();
    answers.rules.push(RuleOutcome {
        binding: BindingPlace(Count::from(0_usize)),
        answer: RuleAnswer::Empty {
            partial: Vec::new(),
        },
    });
    assert_ne!(format!("{answers:?}"), "");
    assert_eq!(answers.rules.len(), 1_usize);
    answers.rules.clear();
    assert!(answers.rules.is_empty());

    let rc = RuleCount::from(5_u64);
    assert_eq!(u64::from(rc), 5_u64);

    let sc = ScanCounters::default();
    assert_eq!(usize::from(sc.files_lent), 0_usize);
    let oc = OpenCounters::default();
    assert_eq!(usize::from(oc.requirement_bindings), 0_usize);
}
