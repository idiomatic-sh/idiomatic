//! Unit tests for Rust's `mention` named relation: walks `tests/fixtures/relations/mention/input.rs`,
//! fills via `FactSource::named`, and checks 5-column layout and exact decoded rows.

use super::constants::MENTION;
use super::service::MentionService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::service::kinds;
use crate::fixtures::contract::{
    ColumnSink, EmptyProject, Expected, MentionExpectedRow, decode_columns, expected_rows, file,
    name, node, span,
};
use crate::fixtures::contracts::walk;
use crate::fixtures::decode::Cell;
use ryo_language::walk::interface::WalkUseCase as _;
use ryo_language::{
    ByteSlice, CellKind, FactSource, FieldRequest, FileFacts, FileId, FileRows, FileTree,
    FileVisit, LanguageNaming, NamedRequest, NoteRequest, RelationNeeds, SourcePath, Symbols,
    WalkRequest,
};

/// Mention input fixture bytes.
const INPUT: &str = include_str!("../../../tests/fixtures/relations/mention/input.rs");

/// Expected rows for `tests/fixtures/relations/mention/input.rs`.
const EXPECTED: &[MentionExpectedRow] = &[
    MentionExpectedRow {
        occurrence: node(24),
        owner: node(1),
        target: name("alpha"),
        file: file("mention/input.rs"),
        span: span((2, 14), (2, 19)),
    },
    MentionExpectedRow {
        occurrence: node(27),
        owner: node(1),
        target: name("beta"),
        file: file("mention/input.rs"),
        span: span((2, 21), (2, 25)),
    },
    MentionExpectedRow {
        occurrence: node(44),
        owner: node(1),
        target: name("gamma"),
        file: file("mention/input.rs"),
        span: span((3, 20), (3, 25)),
    },
];

/// Visitor invoking `FactSource::named` for `&MENTION`.
struct MentionVisitor<'a> {
    /// Original walk request.
    request: WalkRequest<'a>,
    /// Expected column kinds of `MENTION`.
    kinds: Vec<CellKind>,
    /// Decoded rows returned by `mention`.
    rows: Vec<Vec<Cell>>,
    /// Number of columns written.
    columns: usize,
    /// Status returned by `named`.
    complete: bool,
}

impl FileVisit for MentionVisitor<'_> {
    fn visit<F>(&mut self, file: FileFacts<'_, F>)
    where
        F: FactSource,
    {
        let mut words = ryo_language::layer(&ryo_language::FrozenDictionary::default());
        let mut symbols = Symbols::default();
        let project = EmptyProject::default();
        let mut sink = ColumnSink::default();
        let results = file.facts.named(
            NamedRequest {
                tree: file.tree,
                relations: &[&MENTION],
                request: self.request,
                project: &project,
                words: &mut words,
                symbols: &mut symbols,
            },
            &mut [&mut sink],
        );
        self.complete = matches!(results.as_slice(), [Ok(FileRows::Complete)]);
        self.columns = sink.columns.len();
        let lookup = ryo_language::freeze(words);
        self.rows = decode_columns(
            &sink,
            &self.kinds,
            &lookup,
            INPUT.as_bytes(),
            "mention/input.rs",
            &[],
        );
    }
}

/// Scenarios for `mention`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Walks `tests/fixtures/relations/mention/input.rs` and compares every column and row.
    Fixture,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

/// Case table for `mention`.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("a_row_is_5_numbers_in_column_order"),
    word: Word::Succeeds,
    input: || Scenario::Fixture,
    expect: Expect::Value("complete,5,matched"),
}];

/// Runs `mention` over its fixture and compares against `EXPECTED`.
fn subject(scenario: Input) -> Value {
    assert_eq!(format!("{MentionService:?}"), "MentionService");
    match scenario {
        Scenario::Fixture => {
            let instance = walk();
            let request = WalkRequest {
                path: SourcePath::from("mention/input.rs"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(INPUT.as_bytes()),
                naming: LanguageNaming::Named,
                notes: NoteRequest::Unwanted,
                fields: FieldRequest::Wanted,
            };
            let mut scratch = crate::inbound::use_cases::walk::use_case::RustScratch::default();
            let mut file_tree = FileTree::default();
            let mut tree = ryo_language::writer(
                &mut file_tree,
                ryo_language::count_from_le_bytes(kinds().count().to_le_bytes()),
            );
            let mut visitor = MentionVisitor {
                request,
                kinds: MENTION.columns.iter().map(|col| col.kind).collect(),
                rows: Vec::new(),
                columns: 0,
                complete: false,
            };
            let walk_res = instance.walk(
                request,
                RelationNeeds(&[]),
                &mut tree,
                &mut scratch,
                &mut visitor,
            );
            assert_eq!(walk_res, Ok(()));
            let Expected { mut rows, .. } = expected_rows(EXPECTED);
            rows.sort();
            let matched = if visitor.rows == rows {
                "matched"
            } else {
                "mismatch"
            };
            let status = if visitor.complete {
                "complete"
            } else {
                "incomplete"
            };
            Box::leak(format!("{status},{},{matched}", visitor.columns).into_boxed_str())
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
