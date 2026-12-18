//! Observe physical source spans, dictionary growth and refusal before the next row.
use crate::cases::Recipe;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::concepts::occurrence_sink;
use crate::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkServicePort as OccurrenceSink;

use crate::operands::types::CapturedText;
use crate::operands::types::OptionalColumn;
use crate::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkSessionServicePort as _;
use crate::operator_catalog::concepts::occurrence_sink::types::{
    FollowingByte, OccurrenceRow, SourceInterval,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorName;
use crate::operator_catalog::types::SourceMatchesArguments;
use crate::prepare::types::PlanInput;
use crate::run::types::NodeTable;
use crate::test_tables::TestTable;
use crate::test_worker;
use crate::test_worker::Context;
use instrumentation::Off;
use regex::bytes::Regex;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextLookup};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
use std::collections::BTreeMap;

const SOURCE: &str = "crates/ryo/crates/operators/src/domain/source_matches/service_test.rs";
const BYTES: &[u8] = b"a\r\nb\rc\nd";
fn named(name: &str) -> OptionalColumn {
    OptionalColumn::Written(name.to_owned().into())
}
fn arguments() -> SourceMatchesArguments {
    SourceMatchesArguments {
        from: 0.into(),
        span: "src".to_owned().into(),
        base_line: named("line"),
        pattern: "(?P<cap>b|c)".to_owned().into(),
        output: "whole".to_owned().into(),
        line_output: named("whole-line"),
        capture: named("cap"),
        capture_output: named("found"),
        capture_text_output: named("value"),
        capture_line_output: named("found-line"),
        capture_texts: vec![],
    }
}
fn execute(
    arguments: SourceMatchesArguments,
    span: u64,
) -> Result<(Vec<Vec<u64>>, Dictionary), OperatorFault> {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "src".to_owned().into(),
            kind: CellKind::Span,
        },
        ShapeColumn {
            name: "line".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let input = TestTable::from_rows(&shape, &[&[span, 1]]);
    let mut work = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &OperatorCall::SourceMatches(arguments),
        [PlanInput::Relation(0.into())],
        &[shape],
        vec![input],
        Off,
    )?;
    work.context.bytes = BYTES.to_vec();
    let table = test_worker::execute(&mut work)?;
    let rows = match table {
        NodeTable::Materialized(table) => table.rows_as_words(),
        NodeTable::Empty => Vec::new(),
        NodeTable::Absent => panic!("search produced no table"),
    };
    Ok((
        rows,
        std::mem::replace(
            work.context.symbols(),
            crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default()),
        ),
    ))
}
fn packed(start: u64, end: u64) -> u64 {
    (start << 32) | end
}
#[test]
fn domain_source_matches_service_test_succeeds() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let (rows, words) = execute(arguments(), 8).unwrap();
    let id = |spelling: &[u8]| match fixture_words.find(&words, spelling.into()) {
        TextLookup::Found(id) => u64::from(u32::from(id)),
        TextLookup::Missing => panic!("captured spelling missing"),
    };
    let expected = vec![
        vec![8, 1, packed(3, 4), 2, packed(3, 4), id(b"b"), 2],
        vec![8, 1, packed(5, 6), 3, packed(5, 6), id(b"c"), 3],
    ];
    crate::cases::check(
        SOURCE,
        "physical_crlf_and_cr_lines_track_whole_and_captured_spans",
        &expected,
        &rows,
    );
}
#[test]
fn domain_source_matches_service_test_refuses() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut unknown = arguments();
    unknown.capture = named("absent");
    let expected = OperatorFault::MissingCapture(Box::new("absent".to_owned().into()));
    crate::cases::check(
        SOURCE,
        "unknown_named_capture_refuses_before_intern_or_emit",
        &expected,
        &execute(unknown, 8).unwrap_err(),
    );
    let mut missing = arguments();
    missing.capture = OptionalColumn::Unwritten;
    crate::cases::check(
        SOURCE,
        "capture_outputs_require_named_capture",
        &OperatorFault::WrongOperation,
        &execute(missing, 8).unwrap_err(),
    );

    let regex = Regex::new("(?P<cap>b|c)").unwrap();
    let args = arguments();
    let mut resources = Context {
        dictionaries: crate::kernel_fixture::symbols(Off),
        dictionary: fixture_words.layer(&FrozenDictionary::default()),
        bytes: Vec::new(),
        rendered: BTreeMap::new(),
    };
    let mut deliveries = 0_usize;
    let mut fields = vec![0.into(); 5];
    let failed = open_sink((
        &occurrence_sink::factory::new(Off),
        &regex,
        &mut resources,
        |_: &[CellWord]| {
            deliveries += 1;
            Err(OperatorFault::Interrupted)
        },
    ))
    .occurrences(
        &args,
        SourceInterval {
            start: 0.into(),
            text: BYTES.into(),
            following: FollowingByte::Other,
            line: 1.into(),
        },
        OccurrenceRow {
            fields: &mut fields,
            prefix: 0.into(),
        },
    );
    assert_eq!(deliveries, 1);
    assert!(matches!(
        fixture_words.find(&resources.dictionary, b"b".as_slice().into()),
        TextLookup::Found(_)
    ));
    assert!(!matches!(
        fixture_words.find(&resources.dictionary, b"c".as_slice().into()),
        TextLookup::Found(_)
    ));
    crate::cases::check(
        SOURCE,
        "first_sink_failure_stops_before_next_capture",
        &Err(OperatorFault::Interrupted),
        &failed,
    );
    let overflow = open_sink((
        &occurrence_sink::factory::new(Off),
        &regex,
        &mut resources,
        |_: &[CellWord]| panic!("overflow must precede delivery"),
    ))
    .occurrences(
        &args,
        SourceInterval {
            start: usize::try_from(u32::MAX).unwrap().into(),
            text: BYTES.into(),
            following: FollowingByte::Other,
            line: 1.into(),
        },
        OccurrenceRow {
            fields: &mut fields,
            prefix: 0.into(),
        },
    );
    crate::cases::check(
        SOURCE,
        "unrepresentable_absolute_span_refuses",
        &Err(OperatorFault::InvalidSourceMatchSpan),
        &overflow,
    );
}
#[test]
fn absent_span_does_not_activate_a_refused_pattern() {
    let mut args = arguments();
    args.pattern = "[".to_owned().into();
    assert_eq!(execute(args.clone(), u64::MAX).unwrap().0.len(), 0);
    assert_eq!(
        execute(args, packed(u32::MAX.into(), 0)).unwrap().0.len(),
        0
    );
}

