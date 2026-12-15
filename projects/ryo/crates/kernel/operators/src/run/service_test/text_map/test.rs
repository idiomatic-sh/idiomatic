//! Execute the historical request against its source bytes and one real worker vocabulary.
#![cfg(test)]
use crate::compare::types::Comparator;
use crate::compare::types::ExpressionColumn;
use crate::compare::types::PlanConstant;
use crate::compare::types::PlanExpression;
use crate::compare::types::RowComparison;
use crate::compare::types::SourceAlias;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::operands::types::CaptureSeparator;
use crate::operands::types::CountMark;
use crate::operands::types::OptionalColumn;
use crate::operands::types::ProbeMark;
use crate::operands::types::RowCondition;
use crate::operands::types::SelectItem;
use crate::operands::types::SelectSource;
use crate::operands::types::SelectedColumns;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::CaptureArguments;
use crate::operator_catalog::types::FitsRenderedArguments;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::RankArguments;
use crate::operator_catalog::types::ReplaceArguments;
use crate::operator_catalog::types::SelectArguments;
use crate::operator_catalog::types::SourceMatchesArguments;
use crate::operator_catalog::types::SpanBetweenArguments;
use crate::operator_catalog::types::WordsArguments;
use crate::prepare::types::PlanInput;
use crate::run::interface::FrameAccess as _;
use crate::run::interface::RunServicePort;
use crate::run::interface::WorkerFrameServicePort as _;
use crate::run::types::NodeTable;
use crate::test_tables::Store;
use crate::test_tables::TestTable;
use crate::test_worker;
use crate::test_worker::Work;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::fmt::Debug;
use std::sync::Arc;

const ORIGINAL: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/text_map/test.rs";
const ORIGINAL_WORDS: [&str; 6] = ["const", " a = ", "1", ";\n", "\t", "ab"];
const ABSENT: u64 = 0xffff_ffff_0000_0000;

