//! Local fixture contract types owned by `idiomatic-sh-ryo-json` unit tests.

use ryo_language::{
    CellWord, FilePath, FileProject, Instruments, Integer, KindBits, MeasurementCount,
    ObservedEntries, ObservedEntryState, Offset, OutcomeName, PointName, Position,
    ProjectSearchScope, Relation, TableFill,
};
use std::path::Path;

/// In-memory columnar sink counting pushed columns and row lengths for unit tests.
#[derive(Debug, Default)]
pub(crate) struct ColumnSink {
    /// Emitted columns in positional order.
    pub(crate) columns: Vec<Vec<CellWord>>,
}

impl TableFill for ColumnSink {
    fn take(&mut self) -> Vec<CellWord> {
        Vec::new()
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.columns.push(cells);
    }
}

/// Measuring kit that records nothing, used by unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Empty `FileProject` double for unit-test walks.
#[derive(Debug, Default)]
pub(crate) struct EmptyProject {
    /// Default search scope.
    scope: ProjectSearchScope,
}

impl FileProject for EmptyProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }

    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// One-based line and column coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Point {
    /// One-based line number.
    pub(crate) line: u32,
    /// One-based column number.
    pub(crate) column: u32,
}

/// Decoded cell value for fixture expectations and oracle comparison.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Cell {
    /// Absent source location.
    Unlocated,
    /// Node position.
    Node(u32),
    /// Interned symbol text.
    Name(String),
    /// File path.
    File(String),
    /// Source span `(start, end)`.
    Span(Point, Point),
    /// Signed integer.
    Number(Integer),
    /// Boolean flag.
    Flag(bool),
}

/// Static text expectation used by `tests/fixtures/relations/*/expected.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Text {
    /// Literal expected text.
    Written(&'static str),
}

impl Text {
    /// Converts into a `Cell`.
    #[must_use = "converts expected text into a Cell"]
    pub(crate) fn cell(self) -> Cell {
        match self {
            Self::Written(text) => Cell::Name(text.to_owned()),
        }
    }
}

/// File path expectation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileName(pub(crate) &'static str);

/// Source span expectation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stretch {
    /// Whether located.
    pub(crate) located: bool,
    /// Start coordinate.
    pub(crate) from: Point,
    /// End coordinate.
    pub(crate) to: Point,
}

/// Signed integer expectation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Count(pub(crate) i64);

/// Node position constructor for `expected.rs`.
#[must_use = "constructs an expected node position"]
pub(crate) const fn node(place: u32) -> Position {
    ryo_language::position_from_le_bytes(place.to_le_bytes())
}

/// Text constructor for `expected.rs`.
#[must_use = "constructs an expected symbol text"]
pub(crate) const fn name(text: &'static str) -> Text {
    Text::Written(text)
}

/// File name constructor for `expected.rs`.
#[must_use = "constructs an expected file path"]
pub(crate) const fn file(path: &'static str) -> FileName {
    FileName(path)
}

/// Span constructor for `expected.rs`.
#[must_use = "constructs an expected source span"]
pub(crate) const fn span(from: (u32, u32), to: (u32, u32)) -> Stretch {
    Stretch {
        located: true,
        from: Point {
            line: from.0,
            column: from.1,
        },
        to: Point {
            line: to.0,
            column: to.1,
        },
    }
}

/// Integer constructor for `expected.rs`.
#[must_use = "constructs an expected signed integer"]
pub(crate) const fn number(value: i64) -> Count {
    Count(value)
}

impl From<Stretch> for Cell {
    fn from(stretch: Stretch) -> Self {
        if stretch.located {
            Self::Span(stretch.from, stretch.to)
        } else {
            Self::Unlocated
        }
    }
}

/// Expected decoded rows for one relation fixture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Expected {
    /// Relation folder name.
    pub(crate) relation: &'static str,
    /// Expected rows in decoded `Cell` form.
    pub(crate) rows: Vec<Vec<Cell>>,
}

/// Trait converting one typed expected row into a `Vec<Cell>`.
pub(crate) trait ExpectedRow {
    /// Relation folder name.
    const FOLDER: &'static str;

    /// Converts this expected row into cells.
    fn cells(&self) -> Vec<Cell>;
}

/// Converts a slice of expected rows into an `Expected` value.
#[must_use = "converts expected rows into decoded cells"]
pub(crate) fn expected_rows<Row>(rows: &[Row]) -> Expected
where
    Row: ExpectedRow,
{
    let mut out: Vec<Vec<Cell>> = rows.iter().map(ExpectedRow::cells).collect();
    out.sort();
    Expected {
        relation: Row::FOLDER,
        rows: out,
    }
}

/// Field type for one column kind in an `*ExpectedRow` struct.
macro_rules! expected_field_ty {
    (Node) => {
        Position
    };
    (Number) => {
        Count
    };
    (Symbol) => {
        Text
    };
    (File) => {
        FileName
    };
    (Span) => {
        Stretch
    };
    (Flag) => {
        bool
    };
}

/// Cell conversion for one column kind in an `*ExpectedRow` struct.
macro_rules! expected_cell {
    (Node, $value:expr) => {
        Cell::Node(u32::from($value))
    };
    (Number, $value:expr) => {
        Cell::Number(Integer::from($value.0))
    };
    (Symbol, $value:expr) => {
        $value.cell()
    };
    (File, $value:expr) => {
        Cell::File($value.0.to_owned())
    };
    (Span, $value:expr) => {
        Cell::from($value)
    };
    (Flag, $value:expr) => {
        Cell::Flag($value)
    };
}

