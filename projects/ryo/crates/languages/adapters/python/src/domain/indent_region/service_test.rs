//! Unit tests for Python's named `indent-region` relation.
use super::interface::IndentProjectionServicePort as _;
use crate::settings::Settings;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::connection::concepts::facts::interface::{
    FileFactsServicePort, NamedFillServicePort as _,
};
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;

use super::constants::INDENT_REGION;
use super::interface::IndentRegionServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::SyntaxFixture;
use crate::fixtures::contract::{ColumnSink, QuietKit, Receive};
use ruff_python_ast::PySourceType;
use ruff_python_parser::ParseOptions;
use ryo_language::CellsServicePort as _;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::Integer;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameRef;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::Value as RyoLanguageValue;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::FileRows;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NamedRequest;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;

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
fn subject(indentation: &impl IndentRegionServicePort, input: Input) -> Value {
    let Input::Walk(source) = input else {
        return reused(indentation);
    };
    assert_eq!(INDENT_REGION.name, NameRef::literal("indent-region"));
    assert_eq!(INDENT_REGION.columns.len(), 7_usize);

    let connection = match crate::fixtures::contracts::linked(
        QuietKit,
        QuietKit,
        Settings::default(),
        &crate::fixtures::contracts::ordinary(QuietKit),
    ) {
        Ok(connection) => connection,
        Err(error) => panic!("linked failed: {error}"),
    };
    let mut reader = connection.as_ref().walk.open();

    let mut symbols = Symbols::default();

    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("indent.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut counts = IndentCounts::default();
    let visited = crate::fixtures::contract::visit(&mut reader, request, &mut symbols, &mut counts);
    let IndentCounts {
        complete,
        column_count,
        row_count,
    } = counts;
    assert_eq!(visited, Ok(()), "visit must succeed: {visited:?}");
    (complete.expect("the visitor ran"), column_count, row_count)
}

#[test]
fn succeeds() {
    let reader = super::factory::new(
        crate::fixtures::contracts::spelling(),
        crate::fixtures::contracts::nodes(),
        crate::domain::layout_facts::factory::new(
            crate::fixtures::contracts::nodes(),
            crate::domain::token_links::factory::new(QuietKit),
            QuietKit,
        ),
        ryo_provider_fixtures::cells(QuietKit),
        QuietKit,
    );
    check(&reader);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&reader, input)));
}

/// Run a complete scan followed by a failed scan through the same buffers.
fn reused<S>(reader: &S) -> Value
where
    S: IndentRegionServicePort,
{
    let mut result = None;
    crate::fixtures::with_file("if True:\n    pass\n", &mut |syntax| {
        let mut regions = crate::domain::layout_facts::types::IndentationRegions::default();
        let mut open = crate::domain::layout_facts::types::IndentationRegions::default();
        let mut words = Dictionaries::layer(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        assert!(matches!(
            S::Projection::from((reader, &mut sink)).fill(
                syntax,
                &mut regions,
                &mut open,
                &mut words
            ),
            FileRows::Complete
        ));
        assert_eq!(regions.len(), 2);
        sink.recycle();
        let mut broken = *syntax;
        broken.completeness.lexical = SyntaxCompleteness::Incomplete;
        let answer = S::Projection::from((reader, &mut sink)).fill(
            &broken,
            &mut regions,
            &mut open,
            &mut words,
        );
        result = Some((
            matches!(answer, FileRows::Complete),
            sink.columns.len(),
            regions.len(),
        ));
    });
    result.expect("the visitor ran")
}

/// An incomplete stream must never publish the previous module's columns.
fn check<S>(service: &S)
where
    S: IndentRegionServicePort,
{
    let source = "if x:\n    pass\n";
    let parsed =
        ruff_python_parser::parse_unchecked(source, ParseOptions::from(PySourceType::Python));
    let fixture = SyntaxFixture::new(
        source,
        parsed.syntax(),
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
    );
    let mut file = fixture.file();
    let mut words = crate::fixtures::contracts::projection_words();
    let mut sink = ColumnSink::default();
    let mut regions = crate::domain::layout_facts::types::IndentationRegions::default();
    let mut open = crate::domain::layout_facts::types::IndentationRegions::default();
    assert_eq!(
        S::Projection::from((service, &mut sink)).fill(&file, &mut regions, &mut open, &mut words),
        FileRows::Complete
    );
    let number = |value| {
        ryo_provider_fixtures::cells(QuietKit)
            .to_bits(RyoLanguageValue::Number(Integer::from(value)))
    };
    assert_eq!(sink.columns.len(), 7);
    assert_eq!(sink.columns[3], [number(0_i64), number(6_i64)]);
    assert_eq!(sink.columns[4], [number(15_i64), number(15_i64)]);
    sink.recycle();
    file.completeness.lexical = SyntaxCompleteness::Incomplete;
    assert_eq!(
        S::Projection::from((service, &mut sink)).fill(&file, &mut regions, &mut open, &mut words),
        FileRows::Partial(ToolMessage::from(
            "indentation regions require a complete balanced lexical stream".to_owned()
        ))
    );
    assert_eq!(sink.columns.len(), 0);
    assert_eq!(regions.len(), 0);
}

/// Checks a delivery while its tree, dictionary and facts are live.
#[derive(Default)]
struct IndentCounts {
    complete: Option<bool>,
    column_count: usize,
    row_count: usize,
}
impl Receive for IndentCounts {
    fn receive<F>(&mut self, _file: NumberedFile<'_>, facts: &mut F, _symbols: &mut Symbols)
    where
        F: FileFactsServicePort,
    {
        let named_refs = [&INDENT_REGION];
        let mut sink = ColumnSink::default();
        let mut words = Dictionaries::layer(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &FrozenDictionary::default(),
        );
        let mut sinks: [&mut ColumnSink; 1] = [&mut sink];
        let named_req = NamedRequest {
            relations: &named_refs,
            words: &mut words,
        };
        let results = F::Named::from((facts, &mut sinks[..])).named(named_req);
        assert_eq!(results.len(), 1_usize);
        self.complete = Some(matches!(results.first(), Some(Ok(FileRows::Complete))));
        assert!(matches!(
            results.first(),
            Some(Ok(FileRows::Complete | FileRows::Partial(_)))
        ));
        self.column_count = sink.columns.len();
        self.row_count = sink.columns.first().map_or(0_usize, Vec::len);
        assert_eq!(sink.puts, self.column_count);
        assert!(sink.takes >= sink.puts);
        sink.recycle();
    }
}
