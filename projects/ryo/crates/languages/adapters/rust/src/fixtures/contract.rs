//! Local test support for the Rust language crate: typed fixture expectations, in-memory row
//! collection over `ryo_language::RowWriter` and `TableFill`, and quiet measuring kit.
use super::decode;
use super::decode::{Cell, DecodeContext, Point};
use ryo_language::CatalogServicePort as _;
use ryo_language::CellColumn;
use ryo_language::CellKind;
use ryo_language::CellWord;
use ryo_language::CellsServicePort as _;
use ryo_language::Dictionary;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::KindBits;
use ryo_language::MeasurementCount;
use ryo_language::Missing;
use ryo_language::Offset;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Relation;

use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::UnknownName;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::manifest::types::Resolved;
use ryo_language::connection::concepts::project_rows::types::Delivery;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::errors::ProjectError;
use ryo_language::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use std::collections::BTreeMap;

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

impl Why {
    /// Whether no reason text was written.
    #[must_use = "checks whether a fixture reason is blank"]
    pub(crate) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// A kind's name in a fixture report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KindName(pub(crate) Box<str>);

/// Rust source text that demonstrates one syntax kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SampleText(pub(crate) &'static str);

/// How one syntax kind is demonstrated or why no relation models it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    /// A short Rust snippet whose tree contains this node kind.
    Node(SampleText),
    /// A short Rust snippet whose tree contains this token kind.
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
    pub(crate) fn cell(&self) -> Cell {
        match self {
            Self::Written(text) => Cell::Name((*text).to_owned()),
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
    Position(place)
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

/// Static cell expectation usable in `const CASES` tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Want {
    /// Absent source span.
    Unlocated,
    /// Node position.
    Node(u32),
    /// Symbol text.
    Name(&'static str),
    /// Unknown reason name.
    Unknown(&'static str),
    /// File path.
    File(&'static str),
    /// Located span.
    Span(Point, Point),
    /// Integer value.
    Number(i64),
    /// Boolean flag.
    Flag(bool),
}

/// Static expected rows table.
pub(crate) type Wanted = &'static [&'static [Want]];

/// Name cell for `CASES`.
#[must_use = "constructs a wanted name cell"]
pub(crate) const fn want_name(text: &'static str) -> Want {
    Want::Name(text)
}

/// File cell for `CASES`.
#[must_use = "constructs a wanted file cell"]
pub(crate) const fn want_file(path: &'static str) -> Want {
    Want::File(path)
}

/// Span cell for `CASES`.
#[must_use = "constructs a wanted span cell"]
pub(crate) const fn want_span(from: (u32, u32), to: (u32, u32)) -> Want {
    Want::Span(
        Point {
            line: from.0,
            column: from.1,
        },
        Point {
            line: to.0,
            column: to.1,
        },
    )
}

/// Flag cell for `CASES`.
#[must_use = "constructs a wanted flag cell"]
pub(crate) const fn want_flag(flag: bool) -> Want {
    Want::Flag(flag)
}

/// What a relation wrote for one test input: its decoded rows and any partial causes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Reading {
    /// Decoded rows in sorted order.
    pub(crate) rows: Wanted,
    /// Distinct partial causes in first-seen order.
    pub(crate) causes: &'static [&'static str],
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
    AttributePathExpectedRow("attribute_path") { id: Node, name: Symbol, file: File, span: Span }
    CallArgumentExpectedRow("call_argument") { call: Node, position: Number, expression: Node, passes: Symbol, file: File, span: Span }
    CommentExpectedRow("comment") { id: Node, text: Symbol, file: File, span: Span, doc: Flag }
    DecoratesExpectedRow("decorates") { occurrence: Node, declaration: Node, ordinal: Number, target: Symbol, arguments: Symbol, file: File, span: Span }
    DefinesExpectedRow("defines") { id: Node, kind: Symbol, refinement: Symbol, name: Symbol, owner: Node, file: File, span: Span }
    ExpressionShapeExpectedRow("expression_shape") { id: Node, shape: Node, file: File, span: Span }
    FilePackageExpectedRow("file_package") { path: File, package: File }
    FunctionExpectedRow("function") { id: Node, name: Symbol, file: File, span: Span }
    InheritsExpectedRow("inherits") { occurrence: Node, declaration: Node, target: Symbol, file: File, span: Span }
    ManifestDiagnosticExpectedRow("manifest_diagnostic") { file: File, span: Span, location_kind: Symbol, phase: Symbol, schema: Symbol, code: Symbol, message: Symbol }
    MentionExpectedRow("mention") { occurrence: Node, owner: Node, target: Symbol, file: File, span: Span }
    NumericLiteralExpectedRow("numeric_literal") { id: Node, kind: Symbol, value: Symbol, exact_digits: Flag, file: File, span: Span }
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
    VisibilityExpectedRow("visibility") { occurrence: Node, declaration: Node, text: Symbol, file: File, span: Span }
    WorkspaceMemberExpectedRow("workspace_member") { workspace: File, package: File }
}

/// Collected raw rows and partials across catalog relations.
#[derive(Debug, Default)]
pub(crate) struct Collect {
    /// Raw cell words stored as raw u64 values per relation.
    pub(crate) by_relation: BTreeMap<Relation, Vec<Vec<u64>>>,
    /// Whole-relation partial notices.
    pub(crate) partials: Vec<(Relation, String, Missing)>,
    /// File-scoped partial notices.
    pub(crate) partials_at: Vec<(Relation, FileId, String)>,
}

/// Implements `Rows<Row>` on `Collect` for every catalog relation.
macro_rules! collect_rows {
    (
        $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )*
    ) => {
        $(
            $(
                impl Rows<ryo_language::$row> for Collect {
                    fn write(&mut self, row: ryo_language::$row) {
                        let words = ryo_provider_fixtures::cells(QuietKit).encode_row::<ryo_language::$variant>(row);
                        self.by_relation
                            .entry(Relation::$variant)
                            .or_default()
                            .push(words.as_ref().iter().copied().map(u64::from).collect());
                    }

                    fn partial(&mut self, cause: ReportText<'_>, missing: Missing) {
                        self.partials.push((
                            Relation::$variant,
                            <&str>::from(cause).to_owned(),
                            missing,
                        ));
                    }

                    fn partial_at(&mut self, file: FileId, cause: ReportText<'_>, _missing: Missing) {
                        self.partials_at.push((
                            Relation::$variant,
                            file,
                            <&str>::from(cause).to_owned(),
                        ));
                    }
                }
            )*
        )*
    };
}

collect_rows! {
    syntax {
        Comment comment CommentRow CommentColumn;
        SyntaxError syntax_error SyntaxErrorRow SyntaxErrorColumn;
        NumericLiteral numeric_literal NumericLiteralRow NumericLiteralColumn;
    }
}

impl Collect {
    /// Preserve the project sink's original reports before aggregate formatting.
    pub(crate) fn deliver(&mut self, rows: &mut ProjectFileRows) {
        let mut written = ryo_provider_fixtures::collect(QuietKit);
        let Delivery = Delivery::from((rows, &mut written));
        for (relation, entries) in written.rows() {
            self.by_relation
                .entry(*relation)
                .or_default()
                .extend_from_slice(entries);
        }
        self.partials.extend_from_slice(written.raw_partials());
        self.partials_at.extend(
            written
                .raw_partials_at()
                .iter()
                .map(|(relation, file, cause, _)| (*relation, *file, cause.clone())),
        );
    }
}

/// Runs `resolve` then `read` on a `ProjectUseCase`, collecting rows into `out`.
///
/// # Errors
///
/// Reads a `ProjectEngine` into `out` and returns its `Resolved`.
///
/// # Errors
///
/// Propagates any `ProjectError` returned by `project`.
pub(crate) fn read_project<P>(
    project: &P,
    request: &ProjectRequest<'_>,
    symbols: &mut Symbols,
    out: &mut Collect,
) -> Result<Resolved, ProjectError>
where
    P: ProjectEngine,
{
    let mut rows = ProjectFileRows::default();
    let result = project.project(request, symbols, &mut rows);
    out.deliver(&mut rows);
    result
}

/// Simple columnar sink implementing `TableFill` for named/per-file fills.
#[derive(Debug, Default)]
pub(crate) struct ColumnSink {
    /// Columns pushed in order (stored as raw u64 words).
    pub(crate) columns: Vec<Vec<u64>>,
}

impl TableFill for ColumnSink {
    fn take(&mut self) -> CellColumn {
        CellColumn(Vec::new())
    }

