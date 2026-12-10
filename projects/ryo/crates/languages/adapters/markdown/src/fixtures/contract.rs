//! Local test support for the Markdown language crate: typed fixture expectations,
//! `ColumnSink`, `EmptyProject`, and `QuietKit`.

use ryo_language::{
    CellWord, FilePath, FileProject, Instruments, KindBits, MeasurementCount, ObservedEntries,
    ObservedEntryState, Offset, OutcomeName, PointName, ProjectSearchScope, Relation, TableFill,
};
use std::path::Path;

/// Simple columnar sink implementing `TableFill` for per-file unit test fills.
#[derive(Debug, Default)]
pub(crate) struct ColumnSink {
    /// Columns pushed in order, stored as raw `u64` words.
    pub(crate) columns: Vec<Vec<u64>>,
}

impl TableFill for ColumnSink {
    fn take(&mut self) -> Vec<CellWord> {
        Vec::new()
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.columns
            .push(cells.into_iter().map(u64::from).collect());
    }
}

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

/// Why a kind or column is not shown by any fixture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Why(pub(crate) &'static str);

/// A kind's name in a fixture report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KindName(pub(crate) Box<str>);

/// Markdown source text that demonstrates one syntax kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SampleText(pub(crate) &'static str);

/// How one syntax kind is demonstrated or why no relation models it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    /// A short Markdown snippet whose tree contains this node kind.
    Node(SampleText),
    /// A short Markdown snippet whose tree contains this token kind.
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

/// A decoded cell value for oracle and expected-row comparisons.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Cell {
    /// Element id in preorder.
    Node(u32),
    /// Symbol text.
    Name(String),
    /// File display path.
    File(String),
    /// Line/column span.
    Span(Point, Point),
    /// Signed integer.
    Number(i64),
    /// Boolean flag.
    Flag(bool),
}

/// One-based `(line, column)` source point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Point {
    /// One-based line number.
    pub(crate) line: usize,
    /// One-based column offset in bytes.
    pub(crate) column: usize,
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

/// Independent semantic oracle checking rows against the parser library's model.
pub(crate) type Oracle = fn(&str, &OracleRows) -> Vec<String>;

/// What a fixture cannot show for a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unshown {
    /// A specific closed-vocabulary word never emitted by this language.
    Word(&'static str),
}

/// Explanation of a column value that Markdown never produces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Unfilled {
    /// Relation name.
    pub(crate) relation: &'static str,
    /// Column name.
    pub(crate) column: &'static str,
    /// Unshown word or value.
    pub(crate) unshown: Unshown,
    /// Reason it never applies in Markdown.
    pub(crate) reason: Why,
}

/// Expected rows for one catalog relation fixture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Expected {
    /// Target catalog relation.
    pub(crate) relation: Relation,
    /// Expected cells row-by-row.
    pub(crate) rows: Vec<Vec<Cell>>,
}

/// Full typed fixture set owned by `ryo_markdown`.
#[derive(Debug)]
pub(crate) struct Fixtures {
    /// Every grammar kind with its demonstration sample or unread reason.
    pub(crate) kinds: Vec<KindSample>,
    /// Expected rows for all 12 catalog relation fixtures.
    pub(crate) relations: Vec<Expected>,
    /// Independent library tree walk.
    pub(crate) shape: Option<Shape>,
    /// Independent semantic oracle.
    pub(crate) oracle: Option<Oracle>,
    /// Unfilled column explanations.
    pub(crate) unfilled: Vec<Unfilled>,
}

/// Expected node id wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExpectedNode(u32);

/// Expected symbol text wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExpectedName(&'static str);

/// Expected file path wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExpectedFile(&'static str);

/// Expected line/column span wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExpectedSpan(Point, Point);

/// Expected integer wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExpectedNumber(i64);

/// Constructs an expected node id cell.
pub(crate) const fn node(id: u32) -> ExpectedNode {
    ExpectedNode(id)
}

/// Constructs an expected symbol name cell.
pub(crate) const fn name(text: &'static str) -> ExpectedName {
    ExpectedName(text)
}

/// Constructs an expected file path cell.
pub(crate) const fn file(path: &'static str) -> ExpectedFile {
    ExpectedFile(path)
}

