//! Shared integration-test support for `idiomatic-sh-ryo-rust`: typed row expectations,
//! in-memory `RowWriter` and `TableFill` sinks, decoding helpers, and quiet measuring kit.

use super::tables_fake::{Collect, ColumnSink};
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, CellKind, CellWord, Cells as _, CellsService,
    ColumnNumber, ColumnSet, Demand, FilePath, FileProject, Flag, FrozenDictionary, Instruments,
    Integer, Lookup as _, MeasurementCount, NO_FILE, NO_SPAN, NO_SYMBOL, ObservedEntries,
    ObservedEntryState, Offset, OutcomeName, PointName, Position, ProjectSearchScope, Relation,
    Symbol, SymbolTable as _, SymbolTableService, SymbolText, Symbols, Terms as _, TermsService,
    TextId, UnknownName, Value,
};
use std::path::Path;

/// Measuring kit that records nothing, for tests that do not inspect instrumentation points.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Empty `FileProject` double for per-file walks without repository observations.
#[derive(Debug, Default)]
pub(crate) struct EmptyProject {
    /// Default undeclared project search scope.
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

/// Builds a `Demand` requesting all `count` columns in positional order.
#[must_use = "constructs a full-column demand for a relation fill"]
pub(crate) fn all_columns(count: usize) -> Demand {
    let cols: Vec<ColumnNumber> = (0..count)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols.into_boxed_slice()))
}

/// One-based line and column coordinate matching build-139 `Want` debug formatting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Point {
    /// One-based line number.
    pub(crate) line: u32,
    /// One-based column number.
    pub(crate) column: u32,
}

/// Decoded cell value for exact fixture and frozen-route comparisons.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Cell {
    /// Absent source location.
    Unlocated,
    /// Node position (or canonical hashed node id in frozen route digests).
    Node(u32),
    /// Interned symbol text.
    Name(String),
    /// Declared unknown reason name.
    Unknown(String),
    /// File path.
    File(String),
    /// Source span `(start, end)`.
    Span(Point, Point),
    /// Signed integer.
    Number(Integer),
    /// Boolean flag.
    Flag(bool),
}