    fn column(&mut self, cells: CellColumn) {
        let cells = cells.0;
        self.columns
            .push(cells.into_iter().map(u64::from).collect());
    }
}

/// Converts a byte offset in `bytes` to one-based `(line, column)`.
#[must_use = "converts a byte offset into its one-based line and column coordinate"]
pub(crate) fn point_of(bytes: &[u8], offset: Offset) -> Point {
    decode::offset_to_point(bytes, offset)
}

/// Leaks decoded `Cell` rows into a `'static` `Wanted` slice for `CASES` comparison.
#[must_use = "converts decoded cell rows into static Want rows for table-driven tests"]
pub(crate) fn kept(rows: Vec<Vec<Cell>>) -> Wanted {
    let rows: Vec<&'static [Want]> = rows
        .into_iter()
        .map(|row| {
            let cells: Vec<Want> = row
                .into_iter()
                .map(|cell| match cell {
                    Cell::Unlocated => Want::Unlocated,
                    Cell::Node(place) => Want::Node(place),
                    Cell::Name(text) => Want::Name(Box::leak(text.into_boxed_str())),
                    Cell::Unknown(reason) => Want::Unknown(Box::leak(reason.into_boxed_str())),
                    Cell::File(path) => Want::File(Box::leak(path.into_boxed_str())),
                    Cell::Span(from, to) => Want::Span(from, to),
                    Cell::Number(num) => Want::Number(i64::from(num)),
                    Cell::Flag(flag) => Want::Flag(flag),
                })
                .collect();
            &*Box::leak(cells.into_boxed_slice())
        })
        .collect();
    Box::leak(rows.into_boxed_slice())
}

/// Decodes collected rows of `relation` into a `Reading` matching the legacy contract helper.
#[must_use = "produces the decoded Reading for test comparison"]
pub(crate) fn written(
    out: &Collect,
    symbols: &Symbols,
    (files, text): (&[&str], &[u8]),
    (shown, relation): (SourcePath<'_>, Relation),
    unknowns: &[UnknownName],
) -> Reading {
    let mut causes: Vec<&'static str> = Vec::new();
    for (rel, cause, _) in &out.partials {
        if *rel == relation && !causes.contains(&cause.as_str()) {
            causes.push(Box::leak(cause.clone().into_boxed_str()));
        }
    }
    for (rel, file_id, cause) in &out.partials_at {
        if *rel != relation {
            continue;
        }
        let at = usize::try_from(u32::from(*file_id))
            .ok()
            .and_then(|place| files.get(place))
            .map_or(String::new(), |path| format!(" (in {path})"));
        let formatted = format!("{cause}{at}");
        if !causes.contains(&formatted.as_str()) {
            causes.push(Box::leak(formatted.into_boxed_str()));
        }
    }
    let kinds = ryo_provider_fixtures::catalog(QuietKit).kinds(relation);
    let shown_str: &str = shown.into();
    let context = DecodeContext {
        symbols: Some(symbols),
        lookup: None,
        bytes: text,
        files,
        shown: shown_str,
        unknowns,
    };
    let mut rows: Vec<Vec<Cell>> = out
        .by_relation
        .get(&relation)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|words| {
            kinds
                .iter()
                .zip(words.iter())
                .map(|(kind, word)| {
                    decode::decode_word(*kind, CellWord::from(*word), &context, QuietKit)
                })
                .collect()
        })
        .collect();
    rows.sort();
    Reading {
        rows: kept(rows),
        causes: Box::leak(causes.into_boxed_slice()),
    }
}

/// Decodes a columnar `ColumnSink` against explicit column `kinds` and frozen `lookup`.
#[must_use = "decodes columnar cell words into sorted cell rows"]
pub(crate) fn decode_columns(
    sink: &ColumnSink,
    kinds: &[CellKind],
    lookup: &Dictionary,
    text: &[u8],
    shown: &str,
    unknowns: &[UnknownName],
) -> Vec<Vec<Cell>> {
    let context = DecodeContext {
        symbols: None,
        lookup: Some(lookup),
        bytes: text,
        files: &[],
        shown,
        unknowns,
    };
    let row_count = sink.columns.first().map_or(0, Vec::len);
    let mut rows = Vec::with_capacity(row_count);
    for row_idx in 0..row_count {
        let mut row = Vec::with_capacity(kinds.len());
        for (col_idx, kind) in kinds.iter().enumerate() {
            if let Some(word) = sink.columns.get(col_idx).and_then(|col| col.get(row_idx)) {
                row.push(decode::decode_word(
                    *kind,
                    CellWord::from(*word),
                    &context,
                    QuietKit,
                ));
            }
        }
        rows.push(row);
    }
    rows.sort();
    rows
}