/// Constructs an expected `(start_line, start_col)..(end_line, end_col)` span cell.
pub(crate) const fn span(start: (usize, usize), end: (usize, usize)) -> ExpectedSpan {
    ExpectedSpan(
        Point {
            line: start.0,
            column: start.1,
        },
        Point {
            line: end.0,
            column: end.1,
        },
    )
}

/// Constructs an expected signed integer cell.
pub(crate) const fn number(value: i64) -> ExpectedNumber {
    ExpectedNumber(value)
}

/// Converts a typed expected row struct into its catalog relation and cell list.
pub(crate) trait ExpectedRow {
    /// The catalog relation this row belongs to.
    const RELATION: Relation;

    /// Converts this row into ordered `Cell` values.
    fn cells(&self) -> Vec<Cell>;
}

/// Builds an `Expected` fixture record from a static slice of typed expected rows.
pub(crate) fn expected_rows<R>(rows: &[R]) -> Expected
where
    R: ExpectedRow,
{
    Expected {
        relation: R::RELATION,
        rows: rows.iter().map(ExpectedRow::cells).collect(),
    }
}

/// Field type for one column kind in an `*ExpectedRow` struct.
macro_rules! expected_field_ty {
    (Node) => {
        ExpectedNode
    };
    (Number) => {
        ExpectedNumber
    };
    (Symbol) => {
        ExpectedName
    };
    (File) => {
        ExpectedFile
    };
    (Span) => {
        ExpectedSpan
    };
    (Flag) => {
        bool
    };
}

/// Cell conversion for one column kind in an `*ExpectedRow` struct.
macro_rules! expected_cell {
    (Node, $value:expr) => {
        Cell::Node($value.0)
    };
    (Number, $value:expr) => {
        Cell::Number($value.0)
    };
    (Symbol, $value:expr) => {
        Cell::Name($value.0.to_owned())
    };
    (File, $value:expr) => {
        Cell::File($value.0.to_owned())
    };
    (Span, $value:expr) => {
        Cell::Span($value.0, $value.1)
    };
    (Flag, $value:expr) => {
        Cell::Flag($value)
    };
}

/// Defines a typed `*ExpectedRow` struct and its `ExpectedRow` impl.
macro_rules! define_expected_rows {
    (
        $(
            $name:ident ($relation:ident) {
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
                const RELATION: Relation = Relation::$relation;

                fn cells(&self) -> Vec<Cell> {
                    vec![ $( expected_cell!($kind, self.$field) ),+ ]
                }
            }
        )*
    };
}

define_expected_rows! {
    CommentExpectedRow(Comment) { id: Node, text: Symbol, file: File, span: Span, doc: Flag }
    DefinesExpectedRow(Defines) { id: Node, kind: Symbol, refinement: Symbol, name: Symbol, owner: Node, file: File, span: Span }
    ProseExpectedRow(Prose) { id: Node, owner: Node, text: Symbol, file: File, span: Span }
    ReferenceExpectedRow(Reference) { occurrence: Node, owner: Node, target: Symbol, file: File, span: Span }
    ScopeExpectedRow(Scope) { parent: Node, child: Node, file: File, span: Span }
    StringLiteralExpectedRow(StringLiteral) { occurrence: Node, owner: Node, value: Symbol, file: File, span: Span, import: Flag }
    SourceLocationExpectedRow(SourceLocation) {
        id: Node, file: File, span: Span, start_line: Number, end_line: Number,
        start_byte: Number, end_byte: Number, start_column: Number, end_column: Number
    }
    SyntaxErrorExpectedRow(SyntaxError) { id: Node, message: Symbol, phase: Symbol, impact: Symbol, code: Symbol, file: File, span: Span }
    SyntaxTreeExpectedRow(SyntaxTree) { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
    SemanticSyntaxExpectedRow(SemanticSyntax) { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
    SyntaxChildExpectedRow(SyntaxChild) { parent: Node, child: Node, field: Symbol, ordinal: Number, file: File }
    SemanticChildExpectedRow(SemanticChild) { parent: Node, child: Node, field: Symbol, ordinal: Number, file: File }
}