#[test]
fn zero_width_at_half_of_physical_crlf_is_still_on_the_first_line() {
    let mut args = arguments();
    args.pattern = "(?P<cap>$)".to_owned().into();
    let (rows, _words) = execute(args, packed(0, 2)).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][3], 1);
    assert_eq!(rows[0][6], 1);
}

const MATCHING: &str =
    "crates/ryo/crates/matching/src/inbound/use_cases/matching/fixtures/contract.rs";
const REGEX: &str = "crates/ryo/crates/matching/src/domain/matching/service_test.rs";
/// Collect exactly the occurrence and named-group spans accepted before a refused delivery.
fn matched(
    pattern: &str,
    bytes: &[u8],
    capture: Option<&str>,
    stop_on: Option<usize>,
) -> (Vec<Vec<u64>>, Result<(), OperatorFault>) {
    let mut args = arguments();
    args.capture = capture.map_or(OptionalColumn::Unwritten, named);
    args.capture_output = capture.map_or(OptionalColumn::Unwritten, |_| named("matched"));
    args.capture_text_output = OptionalColumn::Unwritten;
    args.capture_line_output = OptionalColumn::Unwritten;
    args.line_output = OptionalColumn::Unwritten;
    let regex = Regex::new(pattern).unwrap();
    let mut resources = Context {
        dictionaries: crate::kernel_fixture::symbols(Off),
        dictionary: crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default()),
        bytes: Vec::new(),
        rendered: BTreeMap::new(),
    };
    let mut rows = Vec::new();
    let mut visits = 0;
    let mut fields = vec![0.into(); if capture.is_some() { 2 } else { 1 }];
    let outcome = open_sink((
        &occurrence_sink::factory::new(Off),
        &regex,
        &mut resources,
        |row: &[CellWord]| {
            visits += 1;
            if Some(visits) == stop_on {
                return Err(OperatorFault::Interrupted);
            }
            rows.push(row.iter().copied().map(u64::from).collect());
            Ok(())
        },
    ))
    .occurrences(
        &args,
        SourceInterval {
            start: 0.into(),
            text: bytes.into(),
            following: FollowingByte::Other,
            line: 1.into(),
        },
        OccurrenceRow {
            fields: &mut fields,
            prefix: 0.into(),
        },
    );
    if let Some(stop) = stop_on {
        assert_eq!(visits, stop);
    }
    (rows, outcome)
}
#[test]
fn physical_ranges() {
    for (origin, label, pattern, subject, expected) in [
        (
            REGEX,
            "utf8_offsets",
            "é",
            "éé",
            vec![vec![packed(0, 2)], vec![packed(2, 4)]],
        ),
        (
            REGEX,
            "nonoverlapping_source_order",
            "aa",
            "aaa",
            vec![vec![packed(0, 2)]],
        ),
        (
            MATCHING,
            "source_order_unicode_ranges",
            "é|x",
            "é x é",
            vec![vec![packed(0, 2)], vec![packed(3, 4)], vec![packed(5, 7)]],
        ),
        (
            MATCHING,
            "zero_width_ranges_terminate",
            "",
            "ab",
            vec![vec![0], vec![packed(1, 1)], vec![packed(2, 2)]],
        ),
    ] {
        crate::cases::check(
            origin,
            label,
            &(expected, Ok(())),
            &matched(pattern, subject.as_bytes(), None, None),
        );
    }
    for (label, stop, expected) in [
        ("range_first_failure_emits_nothing", 1, vec![]),
        (
            "range_failure_preserves_prefix",
            2,
            vec![vec![packed(0, 1)]],
        ),
    ] {
        crate::cases::check(
            MATCHING,
            label,
            &(expected, Err(OperatorFault::Interrupted)),
            &matched("a", b"a a a", None, Some(stop)),
        );
    }
}
#[test]
fn physical_captures() {
    for (label, subject, expected) in [
        (
            "optional_named_group_skips_absent",
            b"b ab".as_slice(),
            vec![vec![packed(2, 4), packed(2, 3)]],
        ),
        (
            "known_optional_group_all_unmatched",
            b"b b".as_slice(),
            vec![],
        ),
    ] {
        crate::cases::check(
            MATCHING,
            label,
            &(expected, Ok(())),
            &matched("(?P<letter>a)?b", subject, Some("letter"), None),
        );
    }
    for (label, subject) in [
        (
            "unknown_named_group_refuses_before_matching",
            b"a".as_slice(),
        ),
        ("unknown_named_group_refuses_on_empty_text", b"".as_slice()),
    ] {
        let refused = OperatorFault::MissingCapture(Box::new("absent".to_owned().into()));
        crate::cases::check(
            MATCHING,
            label,
            &(vec![], Err(refused)),
            &matched("a", subject, Some("absent"), None),
        );
    }
    for (label, stop, expected) in [
        ("capture_first_failure_emits_nothing", 1, vec![]),
        (
            "capture_failure_preserves_prefix",
            2,
            vec![vec![packed(0, 1), packed(0, 1)]],
        ),
    ] {
        crate::cases::check(
            MATCHING,
            label,
            &(expected, Err(OperatorFault::Interrupted)),
            &matched("(?P<letter>a)", b"a a a", Some("letter"), Some(stop)),
        );
    }
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(SourceMatches, super::factory::new),
        OperatorName::SourceMatches,
        &[0],
        crate::cases::appended(&[("output", CellKind::Span)]),
        Recipe::Pattern,
    );
}

