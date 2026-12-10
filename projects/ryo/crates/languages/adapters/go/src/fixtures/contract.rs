//! Local test support for the Go language crate: typed fixture expectations, columnar sink over
//! `ryo_language::TableFill`, and quiet measuring kit.

use super::decode::{Cell, Point};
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

/// Why a kind or column is not shown by any fixture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Why(pub(crate) &'static str);

/// A kind's name in a fixture report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KindName(pub(crate) Box<str>);

/// Go source text that demonstrates one syntax kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SampleText(pub(crate) &'static str);

/// How one syntax kind is demonstrated or why no relation models it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    /// A short Go snippet whose tree contains this node kind.
    Node(SampleText),
    /// A short Go snippet whose tree contains this token kind.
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

/// A piece of the standard parser's own tree, in the language's kind bits.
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

/// Independent walk of the standard parser's own tree.
pub(crate) type LibraryWalk = fn(&str) -> Walked;

/// What a file's syntax tree shape is compared against.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Shape {
    /// An independent walk of the standard parser's tree.
    Standard(LibraryWalk),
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

/// Independent semantic oracle checking rows against the standard parser's model.
pub(crate) type Oracle = fn(&str, &OracleRows) -> Vec<String>;

/// A symbol expectation: literal text or an unknown reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Text {
    /// Exact symbol text.
    Written(&'static str),
    /// Declared unknown reason name.
    Unknown(&'static str),
}

impl Text {
    /// Converts `self` into a `Cell`.
    #[must_use = "converts a symbol expectation into its cell form"]
    pub(crate) fn cell(&self) -> Cell {
        match self {
            Self::Written(text) => Cell::Name((*text).to_owned()),
            Self::Unknown(reason) => Cell::Unknown((*reason).to_owned()),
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

/// Unknown reason expectation.
#[must_use = "constructs an unknown reason expectation cell"]
pub(crate) const fn unknown(reason: &'static str) -> Text {
    Text::Unknown(reason)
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

/// Expected manifest rows for one fixture project under `tests/fixtures/manifests/<case>/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ManifestExpected {
    /// Fixture case directory name.
    pub(crate) case: &'static str,
    /// `(relation_folder, cells)` pairs.
    pub(crate) rows: Vec<(&'static str, Vec<Cell>)>,
}

impl ManifestExpected {
    /// Starts an empty expectation for `case`.
    #[must_use = "starts building a manifest fixture expectation"]
    pub(crate) const fn of(case: &'static str) -> Self {
        Self {
            case,
            rows: Vec::new(),
        }
    }

    /// Appends expected rows for one relation.
    #[must_use = "returns the updated manifest expectation"]
    pub(crate) fn rows<Row>(mut self, rows: &[Row]) -> Self
    where
        Row: ExpectedRow,
    {
        self.rows
            .extend(rows.iter().map(|row| (Row::FOLDER, row.cells())));
        self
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
    /// Any non-empty value.
    Filled,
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
    /// Expected rows for manifest fixtures.
    pub(crate) manifests: Vec<ManifestExpected>,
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
    AnalyzedSourceExpectedRow("analyzed_source") { path: File }
    AnnotatesExpectedRow("annotates") { occurrence: Node, owner: Node, annotation: Symbol, file: File, span: Span }
    AssignsExpectedRow("assigns") { occurrence: Node, binding: Node, value: Node, owner: Node, file: File, span: Span }
    CallArgumentExpectedRow("call_argument") { call: Node, position: Number, expression: Node, passes: Symbol, file: File, span: Span }
    CommentExpectedRow("comment") { id: Node, text: Symbol, file: File, span: Span, doc: Flag }
    DefinesExpectedRow("defines") { id: Node, kind: Symbol, refinement: Symbol, name: Symbol, owner: Node, file: File, span: Span }
    DirectiveExpectedRow("directive") { file: File, span: Span, kind: Symbol, text: Symbol }
    EntryExpectedRow("entry") {
        decoded: Symbol, key: Symbol, kind: Symbol, occurrence: Node, ordinal: Number, owner: Node,
        file: File, span: Span, text: Symbol, boolean: Flag, integer: Number, float: Symbol,
        datetime: Symbol, radix: Number
    }
    FilePackageExpectedRow("file_package") { path: File, package: File }
    FunctionExpectedRow("function") { id: Node, name: Symbol, file: File, span: Span }
    InheritsExpectedRow("inherits") { occurrence: Node, declaration: Node, target: Symbol, file: File, span: Span }
    ManifestDiagnosticExpectedRow("manifest_diagnostic") { file: File, span: Span, location_kind: Symbol, phase: Symbol, schema: Symbol, code: Symbol, message: Symbol }
    MappingExpectedRow("mapping") { id: Node, kind: Symbol, ordinal: Number, owner: Node, file: File }
    PackageDependencyExpectedRow("package_dependency") {
        source: File, target: File, binding: Symbol, package: Symbol, kind: Symbol, condition: Symbol,
        optional: Flag, origin: Symbol, requirement: Symbol, exact: Flag, branch: Symbol, tag: Symbol,
        revision: Symbol, interpreter: Symbol, catalog: Symbol, replacement: Symbol
    }
    ParameterExpectedRow("parameter") { id: Node, kind: Symbol, refinement: Symbol, name: Symbol, ordinal: Number, owner: Node, file: File, span: Span }
    ReferenceExpectedRow("reference") { occurrence: Node, owner: Node, target: Symbol, file: File, span: Span }
    ResolvesExpectedRow("resolves") { occurrence: Node, owner: Node, name: Symbol, definition: Node, file: File, span: Span }
    ScopeExpectedRow("scope") { parent: Node, child: Node, file: File, span: Span }
    SemanticChildExpectedRow("semantic_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SemanticSyntaxExpectedRow("semantic_syntax") { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
    SourceDependencyExpectedRow("source_dependency") { source: File, target: File, span: Span, written: Symbol }
    SourceLocationExpectedRow("source_location") {
        id: Node, file: File, span: Span, start_line: Number, end_line: Number,
        start_byte: Number, end_byte: Number, start_column: Number, end_column: Number
    }
    StaticCallExpectedRow("static_call") { occurrence: Node, owner: Node, target: Symbol, file: File, span: Span }
    StaticImportExpectedRow("static_import") { occurrence: Node, owner: Node, binding: Symbol, target: Symbol, file: File, span: Span }
    StringLiteralExpectedRow("string_literal") { occurrence: Node, owner: Node, value: Symbol, file: File, span: Span, import: Flag }
    SyntaxChildExpectedRow("syntax_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SyntaxErrorExpectedRow("syntax_error") { id: Node, message: Symbol, phase: Symbol, impact: Symbol, code: Symbol, file: File, span: Span }
    SyntaxTreeExpectedRow("syntax_tree") { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
    WorkspaceMemberExpectedRow("workspace_member") { workspace: File, package: File }
}

/// Simple columnar sink implementing `TableFill` for per-file fills.
#[derive(Debug, Default)]
pub(crate) struct ColumnSink {
    /// Columns pushed in order (stored as raw u64 words).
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
