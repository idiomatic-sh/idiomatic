//! Unit tests for Python's named `indent-region` relation.

use super::constants::INDENT_REGION;

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::ColumnSink;
use crate::fixtures::contract::QuietKit;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, FileRows, LanguageNaming, NoteRequest, SourcePath, Symbols,
    TableFill, VisitRequest, WalkRequest, name_ref_literal,
};

/// Source snippet fed into the `indent-region` named relation test.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Production walk over one file.
    Walk(&'static [u8]),
    /// Reuse a scan's buffers after a failed lex.
    Reuse,
}
/// Scenario exercised by a row in the case table.
type Input = Scenario;
/// `(complete, column_count, row_count)` emitted for the snippet.
type Value = (bool, usize, usize);
/// Failure type (infallible in these cases).
type Failure = ();

/// Test cases for the `indent_region` service.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("unfinished_string_refuses_partial_indentation_rows"),
        word: Word::Succeeds,
        input: || Input::Walk(b"if x:\n    value = \"\"\"unterminated\n"),
        expect: Expect::Value((false, 0_usize, 0_usize)),
    },
    Case {
        name: CaseName("flat_module_has_only_the_root_region"),
        word: Word::Succeeds,
        input: || Input::Walk(b"x = 1\ny = 2\n"),
        expect: Expect::Value((true, 7_usize, 1_usize)),
    },
    Case {
        name: CaseName("nested_blocks_emit_expected_schema_and_rows"),
        word: Word::Succeeds,
        input: || Input::Walk(b"def outer():\n    if True:\n        x = 1\n    return 2\n"),
        expect: Expect::Value((true, 7_usize, 3_usize)),
    },
    Case {
        name: CaseName("incomplete_scan_discards_previously_built_regions"),
        word: Word::Succeeds,
        input: || Input::Reuse,
        expect: Expect::Value((false, 0, 0)),
    },
];

/// Runs `indent-region` over `source` and returns `(complete, columns, rows)`.
fn subject(input: Input) -> Value {
    let Input::Walk(source) = input else {
        return reused();
    };
    assert_eq!(INDENT_REGION.name, name_ref_literal(b"indent-region"));
    assert_eq!(INDENT_REGION.columns.len(), 7_usize);

    let connection = match crate::fixtures::contracts::linked(QuietKit, QuietKit) {
        Ok(connection) => connection,
        Err(error) => panic!("linked failed: {error}"),
    };
    let mut reader = connection.walk().open();

    let mut symbols = Symbols::default();
    let named_refs = [&INDENT_REGION];
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("indent.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: ryo_language::WordRequest::Unwanted,
    };
    let mut complete = None;
    let mut column_count = 0_usize;
    let mut row_count = 0_usize;
    let visited = reader.visit(request, &mut symbols, &mut |file, _symbols| {
        let mut sink = ColumnSink::default();
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &ryo_language::FrozenDictionary::default(),
        );
        let mut sinks: [&mut dyn TableFill; 1] = [&mut sink];
        let named_req = ryo_language::NamedRequest {
            relations: &named_refs,
            words: &mut words,
        };
        let results = file.facts.named(named_req, &mut sinks);
        assert_eq!(results.len(), 1_usize);
        complete = Some(matches!(results.first(), Some(Ok(FileRows::Complete))));
        assert!(matches!(
            results.first(),
            Some(Ok(FileRows::Complete | FileRows::Partial(_)))
        ));
        column_count = sink.columns.len();
        row_count = sink.columns.first().map_or(0_usize, Vec::len);
        assert_eq!(sink.puts, column_count);
        assert!(sink.takes >= sink.puts);
        sink.recycle();
    });
    assert_eq!(visited, Ok(()), "visit must succeed: {visited:?}");
    (complete.expect("the visitor ran"), column_count, row_count)
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::fixtures::contracts::spelling(),
        crate::domain::node::factory::new(),
        crate::domain::layout_facts::factory::new(
            crate::domain::node::factory::new(),
            crate::domain::token_links::factory::new(QuietKit),
            QuietKit,
        ),
        ryo_language::CellsService,
        QuietKit,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Run a complete scan followed by a failed scan through the same buffers.
fn reused() -> Value {
    use super::interface::IndentRegionServicePort as _;
    use ryo_language::SyntaxCompleteness;
    let mut result = None;
    crate::fixtures::syntax_files::with_file("if True:\n    pass\n", &mut |syntax| {
        let reader = super::factory::new(
            crate::fixtures::contracts::spelling(),
            crate::domain::node::factory::new(),
            crate::domain::layout_facts::factory::new(
                crate::domain::node::factory::new(),
                crate::domain::token_links::factory::new(QuietKit),
                QuietKit,
            ),
            ryo_language::CellsService,
            QuietKit,
        );
        let mut regions = Vec::new();
        let mut open = Vec::new();
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &ryo_language::FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        assert!(matches!(
            reader.fill(syntax, &mut regions, &mut open, &mut words, &mut sink),
            FileRows::Complete
        ));
        assert_eq!(regions.len(), 2);
        sink.recycle();
        let mut broken = *syntax;
        broken.completeness.lexical = SyntaxCompleteness::Incomplete;
        let answer = reader.fill(&broken, &mut regions, &mut open, &mut words, &mut sink);
        result = Some((
            matches!(answer, FileRows::Complete),
            sink.columns.len(),
            regions.len(),
        ));
    });
    result.expect("the visitor ran")
}

/// An incomplete stream must never publish the previous module's columns.
fn check(service: &impl super::interface::IndentRegionServicePort) {
    use ryo_language::{Cells as _, CellsService, Integer, SyntaxCompleteness, ToolMessage};
    let source = "if x:\n    pass\n";
    let parsed = ruff_python_parser::parse_unchecked(
        source,
        ruff_python_parser::ParseOptions::from(ruff_python_ast::PySourceType::Python),
    );
    let fixture = crate::fixtures::syntax_files::SyntaxFixture::new(
        source,
        parsed.syntax(),
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit)),
    );
    let mut file = fixture.file();
    let mut words = crate::fixtures::contracts::projection_words();
    let mut sink = ColumnSink::default();
    let mut regions = Vec::new();
    let mut open = Vec::new();
    assert_eq!(
        service.fill(&file, &mut regions, &mut open, &mut words, &mut sink),
        FileRows::Complete
    );
    let number = |value| CellsService.to_bits(ryo_language::Value::Number(Integer::from(value)));
    assert_eq!(sink.columns.len(), 7);
    assert_eq!(sink.columns[3], [number(0_i64), number(6_i64)]);
    assert_eq!(sink.columns[4], [number(15_i64), number(15_i64)]);
    sink.recycle();
    file.completeness.lexical = SyntaxCompleteness::Incomplete;
    assert_eq!(
        service.fill(&file, &mut regions, &mut open, &mut words, &mut sink),
        FileRows::Partial(ToolMessage::from(
            "indentation regions require a complete balanced lexical stream".to_owned()
        ))
    );
    assert_eq!(sink.columns.len(), 0);
    assert_eq!(regions.len(), 0);
}
