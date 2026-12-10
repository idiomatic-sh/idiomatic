//! Local test support for the TOML language crate: typed fixture expectations, in-memory `TableFill`
//! sink, and quiet measuring kit.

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

/// Pooled columnar sink implementing `TableFill`.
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
    /// Absent source span.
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

/// Why a kind or column is not shown by any fixture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Why(pub(crate) &'static str);

/// A kind's name in a fixture report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KindName(pub(crate) Box<str>);

/// TOML source text that demonstrates one syntax kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SampleText(pub(crate) &'static str);

/// How one syntax kind is demonstrated or why no relation models it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    /// A short TOML snippet whose tree contains this node kind.
    Node(SampleText),
    /// A short TOML snippet whose tree contains this token kind.
    Token(SampleText),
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
    /// An independent walk of the parser library's tree.
    Walk(LibraryWalk),
}

/// The rows of one relation written for a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RelationRows {
    /// The relation.
    pub(crate) relation: Relation,
    /// Sorted rows.
    pub(crate) rows: Vec<Vec<Cell>>,
}

/// The rows a language wrote for a file, relation by relation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OracleRows(pub(crate) Vec<RelationRows>);

impl OracleRows {
    /// The rows of `relation`, or empty if absent.
    #[must_use = "the oracle inspects the rows of the requested relation"]
    pub(crate) fn of(&self, relation: Relation) -> &[Vec<Cell>] {
        self.0
            .iter()
            .find(|each| each.relation == relation)
            .map_or(&[], |each| each.rows.as_slice())
    }
}

/// Independent semantic oracle checking rows against the parser library's model.
pub(crate) type Oracle = fn(&str, &OracleRows) -> Vec<String>;

/// A symbol expectation: literal text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Text {
    /// Exact symbol text.
    Written(&'static str),
}

impl Text {
    /// Converts `self` into a `Cell`.
    #[must_use = "converts a symbol expectation into its cell form"]
    pub(crate) fn cell(self) -> Cell {
        match self {
            Self::Written(text) => Cell::Name(text.to_owned()),
        }
    }
}

/// File path expectation in a fixture row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileName(pub(crate) &'static str);

/// Span expectation in a fixture row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stretch {
    /// Whether this expectation has a source location.
    pub(crate) located: bool,
    /// Start coordinate.
    pub(crate) from: Point,
    /// End coordinate.
    pub(crate) to: Point,
}

/// Signed integer expectation in a fixture row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Count(pub(crate) i64);

/// Node position expectation.
#[must_use = "constructs a node expectation cell"]
pub(crate) const fn node(place: u32) -> Position {
    ryo_language::position_from_le_bytes(place.to_le_bytes())
}

/// Symbol text expectation.
#[must_use = "constructs a symbol text expectation cell"]
pub(crate) const fn name(text: &'static str) -> Text {
    Text::Written(text)
}

/// File path expectation.
#[must_use = "constructs a file path expectation cell"]
pub(crate) const fn file(path: &'static str) -> FileName {
    FileName(path)
}

/// Source span expectation from `(line, column)` to `(line, column)`.
#[must_use = "constructs a span expectation cell"]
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

/// Signed integer expectation.
#[must_use = "constructs a number expectation cell"]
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

/// One typed expected row of a fixture.
pub(crate) trait ExpectedRow {
    /// Fixture directory name for this relation.
    const FOLDER: &'static str;

    /// Cells of the row in column order.
    fn cells(&self) -> Vec<Cell>;
}

/// Expected rows for one syntax relation fixture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Expected {
    /// Relation fixture directory name.
    pub(crate) relation: &'static str,
    /// Expected rows.
    pub(crate) rows: Vec<Vec<Cell>>,
}

/// Builds an `Expected` from a slice of typed expected rows.
#[must_use = "collects typed expected rows into an Expected"]
pub(crate) fn expected_rows<Row>(rows: &[Row]) -> Expected
where
    Row: ExpectedRow,
{
    Expected {
        relation: Row::FOLDER,
        rows: rows.iter().map(ExpectedRow::cells).collect(),
    }
}

/// A column or closed-set word that the language's fixtures never populate, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Unfilled {
    /// Relation folder name.
    pub(crate) relation: &'static str,
    /// Column name.
    pub(crate) column: &'static str,
    /// What cannot be shown.
    pub(crate) unshown: Unshown,
    /// Why it never applies.
    pub(crate) reason: Why,
}

/// What a fixture cannot show of a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unshown {
    /// One specific closed-set word.
    Word(&'static str),
}

/// Everything the language's fixtures declare.
#[derive(Clone, Debug)]
pub(crate) struct Fixtures {
    /// Demonstrated kinds in kind-code order.
    pub(crate) kinds: Vec<KindSample>,
    /// Expected rows for syntax relation fixtures.
    pub(crate) relations: Vec<Expected>,
    /// Independent parser tree walk.
    pub(crate) shape: Option<Shape>,
    /// Independent semantic oracle.
    pub(crate) oracle: Option<Oracle>,
    /// Unfillable columns/words with reasons.
    pub(crate) unfilled: Vec<Unfilled>,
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

/// Defines a typed `*ExpectedRow` struct and its `ExpectedRow` impl.
macro_rules! define_expected_rows {
    (
        $(
            $name:ident ($folder:literal) {
                $( $field:ident : $kind:ident ),+ $(,)?
            }
        )*
    ) => {
        $(
            /// Typed expected row for this relation fixture.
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
        decoded: Symbol, key: Symbol, kind: Symbol, occurrence: Node, ordinal: Number, owner: Node,
        file: File, span: Span, text: Symbol, boolean: Flag, integer: Number, float: Symbol,
        datetime: Symbol, radix: Number
    }
    MappingExpectedRow("mapping") { id: Node, kind: Symbol, ordinal: Number, owner: Node, file: File }
    SemanticChildExpectedRow("semantic_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SemanticSyntaxExpectedRow("semantic_syntax") { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
    SequenceElementExpectedRow("sequence_element") {
        decoded: Symbol, kind: Symbol, occurrence: Node, ordinal: Number, owner: Node, file: File,
        span: Span, text: Symbol, boolean: Flag, integer: Number, float: Symbol, datetime: Symbol,
        radix: Number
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
