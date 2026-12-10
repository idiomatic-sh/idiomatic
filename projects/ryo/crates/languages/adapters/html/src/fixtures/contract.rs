//! Local test support for the HTML language crate: typed fixture expectations, in-memory
//! `TableFill` sink, oracle row types, and quiet measuring kit.

use ryo_language::{
    CellWord, FilePath, FileProject, Instruments, Integer, KindBits, MeasurementCount,
    ObservedEntries, ObservedEntryState, Offset, OutcomeName, PointName, Position,
    ProjectSearchScope, Relation, TableFill,
};
use std::path::Path;

/// Empty `FileProject` double for per-file unit tests without repository observations.
#[derive(Debug, Default)]
pub(crate) struct EmptyProject {
    /// Default empty search scope.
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

/// Measuring kit that records nothing, for tests that do not inspect points.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) {}

    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Columnar sink implementing `TableFill` for unit tests.
#[derive(Debug, Default)]
pub(crate) struct ColumnSink {
    /// Columns pushed by the most recent fill in column order.
    pub(crate) columns: Vec<Vec<CellWord>>,
    /// Reusable column buffers handed back through `take`.
    pool: Vec<Vec<CellWord>>,
}

impl TableFill for ColumnSink {
    fn take(&mut self) -> Vec<CellWord> {
        self.pool.pop().unwrap_or_default()
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.columns.push(cells);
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

/// Decoded cell value for fixture and oracle comparisons.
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

/// Rows for one relation passed to the independent parse5 oracle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RelationRows {
    /// Relation variant.
    pub(crate) relation: Relation,
    /// Decoded rows.
    pub(crate) rows: Vec<Vec<Cell>>,
}

/// Bundle of relation rows passed to the independent parse5 oracle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OracleRows(pub(crate) Vec<RelationRows>);

impl OracleRows {
    /// Returns the rows recorded for `relation`, or an empty slice if absent.
    #[must_use = "returns the recorded rows slice for the requested relation"]
    pub(crate) fn of(&self, relation: Relation) -> &[Vec<Cell>] {
        self.0
            .iter()
            .find(|entry| entry.relation == relation)
            .map_or(&[], |entry| entry.rows.as_slice())
    }
}

/// Why a kind or column is not shown by any fixture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Why(pub(crate) &'static str);

/// A kind's name in a fixture report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KindName(pub(crate) Box<str>);

/// HTML source text that demonstrates one syntax kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SampleText(pub(crate) &'static str);

/// How one syntax kind is demonstrated or why no relation models it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    /// A short HTML snippet whose tree contains this node kind.
    Node(SampleText),
    /// Why no relation reads this kind.
    Unread(Why),
}

/// One syntax kind with its numeric bits and how it is demonstrated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KindSample {
    /// Human-readable kind name.
    pub(crate) kind: KindName,
    /// Numeric kind code.
    pub(crate) bits: KindBits,
    /// Demonstration snippet or unread reason.
    pub(crate) sample: Sample,
}

/// Whether a piece of a tree is a node or a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Leafness {
    /// Holds child pieces.
    Node,
    /// Leaf spelling source bytes.
    Token,
}

/// A piece of the parser library's own tree, in the language's kind bits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Walked {
    /// Kind mapped into the language's vocabulary.
    pub(crate) kind: KindBits,
    /// Whether it is a node or a token.
    pub(crate) leaf: Leafness,
    /// Start byte offset.
    pub(crate) start: Offset,
    /// End byte offset.
    pub(crate) end: Offset,
    /// Direct children in source order.
    pub(crate) children: Vec<Walked>,
}

/// Independent walk of the parser library's own tree.
pub(crate) type LibraryWalk = fn(&str) -> Walked;

/// What a file's syntax tree shape is compared against.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Shape {
    /// Independent parser walk.
    Walk(LibraryWalk),
}

/// Unshown value in an `Unfilled` column explanation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unshown {
    /// Closed-set word never emitted by this language.
    Word(&'static str),
}

/// Explanation for a column value never shown by the language's fixtures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Unfilled {
    /// Relation name.
    pub(crate) relation: &'static str,
    /// Column name.
    pub(crate) column: &'static str,
    /// Unshown value.
    pub(crate) unshown: Unshown,
    /// Explanation.
    pub(crate) reason: Why,
}