/// Static cell expectation matching build-139 `Want` debug formatting for frozen route digests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Want<'a> {
    /// Absent source location.
    Unlocated,
    /// Node position or hashed node key.
    Node(u32),
    /// Interned symbol text.
    Name(&'a str),
    /// Declared unknown reason name.
    Unknown(&'a str),
    /// File path.
    File(&'a str),
    /// Source span.
    Span(Point, Point),
    /// Signed integer.
    Number(i64),
    /// Boolean flag.
    Flag(bool),
}

impl Cell {
    /// Borrows this decoded cell as a `Want` for build-139-compatible `Debug` formatting.
    #[must_use = "converts a decoded cell into its build-139 Want view"]
    pub(crate) fn as_want(&self) -> Want<'_> {
        match self {
            Self::Unlocated => Want::Unlocated,
            Self::Node(place) => Want::Node(*place),
            Self::Name(text) => Want::Name(text.as_str()),
            Self::Unknown(reason) => Want::Unknown(reason.as_str()),
            Self::File(path) => Want::File(path.as_str()),
            Self::Span(from, to) => Want::Span(*from, *to),
            Self::Number(num) => Want::Number(i64::from(*num)),
            Self::Flag(flag) => Want::Flag(*flag),
        }
    }
}

/// Symbol text expectation used by `tests/fixtures/relations/*/expected.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Text {
    /// Literal symbol text.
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
#[must_use = "constructs an expected node position"]
pub(crate) const fn node(place: u32) -> Position {
    ryo_language::position_from_le_bytes(place.to_le_bytes())
}

/// Symbol text constructor for fixture `expected.rs` files.
#[must_use = "constructs an expected symbol text"]
pub(crate) const fn name(text: &'static str) -> Text {
    Text::Written(text)
}

/// File path constructor for fixture `expected.rs` files.
#[must_use = "constructs an expected file path"]
pub(crate) const fn file(path: &'static str) -> FileName {
    FileName(path)
}

/// Span constructor for fixture `expected.rs` files.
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

/// Integer constructor for fixture `expected.rs` files.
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
    AnnotatesExpectedRow("annotates") { occurrence: Node, owner: Node, annotation: Symbol, file: File, span: Span }
    AssignsExpectedRow("assigns") { occurrence: Node, binding: Node, value: Node, owner: Node, file: File, span: Span }
    AttributePathExpectedRow("attribute_path") { id: Node, name: Symbol, file: File, span: Span }
    CallArgumentExpectedRow("call_argument") { call: Node, position: Number, expression: Node, passes: Symbol, file: File, span: Span }
    CommentExpectedRow("comment") { id: Node, text: Symbol, file: File, span: Span, doc: Flag }
    DecoratesExpectedRow("decorates") { occurrence: Node, declaration: Node, ordinal: Number, target: Symbol, arguments: Symbol, file: File, span: Span }
    DefinesExpectedRow("defines") { id: Node, kind: Symbol, refinement: Symbol, name: Symbol, owner: Node, file: File, span: Span }
    ExpressionShapeExpectedRow("expression_shape") { id: Node, shape: Node, file: File, span: Span }
    FunctionExpectedRow("function") { id: Node, name: Symbol, file: File, span: Span }
    InheritsExpectedRow("inherits") { occurrence: Node, declaration: Node, target: Symbol, file: File, span: Span }
    MentionExpectedRow("mention") { occurrence: Node, owner: Node, target: Symbol, file: File, span: Span }
    NumericLiteralExpectedRow("numeric_literal") { id: Node, kind: Symbol, value: Symbol, exact_digits: Flag, file: File, span: Span }
    ParameterExpectedRow("parameter") { id: Node, kind: Symbol, refinement: Symbol, name: Symbol, ordinal: Number, owner: Node, file: File, span: Span }
    ReferenceExpectedRow("reference") { occurrence: Node, owner: Node, target: Symbol, file: File, span: Span }
    ResolvesExpectedRow("resolves") { occurrence: Node, owner: Node, name: Symbol, definition: Node, file: File, span: Span }
    ScopeExpectedRow("scope") { parent: Node, child: Node, file: File, span: Span }
    SemanticChildExpectedRow("semantic_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SemanticSyntaxExpectedRow("semantic_syntax") { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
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
}

/// Converts a byte offset into one-based `(line, column)`.
#[must_use = "converts a byte offset to its one-based line and column"]
pub(crate) fn offset_to_point(bytes: &[u8], offset: Offset) -> Point {
    let target = usize::try_from(u32::from(offset))
        .unwrap_or(bytes.len())
        .min(bytes.len());
    let mut line = 1_u32;
    let mut line_start = 0_usize;
    let mut idx = 0_usize;
    while idx < target {
        if bytes.get(idx) == Some(&b'\n') {
            line = line.saturating_add(1);
            line_start = idx + 1;
        }
        idx += 1;
    }
    let column =
        u32::try_from(target.saturating_sub(line_start).saturating_add(1)).unwrap_or(u32::MAX);
    Point { line, column }
}

/// Borrowed context for decoding encoded `CellWord` values.
struct DecodeContext<'a> {
    /// Optional per-file symbol arena.
    symbols: Option<&'a Symbols>,
    /// Optional frozen dictionary snapshot.
    lookup: Option<&'a FrozenDictionary>,
    /// Source bytes for span decoding and source-slice symbol reads.
    bytes: &'a [u8],
    /// File path table for multi-file project reads.
    files: &'a [&'a str],
    /// Display path for single-file reads.
    shown: &'a str,
    /// Declared unknown reasons.
    unknowns: &'a [UnknownName],
}

