//! Unit tests for Python's named `indent-region` relation.

use super::constants::INDENT_REGION;
use super::service::IndentRegionService;

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::ColumnSink;
use crate::fixtures::contract::{EmptyProject, QuietKit};
use ryo_language::{
    ByteSlice, FieldRequest, FileId, FileRows, FileTree, LanguageNaming, NoteRequest, SourcePath,
    Symbols, TableFill, VisitRequest, WalkRequest, layer, name_ref_literal,
};

/// Source snippet fed into the `indent-region` named relation test.
type Input = &'static [u8];
/// `(column_count, row_count)` emitted for the snippet.
type Value = (usize, usize);
/// Failure type (infallible in these cases).
type Failure = ();

/// Test cases for the `indent_region` service.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("nested_blocks_emit_expected_schema_and_rows"),
    word: Word::Succeeds,
    input: || b"def outer():\n    if True:\n        x = 1\n    return 2\n",
    expect: Expect::Value((7_usize, 3_usize)),
}];

/// Runs `indent-region` over `source` and returns `(columns, rows)`.
fn subject(source: Input) -> Value {
    let _: IndentRegionService = IndentRegionService;
    assert_eq!(INDENT_REGION.name, name_ref_literal(b"indent-region"));
    assert_eq!(INDENT_REGION.columns.len(), 7_usize);

    let connection = match crate::linked(QuietKit) {
        Ok(connection) => connection,
        Err(error) => panic!("linked failed: {error}"),
    };
    let mut reader = connection.walk().open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let project = EmptyProject::default();
    let named_refs = [&INDENT_REGION];
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("indent.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Wanted,
        },
        needs: ryo_language::RelationNeeds(&[]),
        named: &named_refs,
        project: &project,
    };
    let mut column_count = 0_usize;
    let mut row_count = 0_usize;
    let visited = reader.visit(request, &mut tree, &mut symbols, &mut |file, _symbols| {
        let mut sink = ColumnSink::default();
        let mut words = layer(&ryo_language::FrozenDictionary::default());
        let mut sinks: [&mut dyn TableFill; 1] = [&mut sink];
        let named_req = ryo_language::NamedRequest {
            tree: file.tree,
            relations: &named_refs,
            request: WalkRequest {
                path: SourcePath::from("indent.py"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source),
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                fields: FieldRequest::Wanted,
            },
            project: &project,
            words: &mut words,
            symbols: &mut Symbols::default(),
        };
        let results = file.facts.named(named_req, &mut sinks);
        assert_eq!(results.len(), 1_usize);
        assert!(matches!(results[0], Ok(FileRows::Complete)));
        column_count = sink.columns.len();
        row_count = sink.columns.first().map_or(0_usize, Vec::len);
        assert_eq!(sink.puts, column_count);
        assert!(sink.takes >= sink.puts);
        sink.recycle();
    });
    assert_eq!(visited, Ok(()), "visit must succeed: {visited:?}");
    (column_count, row_count)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