/// Complete fixture set owned by this language crate.
#[derive(Debug)]
pub(crate) struct Fixtures {
    /// Demonstration samples for every kind.
    pub(crate) kinds: Vec<KindSample>,
    /// Expected rows for every answered relation.
    pub(crate) relations: Vec<Expected>,
    /// Independent library tree walk.
    pub(crate) shape: Option<Shape>,
    /// Unfilled column explanations.
    pub(crate) unfilled: Vec<Unfilled>,
}

/// Symbol text expectation used by `tests/fixtures/relations/*/expected.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Text {
    /// Literal symbol text.
    Written(&'static str),
}

impl Text {
    /// Converts into a `Cell`.
    #[must_use = "returns the decoded Name cell for this expected text"]
    pub(crate) fn cell(self) -> Cell {
        match self {
            Self::Written(text) => Cell::Name(text.to_owned()),
        }
    }
}

/// File path expectation used by `tests/fixtures/relations/*/expected.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileName(pub(crate) &'static str);

/// Span expectation used by `tests/fixtures/relations/*/expected.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stretch {
    /// Whether located.
    pub(crate) located: bool,
    /// Start coordinate.
    pub(crate) from: Point,
    /// End coordinate.
    pub(crate) to: Point,
}

/// Signed integer expectation used by `tests/fixtures/relations/*/expected.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Count(pub(crate) i64);

/// Node position constructor for fixture `expected.rs` files.
#[must_use = "returns an expected node Position cell"]
pub(crate) const fn node(place: u32) -> Position {
    ryo_language::position_from_le_bytes(place.to_le_bytes())
}

/// Symbol text constructor for fixture `expected.rs` files.
#[must_use = "returns an expected Text literal"]
pub(crate) const fn name(text: &'static str) -> Text {
    Text::Written(text)
}

/// File path constructor for fixture `expected.rs` files.
#[must_use = "returns an expected FileName"]
pub(crate) const fn file(path: &'static str) -> FileName {
    FileName(path)
}

/// Span constructor for fixture `expected.rs` files.
#[must_use = "returns an expected located Stretch span"]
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

/// Unlocated span constructor for fixture `expected.rs` files.
#[must_use = "returns an expected unlocated Stretch span"]
pub(crate) const fn unlocated() -> Stretch {
    Stretch {
        located: false,
        from: Point { line: 0, column: 0 },
        to: Point { line: 0, column: 0 },
    }
}

/// Integer constructor for fixture `expected.rs` files.
#[must_use = "returns an expected signed integer Count"]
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
#[must_use = "returns the sorted expected rows bundle"]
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

/// Defines typed `*ExpectedRow` structs matching `tests/fixtures/relations/*/expected.rs`.
macro_rules! define_expected_rows {
    (
        $(
            $name:ident ($folder:literal) {
                $( $field:ident : $kind:ident ),+ $(,)?
            }
        )*
    ) => {
        $(
            /// Typed expected row struct for relation fixtures.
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
    DefinesExpectedRow("defines") { id: Node, kind: Symbol, refinement: Symbol, name: Symbol, owner: Node, file: File, span: Span }
    ProseExpectedRow("prose") { id: Node, owner: Node, text: Symbol, file: File, span: Span }
    ReferenceExpectedRow("reference") { occurrence: Node, owner: Node, target: Symbol, file: File, span: Span }
    ScopeExpectedRow("scope") { parent: Node, child: Node, file: File, span: Span }
    SemanticChildExpectedRow("semantic_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SemanticSyntaxExpectedRow("semantic_syntax") { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
    SourceLocationExpectedRow("source_location") {
        id: Node, file: File, span: Span, start_line: Number, end_line: Number,
        start_byte: Number, end_byte: Number, start_column: Number, end_column: Number
    }
    StringLiteralExpectedRow("string_literal") { occurrence: Node, owner: Node, value: Symbol, file: File, span: Span, import: Flag }
    SyntaxChildExpectedRow("syntax_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SyntaxErrorExpectedRow("syntax_error") { id: Node, message: Symbol, phase: Symbol, impact: Symbol, code: Symbol, file: File, span: Span }
    SyntaxTreeExpectedRow("syntax_tree") { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
}