/// Decodes one `CellWord` of `kind` using `context`.
fn decode_word(kind: CellKind, word: CellWord, context: &DecodeContext<'_>) -> Cell {
    match CellsService.decode(kind, word) {
        Value::Node(node_id) => Cell::Node(u32::from(CellsService.node_position(node_id))),
        Value::Symbol(symbol) => decode_symbol(symbol, context),
        Value::Name(_) => Cell::Name(String::new()),
        Value::File(file_id) => {
            if file_id == NO_FILE {
                Cell::File(String::new())
            } else if context.files.is_empty() {
                Cell::File(context.shown.to_owned())
            } else {
                let idx = usize::try_from(u32::from(file_id)).unwrap_or(usize::MAX);
                Cell::File(
                    context
                        .files
                        .get(idx)
                        .copied()
                        .unwrap_or_default()
                        .to_owned(),
                )
            }
        }
        Value::Span(span_val) => {
            if span_val == NO_SPAN {
                Cell::Unlocated
            } else {
                Cell::Span(
                    offset_to_point(context.bytes, span_val.start),
                    offset_to_point(context.bytes, span_val.end),
                )
            }
        }
        Value::Number(number_val) => Cell::Number(number_val),
        Value::Flag(flag_val) => Cell::Flag(flag_val == Flag::Raised),
    }
}

/// Decodes a `Symbol` into `Cell::Name` or `Cell::Unknown`.
fn decode_symbol(symbol: Symbol, context: &DecodeContext<'_>) -> Cell {
    if symbol == NO_SYMBOL {
        return Cell::Name(String::new());
    }
    if let Some(term) = TermsService
        .declared_terms()
        .find(|each| each.symbol == symbol)
    {
        return Cell::Name(<&str>::from(term.text).to_owned());
    }
    for unknown in context.unknowns {
        if TermsService.unknown_symbol(unknown.reason) == symbol {
            return Cell::Unknown(<&str>::from(unknown.text).to_owned());
        }
    }
    if let Some(table) = context.lookup {
        let raw = <&[u8]>::from(table.text(TextId::from(u32::from(symbol))));
        Cell::Name(String::from_utf8_lossy(raw).into_owned())
    } else if let Some(table) = context.symbols {
        match SymbolTableService.text_of(table, ByteSlice::from(context.bytes), symbol) {
            SymbolText::Text(text) => Cell::Name(<&str>::from(text).to_owned()),
            SymbolText::NoBytes | SymbolText::NotUtf8 => Cell::Name(String::new()),
        }
    } else {
        Cell::Name(String::new())
    }
}

/// Decodes columns pushed to `ColumnSink` into sorted rows of `Cell`.
#[must_use = "decodes columnar cells into sorted rows"]
pub(crate) fn decode_columns(
    sink: &ColumnSink,
    kinds: &[CellKind],
    lookup: &FrozenDictionary,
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
                row.push(decode_word(*kind, *word, &context));
            }
        }
        rows.push(row);
    }
    rows.sort();
    rows
}

/// Decodes all collected rows for `relation` from a `Collect` manifest read.
#[must_use = "decodes collected manifest rows into sorted cells"]
pub(crate) fn decoded_collected(
    collected: &Collect,
    symbols: &Symbols,
    files: &[&str],
    shown: &str,
    relation: Relation,
) -> Vec<Vec<Cell>> {
    let context = DecodeContext {
        symbols: Some(symbols),
        lookup: None,
        bytes: b"",
        files,
        shown,
        unknowns: &[],
    };
    let kinds = CatalogService.kinds(relation);
    let mut rows = Vec::new();
    if let Some(raw_rows) = collected.rows.get(&relation) {
        for raw in raw_rows {
            let decoded: Vec<Cell> = kinds
                .iter()
                .zip(raw.iter())
                .map(|(kind, word)| decode_word(*kind, CellWord::from(*word), &context))
                .collect();
            rows.push(decoded);
        }
    }
    rows.sort();
    rows
}