fn span(start: u32, end: u32) -> u64 {
    (u64::from(start) << u32::BITS) | u64::from(end)
}
fn named(name: &str) -> OptionalColumn {
    OptionalColumn::Written(name.to_owned().into())
}
fn search(pattern: &str) -> SourceMatchesArguments {
    SourceMatchesArguments {
        from: 0.into(),
        span: "span".to_owned().into(),
        base_line: OptionalColumn::Unwritten,
        pattern: pattern.to_owned().into(),
        output: "whole".to_owned().into(),
        line_output: OptionalColumn::Unwritten,
        capture: OptionalColumn::Unwritten,
        capture_output: OptionalColumn::Unwritten,
        capture_text_output: OptionalColumn::Unwritten,
        capture_line_output: OptionalColumn::Unwritten,
        capture_texts: Vec::new(),
    }
}
fn replace(column: &str, pattern: &str) -> OperatorCall {
    OperatorCall::Replace(ReplaceArguments {
        from: 0.into(),
        text: column.to_owned().into(),
        pattern: pattern.to_owned().into(),
        replacement: "_".to_owned().into(),
        output: "replaced".to_owned().into(),
    })
}
/// The original fixture seeded its vocabulary from the six slices of its source file.
fn work(
    steps: &[(&OperatorCall, &[PlanInput<'_>])],
    input: &[(&str, u64)],
) -> Work<
    impl TreeReadServicePort + use<>,
    impl InternServicePort + use<>,
    impl RunServicePort<Store> + use<>,
> {
    let fixture_words = ryo_symbols::factory::new(Off);
    let shape: Shape = [
        ("text", CellKind::Symbol),
        ("span", CellKind::Span),
        ("line", CellKind::Number),
    ]
    .map(|(name, kind)| ShapeColumn {
        name: name.to_owned().into(),
        kind,
    })
    .to_vec()
    .into();
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    for spelling in ORIGINAL_WORDS {
        let _id = fixture_words.intern(&mut dict, spelling.as_bytes().into());
    }
    let rows = input
        .iter()
        .map(|(text, at)| {
            let id = u32::from(fixture_words.intern(&mut dict, text.as_bytes().into()));
            [u64::from(id), *at, 1]
        })
        .collect::<Vec<_>>();
    let table = TestTable::from_rows(
        &shape,
        &rows.iter().map(<[_; 3]>::as_slice).collect::<Vec<_>>(),
    );
    let mut work = test_worker::using_dictionary(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        steps,
        &[shape],
        vec![table],
        Off,
        dict,
    )
    .unwrap();
    work.context.bytes = ORIGINAL_WORDS.concat().into_bytes();
    work
}
fn single(
    call: &OperatorCall,
    input: &[(&str, u64)],
) -> Work<
    impl TreeReadServicePort + use<>,
    impl InternServicePort + use<>,
    impl RunServicePort<Store> + use<>,
> {
    work(&[(call, &[PlanInput::Relation(0.into())])], input)
}
fn rows(
    work: &mut Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    match test_worker::execute(work)? {
        NodeTable::Materialized(table) => Ok(table.rows_as_words()),
        NodeTable::Empty => Ok(Vec::new()),
        NodeTable::Absent => Err(OperatorFault::NotRun),
    }
}
fn spelling(
    id: u64,
    work: &mut Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
) -> Vec<u8> {
    let id = u32::try_from(id).unwrap().into();
    <&[u8]>::from(TextBytes::from(&work.context.symbols()[id])).to_vec()
}
fn check<T>(label: &str, expect: &T, actual: &T)
where
    T: PartialEq + Debug,
{
    crate::cases::check(ORIGINAL, label, expect, actual);
}

#[test]
fn source_refusals() {
    let get = |args, word| {
        rows(&mut single(
            &OperatorCall::SourceMatches(args),
            &[("ab", word)],
        ))
    };
    check(
        "source_matches_checks_the_span_before_the_pattern",
        &Ok(Vec::new()),
        &get(search("["), ABSENT),
    );
    let mut without_group = search("a");
    without_group.capture_text_output = named("captured");
    check(
        "source_matches_refuses_outputs_without_a_capture_on_the_first_row",
        &Err(OperatorFault::WrongOperation),
        &get(without_group, span(99, 100)),
    );
    let mut unknown_group = search("(?P<x>a)");
    unknown_group.capture = named("name");
    unknown_group.capture_output = named("captured");
    check(
        "a_missing_capture_names_it",
        &Err(OperatorFault::MissingCapture(Box::new(
            "name".to_owned().into(),
        ))),
        &get(unknown_group, span(6, 7)),
    );
    check(
        "replace_refuses_a_cell_that_is_not_text_before_compiling",
        &Err(OperatorFault::ShapeMismatch),
        &rows(&mut single(&replace("span", "["), &[("ab", span(0, 1))])),
    );
}
#[test]
fn capture_and_rewrite_dictionary() {
    let mut args = search("(?P<word>a)");
    args.capture = named("word");
    args.capture_output = named("captured");
    args.capture_text_output = named("extracted");
    let calls = [
        OperatorCall::SourceMatches(args),
        replace("text", "o"),
        OperatorCall::Words(WordsArguments {
            from: 0.into(),
            text: "text".to_owned().into(),
            word: "word".to_owned().into(),
        }),
        OperatorCall::Capture(CaptureArguments {
            from: 0.into(),
            path: "text".to_owned().into(),
            pattern: "co{rest}".to_owned().into(),
            captures: vec!["rest".to_owned().into()],
            separator: CaptureSeparator::Unwritten,
        }),
    ];
    let inputs = [PlanInput::Relation(0.into())];
    let mut w = work(
        &calls
            .iter()
            .map(|call| (call, inputs.as_slice()))
            .collect::<Vec<_>>(),
        &[("const", span(0, 7))],
    );
    let mut outputs = Vec::new();
    let mut ids = Vec::new();
    for (i, added) in [1_u64, 1, 0, 1].into_iter().enumerate() {
        let before = u64::from(TextCount::from(&*w.context.symbols()));
        let NodeTable::Materialized(table) =
            test_worker::at(&mut w, u32::try_from(i).unwrap().into()).unwrap()
        else {
            panic!("one result")
        };
        let actual = table.rows_as_words();
        assert_eq!(actual.len(), 1);
        if i == 0 {
            assert_eq!(&actual[0][3..5], &[span(6, 7), span(6, 7)]);
        }
        let id = *actual[0].last().unwrap();
        assert_eq!(
            u64::from(TextCount::from(&*w.context.symbols())) - before,
            added
        );
        ids.push(id);
        outputs.push(spelling(id, &mut w));
    }
    let original = w.context.intern_word(b"const".as_slice().into());
    assert_eq!(ids[2], u64::from(u32::from(original)));
    check(
        "captured_text_is_interned_and_replaced_text_minted",
        &["a", "c_nst", "const", "nst"]
            .map(|word| word.as_bytes().to_vec())
            .to_vec(),
        &outputs,
    );
}
#[test]
fn worker_pattern() {
    let mut w = single(
        &replace("text", "o"),
        &[
            ("const", span(0, 5)),
            ("ab", span(0, 1)),
            ("const", span(0, 5)),
        ],
    );
    let shared = Arc::clone(w.plan.as_ref().nodes[0].binding.as_ref().unwrap());
    let mut local = None;
    for _ in 0_u8..2 {
        let output = rows(&mut w).unwrap();
        assert_eq!(
            output
                .iter()
                .map(|row| spelling(*row.last().unwrap(), &mut w))
                .collect::<Vec<_>>(),
            ["c_nst", "ab", "c_nst"].map(|word| word.as_bytes().to_vec())
        );
        let current = w.worker.frame().scratch.steps[0].as_ref().unwrap();
        assert!(!Arc::ptr_eq(&shared, current));
        if let Some(old) = &local {
            assert!(Arc::ptr_eq(old, current));
        }
        local = Some(Arc::clone(current));
        w.worker.ended();
    }
    check(
        "a_pattern_is_compiled_once_per_worker_per_node",
        &true,
        &local.is_some(),
    );
}
#[test]
fn ranks() {
    let ranked = |sets, input: &[(&str, u64)]| {
        let call = OperatorCall::Rank(RankArguments {
            from: 0.into(),
            column: "text".to_owned().into(),
            sets,
            output: "rank".to_owned().into(),
        });
        rows(&mut single(&call, input)).map(|rows| {
            rows.into_iter()
                .map(|row| *row.last().unwrap())
                .collect::<Vec<_>>()
        })
    };
    let sets = PlanConstant::List(
        ["1", "ab"]
            .map(|text| PlanConstant::List(vec![PlanConstant::Text(text.to_owned().into())]))
            .to_vec(),
    );
    check(
        "rank_appends_the_first_layer_and_drops_the_unranked",
        &Ok(vec![1, 0]),
        &ranked(sets, &[("ab", 1), ("const", 1), ("1", 1)]),
    );
    check(
        "an_unbound_rank_refuses_at_its_first_row",
        &Err(OperatorFault::Unbound),
        &ranked(PlanConstant::Absent, &[("ab", 1)]),
    );
    check(
        "an_unbound_rank_over_no_rows_answers_none",
        &Ok(Vec::new()),
        &ranked(PlanConstant::Absent, &[]),
    );
}
#[test]
fn spans_and_line_prefix() {
    let column = |side: &str, name: &str| {
        PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Written(side.to_owned().into()),
            column: name.to_owned().into(),
        })
    };
    let joined = OperatorCall::Select(SelectArguments {
        sources: ["left", "right"]
            .map(|side| SelectSource {
                alias: SourceAlias::Written(side.to_owned().into()),
                step: 0.into(),
            })
            .to_vec(),
        columns: SelectedColumns::Items(
            ["left", "right"]
                .map(|side| SelectItem {
                    name: side.to_owned().into(),
                    value: column(side, "span"),
                })
                .to_vec()
                .into(),
        ),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(column("left", "text")),
                right: Box::new(column("right", "text")),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let between = OperatorCall::SpanBetween(SpanBetweenArguments {
        from: 0.into(),
        start: "left".to_owned().into(),
        end: "right".to_owned().into(),
        output: "between".to_owned().into(),
    });
    let mut w = work(
        &[
            (
                &joined,
                &[PlanInput::Relation(0.into()), PlanInput::Relation(0.into())],
            ),
            (&between, &[PlanInput::Node(0.into())]),
        ],
        &[("const", span(0, 5)), ("ab", ABSENT)],
    );
    check(
        "span_between_answers_ecmascript_spans",
        &vec![vec![span(0, 5); 3], vec![ABSENT; 3]],
        &rows(&mut w).unwrap(),
    );
    let mut matched = Vec::new();
    for limit in [9, 10] {
        let call = OperatorCall::FitsRendered(FitsRenderedArguments {
            from: 0.into(),
            texts: vec!["text".to_owned().into()],
            literals: vec![String::new().into(), String::new().into()],
            span: "span".to_owned().into(),
            max_line: limit.into(),
            tab_width: 8.into(),
        });
        matched.push(
            rows(&mut single(&call, &[("ab", span(14, 16))]))
                .unwrap()
                .len(),
        );
    }
    check(
        "fits_rendered_counts_the_line_prefix_and_tab_stops",
        &vec![0, 1],
        &matched,
    );
}
#[test]
fn physical_lines() {
    let mut args = search("(?P<cap>b|c)");
    args.base_line = named("line");
    args.line_output = named("at");
    args.capture = named("cap");
    args.capture_output = named("cap-span");
    args.capture_line_output = named("cap-line");
    let mut w = single(
        &OperatorCall::SourceMatches(args),
        &[("a\r\nb\rc\nd", span(0, 8))],
    );
    w.context.bytes = b"a\r\nb\rc\nd".to_vec();
    let records = rows(&mut w)
        .unwrap()
        .into_iter()
        .map(|row| row[3..].to_vec())
        .collect::<Vec<_>>();
    check(
        "physical_crlf_and_cr_lines_track_whole_and_captured_spans",
        &vec![
            vec![span(3, 4), 2, span(3, 4), 2],
            vec![span(5, 6), 3, span(5, 6), 3],
        ],
        &records,
    );
}
#[test]
fn first_fault() {
    let search = OperatorCall::SourceMatches(search("o"));
    let rewritten = replace("text", "[");
    let mut w = work(
        &[
            (&search, &[PlanInput::Relation(0.into())]),
            (&rewritten, &[PlanInput::Node(0.into())]),
        ],
        &[("const", span(0, 5)), ("ab", span(99, 100))],
    );
    let inputs = [PlanInput::Relation(0.into())];
    let child = [PlanInput::Node(0.into())];
    let mut valid_source = work(
        &[(&search, &inputs), (&rewritten, &child)],
        &[("const", span(0, 5))],
    );
    assert!(
        matches!(rows(&mut valid_source),Err(OperatorFault::InvalidPattern(detail)) if detail.pattern.as_ref() == "[" && detail.reason.as_ref().contains("unclosed character class"))
    );
    let result = rows(&mut w);
    check(
        "a_text_map_fault_on_an_earlier_row_wins",
        &Err(OperatorFault::InvalidSourceMatchSpan),
        &result,
    );
}