/// Defines typed `*ExpectedRow` structs matching JSON's `tests/fixtures/relations/*/expected.rs`.
macro_rules! define_expected_rows {
    (
        $(
            $name:ident ($folder:literal) {
                $( $field:ident : $kind:ident ),+ $(,)?
            }
        )*
    ) => {
        $(
            /// Typed expected row struct for JSON relation fixtures.
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub(crate) struct $name {
                $(
                    /// Column value.
                    pub(crate) $field: expected_field_ty!($kind),
                )+
            }

            impl ExpectedRow for $name {
                const FOLDER: &'static str = $folder;

                fn cells(&self) -> Vec<Cell> {
                    vec![ $( expected_cell!($kind, self.$field) ),+ ]
                }
            }
        )*
    };
}

define_expected_rows! {
    CommentExpectedRow("comment") { id: Node, text: Symbol, file: File, span: Span, doc: Flag }
    EntryExpectedRow("entry") {
        decoded: Symbol, key: Symbol, kind: Symbol, occurrence: Node, ordinal: Number,
        owner: Node, file: File, span: Span, text: Symbol, boolean: Flag,
        integer: Number, float: Symbol, datetime: Symbol, radix: Number
    }
    MappingExpectedRow("mapping") { id: Node, kind: Symbol, ordinal: Number, owner: Node, file: File }
    SemanticChildExpectedRow("semantic_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SemanticSyntaxExpectedRow("semantic_syntax") { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
    SequenceElementExpectedRow("sequence_element") {
        decoded: Symbol, kind: Symbol, occurrence: Node, ordinal: Number, owner: Node,
        file: File, span: Span, text: Symbol, boolean: Flag, integer: Number,
        float: Symbol, datetime: Symbol, radix: Number
    }
    SourceLocationExpectedRow("source_location") {
        id: Node, file: File, span: Span, start_line: Number, end_line: Number,
        start_byte: Number, end_byte: Number, start_column: Number, end_column: Number
    }
    StringLiteralExpectedRow("string_literal") { occurrence: Node, owner: Node, value: Symbol, file: File, span: Span, import: Flag }
    SyntaxChildExpectedRow("syntax_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SyntaxErrorExpectedRow("syntax_error") { id: Node, message: Symbol, phase: Symbol, impact: Symbol, code: Symbol, file: File, span: Span }
    SyntaxTreeExpectedRow("syntax_tree") { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
}

/// Name of a grammar kind in `KindSample`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KindName(pub(crate) String);

/// Sample text exercising a grammar kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SampleText(pub(crate) &'static str);

/// Reason why a grammar kind or column value is unread or unshown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Why(pub(crate) &'static str);

/// How a grammar kind is shown in conformance fixtures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    /// Shown as a node in the sample text.
    Node(SampleText),
    /// Shown as a token in the sample text.
    Token(SampleText),
    /// Not read by any semantic relation, with explanation.
    Unread(Why),
}

/// One grammar kind paired with its sample or unread explanation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KindSample {
    /// Debug name of the kind.
    pub(crate) kind: KindName,
    /// Numeric kind code.
    pub(crate) bits: KindBits,
    /// Sample or unread reason.
    pub(crate) sample: Sample,
}

/// Which column value is declared unshown in fixtures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unshown {
    /// A specific closed-vocabulary word never produced by this language.
    Word(&'static str),
    /// A column never filled with non-empty data by this language.
    Filled,
}

/// Explanation of a column value that fixtures never produce.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Unfilled {
    /// Relation folder name.
    pub(crate) relation: &'static str,
    /// Column name.
    pub(crate) column: &'static str,
    /// Unshown value kind.
    pub(crate) unshown: Unshown,
    /// Why this language never produces it.
    pub(crate) reason: Why,
}

/// Whether a walked library element is a node or a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Leafness {
    /// Composite node.
    Node,
    /// Leaf token.
    Token,
}

/// One node or token from an independent library tree walk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Walked {
    /// Numeric grammar kind code.
    pub(crate) kind: KindBits,
    /// Node vs token leafness.
    pub(crate) leaf: Leafness,
    /// Inclusive start byte offset.
    pub(crate) start: Offset,
    /// Exclusive end byte offset.
    pub(crate) end: Offset,
    /// Child elements in source order.
    pub(crate) children: Vec<Walked>,
}

/// Independent library tree-walk function pointer.
pub(crate) type LibraryWalk = fn(&str) -> Walked;

/// Independent semantic oracle rows keyed by `Relation`.
#[derive(Debug, Default)]
pub(crate) struct OracleRows(pub(crate) Vec<(Relation, Vec<Vec<Cell>>)>);

impl OracleRows {
    /// Returns the rows recorded for `relation`, or an empty slice.
    #[must_use = "returns the rows recorded for the requested relation"]
    pub(crate) fn of(&self, relation: Relation) -> &[Vec<Cell>] {
        self.0
            .iter()
            .find(|(rel, _)| *rel == relation)
            .map_or(&[], |(_, rows)| rows.as_slice())
    }
}

/// Independent semantic oracle function pointer.
pub(crate) type Oracle = fn(&str, &OracleRows) -> Vec<String>;

/// Shape rail supplied by the language's fixtures.
pub(crate) enum Shape {
    /// Independent parser library tree walk.
    Walk(LibraryWalk),
}

/// Full typed fixture bundle for JSON unit checks.
pub(crate) struct Fixtures {
    /// Every grammar kind's sample or unread explanation.
    pub(crate) kinds: Vec<KindSample>,
    /// Expected rows for every answered catalog relation.
    pub(crate) relations: Vec<Expected>,
    /// Independent library tree walk.
    pub(crate) shape: Option<Shape>,
    /// Independent semantic oracle.
    pub(crate) oracle: Option<Oracle>,
    /// Declared unshown column explanations.
    pub(crate) unfilled: Vec<Unfilled>,
}