#[test]
fn extra_capture_texts_keep_the_declared_order_and_preserve_unmatched_slots() {
    let mut args = arguments();
    args.pattern = "(?P<first>b)|(?P<second>c)".to_owned().into();
    args.capture = OptionalColumn::Unwritten;
    args.capture_output = OptionalColumn::Unwritten;
    args.capture_line_output = OptionalColumn::Unwritten;
    args.capture_text_output = OptionalColumn::Unwritten;
    args.capture_texts = ["second", "first"]
        .map(|name| CapturedText {
            group: name.to_owned().into(),
            output: format!("text-{name}").into(),
        })
        .to_vec();
    let (rows, dictionary) = execute(args, 8).unwrap();
    let words = crate::kernel_fixture::symbols(Off);
    let id = |text: &[u8]| match words.find(&dictionary, text.into()) {
        TextLookup::Found(id) => u64::from(u32::from(id)),
        TextLookup::Missing => panic!("expected interned text"),
    };
    assert_eq!(
        rows,
        [
            [8, 1, packed(3, 4), 2, id(b""), id(b"b")],
            [8, 1, packed(5, 6), 3, id(b"c"), id(b"")],
        ]
    );
}

fn open_sink<'a, S, F, E>(input: (&'a S, &'a Regex, &'a mut F, E)) -> S::Session<'a, F, E>
where
    S: OccurrenceSink,
    F: FileResourcesServicePort + 'a,
    E: FnMut(&[CellWord]) -> Result<(), OperatorFault>,
{
    S::Session::from(input)
}
