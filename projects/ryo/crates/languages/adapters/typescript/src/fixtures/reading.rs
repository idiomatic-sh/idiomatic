// The unit and integration suites use the same typed oracle, dictionary and tree numbering.
use ryo_language::ByteSpan;
use ryo_language::CellKind;
use ryo_language::CellWord;
use ryo_language::{Instruments, MeasurementCount, OutcomeName, PointName};

use ryo_language::CellsServicePort as _;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Flag;
use ryo_language::Integer;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::Symbol;

use ryo_language::TermsServicePort as _;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::UnknownName;
use ryo_language::Value;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;

use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;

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

/// Symbol text expectation used by `tests/fixtures/relations/*/expected.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Text {
    /// Literal symbol text.
    Written(&'static str),
    /// Declared unknown reason name.
    Unknown(&'static str),
}

impl Text {
    /// Converts into a `Cell`.
    #[must_use = "converts expected text into a Cell"]
    pub(crate) fn cell(self) -> Cell {
        match self {
            Self::Written(text) => Cell::Name(text.to_owned()),
            Self::Unknown(reason) => Cell::Unknown(reason.to_owned()),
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
    Position(place)
}

/// Symbol text constructor for fixture `expected.rs` files.
#[must_use = "constructs an expected symbol text"]
pub(crate) const fn name(text: &'static str) -> Text {
    Text::Written(text)
}

/// Unknown reason constructor for fixture `expected.rs` files.
#[must_use = "constructs an expected unknown reason"]
pub(crate) const fn unknown(reason: &'static str) -> Text {
    Text::Unknown(reason)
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

impl From<(&'static str, Vec<Vec<Cell>>)> for Expected {
    fn from((relation, rows): (&'static str, Vec<Vec<Cell>>)) -> Self {
        Self { relation, rows }
    }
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
    Expected::from((Row::FOLDER, out))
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
    BindingReadExpectedRow("binding_read") {
        reference: Node, name: Symbol, scope: Node, phase: Node, context: Symbol, state: Symbol,
        since_major: Number, since_minor: Number, file: File, span: Span
    }
    BindingUseExpectedRow("binding_use") {
        reference: Node, binding: Node, scope: Node, phase: Node, context: Symbol, certainty: Symbol,
        file: File, span: Span
    }
    CallArgumentExpectedRow("call_argument") { call: Node, position: Number, expression: Node, passes: Symbol, file: File, span: Span }
    CommentExpectedRow("comment") { id: Node, text: Symbol, file: File, span: Span, doc: Flag }
    CompilerFeatureExpectedRow("compiler_feature") { file: File, feature: Symbol, enabled: Flag }
    DecoratesExpectedRow("decorates") { occurrence: Node, declaration: Node, ordinal: Number, target: Symbol, arguments: Symbol, file: File, span: Span }
    DefinesExpectedRow("defines") { id: Node, kind: Symbol, refinement: Symbol, name: Symbol, owner: Node, file: File, span: Span }
    DirectiveExpectedRow("directive") { file: File, span: Span, kind: Symbol, text: Symbol }
    ExpressionShapeExpectedRow("expression_shape") { id: Node, shape: Node, file: File, span: Span }
    FlowBlockExpectedRow("flow_block") { block: Number, reachable: Flag, live: Flag, implicit_return: Flag, file: File }
    FlowEdgeExpectedRow("flow_edge") { source: Number, target: Number, edge_kind: Symbol, ordinal: Number, file: File }
    FlowMemberExpectedRow("flow_member") { node: Node, block: Number, file: File }
    FlowStepExpectedRow("flow_step") { block: Number, ordinal: Number, step_kind: Symbol, node: Node, file: File }
    FunctionExpectedRow("function") { id: Node, name: Symbol, file: File, span: Span }
    InheritsExpectedRow("inherits") { occurrence: Node, declaration: Node, target: Symbol, file: File, span: Span }
    NumericLiteralExpectedRow("numeric_literal") { id: Node, kind: Symbol, value: Symbol, exact_digits: Flag, file: File, span: Span }
    ParameterExpectedRow("parameter") { id: Node, kind: Symbol, refinement: Symbol, name: Symbol, ordinal: Number, owner: Node, file: File, span: Span }
    PatternChildExpectedRow("pattern_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    PatternParseExpectedRow("pattern_parse") { carrier: Node, flags: Symbol, outcome: Symbol, error: Symbol, file: File, span: Span }
    PatternSyntaxExpectedRow("pattern_syntax") { id: Node, carrier: Node, kind: Symbol, text: Symbol, value: Number, file: File, span: Span }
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
pub(crate) struct DecodeContext<'a> {
    /// Optional per-file symbol arena.
    pub(crate) symbols: Option<&'a Symbols>,
    /// Optional frozen dictionary snapshot.
    pub(crate) lookup: Option<&'a Dictionary>,
    /// Source bytes for span decoding and source-slice symbol reads.
    pub(crate) bytes: &'a [u8],
    /// File path table for multi-file project reads.
    pub(crate) files: &'a [&'a str],
    /// Display path for single-file reads.
    pub(crate) shown: &'a str,
    /// Declared unknown reasons.
    pub(crate) unknowns: &'a [UnknownName],
}

/// Decodes one `CellWord` of `kind` using `context`.
pub(crate) fn decode_word(kind: CellKind, word: CellWord, context: &DecodeContext<'_>) -> Cell {
    match ryo_provider_fixtures::cells(OracleKit).decode(kind, word) {
        Value::Node(node_id) => Cell::Node(u32::from(
            ryo_provider_fixtures::cells(OracleKit).node_position(node_id),
        )),
        Value::Symbol(symbol) => decode_symbol(symbol, context),
        Value::Name(_) => Cell::Name(String::new()),
        Value::File(file_id) => {
            if file_id == FileId::NO_FILE {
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
            if span_val == ByteSpan::NO_SPAN {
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
    if symbol == Symbol::NO_SYMBOL {
        return Cell::Name(String::new());
    }
    if let Some(term) = ryo_provider_fixtures::terms(OracleKit)
        .declared_terms()
        .find(|each| each.symbol == symbol)
    {
        return Cell::Name(<&str>::from(term.text).to_owned());
    }
    for unknown in context.unknowns {
        if ryo_provider_fixtures::terms(OracleKit).unknown_symbol(unknown.reason) == symbol {
            return Cell::Unknown(<&str>::from(unknown.text).to_owned());
        }
    }
    if let Some(table) = context.lookup {
        let raw = <&[u8]>::from(TextBytes::from(&table[TextId::from(u32::from(symbol))]));
        Cell::Name(String::from_utf8_lossy(raw).into_owned())
    } else if let Some(table) = context.symbols {
        match ryo_language::author::concepts::symbol_table::factory::new(
            ryo_provider_fixtures::terms(OracleKit),
            OracleKit,
        )
        .text_of(table, ByteSlice::from(context.bytes), symbol)
        {
            SymbolText::Text(text) => Cell::Name(<&str>::from(text).to_owned()),
            SymbolText::NoBytes | SymbolText::NotUtf8 => Cell::Name(String::new()),
        }
    } else {
        Cell::Name(String::new())
    }
}

/// Decodes columns pushed to `ColumnSink` into sorted rows of `Cell`.
#[must_use = "decodes columnar cells into sorted rows"]
pub(crate) fn reading(
    columns: &[impl AsRef<[CellWord]>],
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
    let row_count = columns.first().map_or(0, |column| column.as_ref().len());
    let mut rows = Vec::with_capacity(row_count);
    for row_idx in 0..row_count {
        let mut row = Vec::with_capacity(kinds.len());
        for (col_idx, kind) in kinds.iter().enumerate() {
            if let Some(word) = columns
                .get(col_idx)
                .and_then(|col| col.as_ref().get(row_idx))
            {
                row.push(decode_word(*kind, *word, &context));
            }
        }
        rows.push(row);
    }
    rows.sort();
    rows
}

/// Maps every `FileColumns` position to its DFS pre-order index (matching `expected.rs` node numbering).
pub(crate) fn dfs_order_map(tree: &FileColumns) -> Vec<u32> {
    let total = usize::from(FileSummary::from(tree).elements);
    let mut map = vec![0_u32; total];
    let mut next = 0_u32;
    let mut visited = vec![false; total];
    let mut stack: Vec<Position> = Vec::new();
    if total > 0 {
        stack.push(Position::from(0_u32));
    }
    while let Some(pos) = stack.pop() {
        let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
        if idx >= total || visited.get(idx).copied().unwrap_or(true) {
            continue;
        }
        if let Some(slot) = visited.get_mut(idx) {
            *slot = true;
        }
        if let Some(slot) = map.get_mut(idx) {
            *slot = next;
        }
        next = next.saturating_add(1);
        for &child in Element::from((tree, pos)).children.iter().rev() {
            stack.push(child);
        }
    }
    for raw in 0..total {
        if visited.get(raw).copied().unwrap_or(true) {
            continue;
        }
        let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
        let parent = Element::from((tree, pos)).parent;
        let parent_idx = usize::try_from(u32::from(parent)).unwrap_or(usize::MAX);
        if parent == pos || visited.get(parent_idx).copied().unwrap_or(false) {
            stack.push(pos);
            while let Some(cur) = stack.pop() {
                let idx = usize::try_from(u32::from(cur)).unwrap_or(usize::MAX);
                if idx >= total || visited.get(idx).copied().unwrap_or(true) {
                    continue;
                }
                if let Some(slot) = visited.get_mut(idx) {
                    *slot = true;
                }
                if let Some(slot) = map.get_mut(idx) {
                    *slot = next;
                }
                next = next.saturating_add(1);
                for &child in Element::from((tree, cur)).children.iter().rev() {
                    stack.push(child);
                }
            }
        }
    }
    map
}

/// Remaps `Cell::Node(pos)` cells in `rows` through `dfs_map` and sorts the resulting rows.
pub(crate) fn remap_nodes(rows: Vec<Vec<Cell>>, dfs_map: &[u32]) -> Vec<Vec<Cell>> {
    let mut out: Vec<Vec<Cell>> = rows
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|cell| match cell {
                    Cell::Node(pos) => {
                        if pos >= 0xC000_0000_u32 {
                            let base = u32::try_from(dfs_map.len()).unwrap_or(u32::MAX);
                            Cell::Node(base.saturating_add(pos - 0xC000_0000_u32))
                        } else if pos & 0x8000_0000 != 0 {
                            Cell::Node(pos)
                        } else {
                            let idx = usize::try_from(pos).unwrap_or(usize::MAX);
                            let mapped = dfs_map.get(idx).copied().unwrap_or(pos);
                            Cell::Node(mapped)
                        }
                    }
                    Cell::Unlocated
                    | Cell::Name(_)
                    | Cell::Unknown(_)
                    | Cell::File(_)
                    | Cell::Span(_, _)
                    | Cell::Number(_)
                    | Cell::Flag(_) => cell,
                })
                .collect()
        })
        .collect();
    out.sort();
    out
}

/// The oracle decodes independently of measured worker instrumentation.
#[derive(Clone, Copy, Debug)]
struct OracleKit;

impl Instruments for OracleKit {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}
