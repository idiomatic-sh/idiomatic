//! Shared typed expectation and cell-decoding helpers for Python conformance tests.

use super::table_fill::ColumnSink;
use ryo_language::RegisteredWalk as _;
use ryo_language::{
    ByteSlice, CellKind, CellWord, Cells as _, CellsService, FileTree, Flag, FrozenDictionary,
    Integer, Lookup as _, NO_FILE, NO_SPAN, NO_SYMBOL, NameText, Offset, Position, Symbol,
    SymbolTable as _, SymbolTableService, SymbolText, Symbols, Terms as _, TermsService, TextId,
    TreeRead as _, UnknownName, Value,
};

/// One-based line and column coordinate matching build-139 `expected.rs` spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Point {
    /// One-based line number.
    pub(crate) line: u32,
    /// One-based column number.
    pub(crate) column: u32,
}

/// Decoded cell value for exact fixture comparisons.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Cell {
    /// Absent source location.
    Unlocated,
    /// Pre-order DFS node position (or synthetic diagnostic node ID).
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
    ryo_language::position_from_le_bytes(place.to_le_bytes())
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
    /// Sorted expected rows in decoded `Cell` form.
    pub(crate) rows: Vec<Vec<Cell>>,
}

/// Trait converting one typed expected row into a `Vec<Cell>`.
pub(crate) trait ExpectedRow {
    /// Relation folder name.
    const FOLDER: &'static str;

    /// Converts this expected row into cells.
    fn cells(&self) -> Vec<Cell>;
}

/// Converts a slice of expected rows into a sorted `Expected` value.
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
    AnnotationEvaluationExpectedRow("annotation_evaluation") { id: Node, root: Node, evaluation: Symbol, mode: Symbol, file: File }
    AssignsExpectedRow("assigns") { occurrence: Node, binding: Node, value: Node, owner: Node, file: File, span: Span }
    BindingEventExpectedRow("binding_event") { occurrence: Node, name: Symbol, scope: Node, phase: Node, kind: Symbol, ordinal: Number, file: File, span: Span, lexical: Node }
    BindingReadExpectedRow("binding_read") { reference: Node, name: Symbol, scope: Node, phase: Node, context: Symbol, state: Symbol, since_major: Number, since_minor: Number, file: File, span: Span }
    BindingResolutionExpectedRow("binding_resolution") { reference: Node, event: Node, kind: Symbol, scope: Node, lexical: Node, depth: Number, ordinal: Number, context: Symbol, file: File, span: Span }
    BindingShadowExpectedRow("binding_shadow") { binding: Node, previous: Node, scope: Node, previous_scope: Node, phase: Node, relationship: Symbol, file: File }
    BindingUseExpectedRow("binding_use") { reference: Node, binding: Node, scope: Node, phase: Node, context: Symbol, certainty: Symbol, file: File, span: Span }
    BraceFormatFieldExpectedRow("brace_format_field") { id: Node, ordinal: Number, context: Symbol, parent_ordinal: Number, selector_kind: Symbol, selector_index: Number, index_overflow: Flag, selector_name: Symbol, file: File, span: Span }
    BraceFormatParseExpectedRow("brace_format_parse") { id: Node, representation: Symbol, outcome: Symbol, error_category: Symbol, automatic_count: Number, indexed_count: Number, keyword_count: Number, nested_field_count: Number, file: File, span: Span }
    BytesLiteralExpectedRow("bytes_literal") { occurrence: Node, owner: Node, hex_value: Symbol, file: File, span: Span }
    CallArgumentExpectedRow("call_argument") { call: Node, position: Number, expression: Node, passes: Symbol, file: File, span: Span }
    CommentExpectedRow("comment") { id: Node, text: Symbol, file: File, span: Span, doc: Flag }
    CompilerFeatureExpectedRow("compiler_feature") { file: File, feature: Symbol, enabled: Flag }
    ConstantKeyExpectedRow("constant_key") { id: Node, key: Node, file: File, span: Span }
    DecoratesExpectedRow("decorates") { occurrence: Node, declaration: Node, ordinal: Number, target: Symbol, arguments: Symbol, file: File, span: Span }
    DefinesExpectedRow("defines") { id: Node, kind: Symbol, refinement: Symbol, name: Symbol, owner: Node, file: File, span: Span }
    EmbeddedExpressionExpectedRow("embedded_expression") { root: Node, host: Node, context: Symbol, mapping: Symbol, file: File, span: Span }
    ExpressionShapeExpectedRow("expression_shape") { id: Node, shape: Node, file: File, span: Span }
    ExpressionTypeExpectedRow("expression_type") { id: Node, resolution: Symbol, type_: Symbol, file: File, span: Span }
    FormatFieldExpectedRow("format_field") { id: Node, ordinal: Number, argument_kind: Symbol, mapping_key: Symbol, conversion: Symbol, width_mode: Symbol, precision_mode: Symbol, file: File, span: Span }
    FormatParseExpectedRow("format_parse") { id: Node, dialect: Symbol, representation: Symbol, outcome: Symbol, error_category: Symbol, error_character: Symbol, error_index: Number, positional_consumption: Number, mapping_present: Flag, dynamic_width: Flag, dynamic_precision: Flag, file: File, span: Span }
    FormatSpecificationExpectedRow("format_specification") { id: Node, ordinal: Number, parent_ordinal: Number, origin: Node, source_kind: Symbol, value: Symbol, outcome: Symbol, invalid_type: Symbol, selector: Symbol, conversion: Symbol, file: File, span: Span }
    FunctionExpectedRow("function") { id: Node, name: Symbol, file: File, span: Span }
    FunctionTerminalExpectedRow("function_terminal") { id: Node, outcome: Symbol, file: File, span: Span }
    IdentifierExpectedRow("identifier") { id: Node, name: Symbol, file: File, span: Span }
    ImplicitSymbolExpectedRow("implicit_symbol") { name: Symbol, kind: Symbol, scope: Node, since_major: Number, since_minor: Number, file: File }
    IndentRegionExpectedRow("indent_region") { id: Node, parent: Node, indentation: Symbol, start_byte: Number, end_byte: Number, file: File, span: Span }
    InheritsExpectedRow("inherits") { occurrence: Node, declaration: Node, target: Symbol, file: File, span: Span }
    InterpolatedStringLiteralExpectedRow("interpolated_string_literal") { id: Node, owner: Node, value: Symbol, file: File, span: Span }
    LanguageTargetExpectedRow("language_target") { file: File, major: Number, minor: Number }
    LiteralExpressionParseExpectedRow("literal_expression_parse") { id: Node, dialect: Symbol, outcome: Symbol, file: File, span: Span }
    LiteralPropertiesExpectedRow("literal_properties") { id: Node, kind: Symbol, zero: Flag, empty: Flag, boolean: Flag, file: File, span: Span }
    LookupScopeExpectedRow("lookup_scope") { reference: Node, name: Symbol, scope: Node, depth: Number, context: Symbol, file: File, span: Span }
    NumericLiteralExpectedRow("numeric_literal") { id: Node, kind: Symbol, value: Symbol, exact_digits: Flag, file: File, span: Span }
    ParameterExpectedRow("parameter") { id: Node, kind: Symbol, refinement: Symbol, name: Symbol, ordinal: Number, owner: Node, file: File, span: Span }
    QualifiedNameExpectedRow("qualified_name") { id: Node, path: Symbol, provenance: Symbol, since_major: Number, since_minor: Number, file: File, span: Span }
    RawFormatFieldExpectedRow("raw_format_field") { id: Node, segment: Node, segment_ordinal: Number, ordinal: Number, segment_field_ordinal: Number, argument_kind: Symbol, mapping_key: Symbol, conversion: Symbol, width_mode: Symbol, precision_mode: Symbol, file: File, span: Span, flags: Symbol }
    RawFormatSegmentExpectedRow("raw_format_segment") { id: Node, segment: Node, segment_ordinal: Number, dialect: Symbol, outcome: Symbol, error_category: Symbol, error_character: Symbol, error_index: Number, positional_consumption: Number, mapping_present: Flag, dynamic_width: Flag, dynamic_precision: Flag, file: File, span: Span }
    ReferenceExpectedRow("reference") { occurrence: Node, owner: Node, target: Symbol, file: File, span: Span }
    ResolvesExpectedRow("resolves") { occurrence: Node, owner: Node, name: Symbol, definition: Node, file: File, span: Span }
    ScopeExpectedRow("scope") { parent: Node, child: Node, file: File, span: Span }
    SemanticChildExpectedRow("semantic_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SemanticSyntaxExpectedRow("semantic_syntax") { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
    SourceLocationExpectedRow("source_location") { id: Node, file: File, span: Span, start_line: Number, end_line: Number, start_byte: Number, end_byte: Number, start_column: Number, end_column: Number }
    StandardLibraryImportExpectedRow("standard_library_import") { occurrence: Node, target: Symbol, file: File }
    StaticCallExpectedRow("static_call") { occurrence: Node, owner: Node, target: Symbol, file: File, span: Span }
    StaticImportExpectedRow("static_import") { occurrence: Node, owner: Node, binding: Symbol, target: Symbol, file: File, span: Span }
    StringLiteralExpectedRow("string_literal") { occurrence: Node, owner: Node, value: Symbol, file: File, span: Span, import: Flag }
    SyntaxChildExpectedRow("syntax_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SyntaxErrorExpectedRow("syntax_error") { id: Node, message: Symbol, phase: Symbol, impact: Symbol, code: Symbol, file: File, span: Span }
    SyntaxTreeExpectedRow("syntax_tree") { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
    TokenLinkExpectedRow("token_link") { source: Node, target: Node, link_kind: Symbol, file: File, span: Span }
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

/// Decodes a `Symbol` from `lookup` into `Cell::Name` or `Cell::Unknown`.
fn decode_symbol(symbol: Symbol, lookup: &FrozenDictionary, unknowns: &[UnknownName]) -> Cell {
    if symbol == NO_SYMBOL {
        return Cell::Name(String::new());
    }
    if let Some(term) = TermsService
        .declared_terms()
        .find(|each| each.symbol == symbol)
    {
        return Cell::Name(<&str>::from(term.text).to_owned());
    }
    for unknown_item in unknowns {
        if TermsService.unknown_symbol(unknown_item.reason) == symbol {
            return Cell::Unknown(<&str>::from(unknown_item.text).to_owned());
        }
    }
    let raw = <&[u8]>::from(lookup.text(TextId::from(u32::from(symbol))));
    Cell::Name(String::from_utf8_lossy(raw).into_owned())
}

/// Decodes one `CellWord` of `kind`.
fn decode_word(
    kind: CellKind,
    word: CellWord,
    lookup: &FrozenDictionary,
    bytes: &[u8],
    shown: &str,
    unknowns: &[UnknownName],
) -> Cell {
    match CellsService.decode(kind, word) {
        Value::Node(node_id) => Cell::Node(u32::from(CellsService.node_position(node_id))),
        Value::Symbol(symbol) => decode_symbol(symbol, lookup, unknowns),
        Value::Name(_) => Cell::Name(String::new()),
        Value::File(file_id) => {
            if file_id == NO_FILE {
                Cell::File(String::new())
            } else {
                Cell::File(shown.to_owned())
            }
        }
        Value::Span(span_val) => {
            if span_val == NO_SPAN {
                Cell::Unlocated
            } else {
                Cell::Span(
                    offset_to_point(bytes, span_val.start),
                    offset_to_point(bytes, span_val.end),
                )
            }
        }
        Value::Number(number_val) => Cell::Number(number_val),
        Value::Flag(flag_val) => Cell::Flag(flag_val == Flag::Raised),
    }
}

/// Decodes all rows written into `sink` using `kinds` and `lookup`.
#[must_use = "returns decoded rows from the column sink"]
pub(crate) fn decode_columns(
    sink: &ColumnSink,
    kinds: &[CellKind],
    lookup: &FrozenDictionary,
    bytes: &[u8],
    shown: &str,
    unknowns: &[UnknownName],
) -> Vec<Vec<Cell>> {
    let row_count = sink.columns.first().map_or(0_usize, Vec::len);
    let mut rows = Vec::with_capacity(row_count);
    for row_idx in 0..row_count {
        let mut row = Vec::with_capacity(kinds.len());
        for (col_idx, &kind) in kinds.iter().enumerate() {
            let word = sink
                .columns
                .get(col_idx)
                .and_then(|col| col.get(row_idx))
                .copied()
                .unwrap_or_else(|| CellWord::from(0_u64));
            row.push(decode_word(kind, word, lookup, bytes, shown, unknowns));
        }
        rows.push(row);
    }
    rows
}

/// Maps every `FileTree` position to its DFS pre-order index (matching build-139 `expected.rs` numbering).
#[must_use = "returns DFS pre-order node id mapping"]
pub(crate) fn dfs_order_map(tree: &FileTree<impl ryo_language::Instruments>) -> Vec<u32> {
    let total = usize::from(tree.element_count());
    let own = usize::try_from(u32::from(tree.own_end()))
        .unwrap_or(total)
        .min(total);
    let mut map = vec![0_u32; total];
    let mut next = 0_u32;
    let mut visited = vec![false; total];
    let mut stack: Vec<Position> = Vec::new();
    // Walk own tree first in DFS pre-order, then embedded segments in DFS pre-order.
    if own > 0 {
        stack.push(Position::from(0_u32));
    }
    while let Some(pos) = stack.pop() {
        let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
        if idx >= own || visited.get(idx).copied().unwrap_or(true) {
            continue;
        }
        if let Some(slot) = visited.get_mut(idx) {
            *slot = true;
        }
        if let Some(slot) = map.get_mut(idx) {
            *slot = next;
        }
        next = next.saturating_add(1);
        for &child in tree.children_of(pos).iter().rev() {
            let child_idx = usize::try_from(u32::from(child)).unwrap_or(usize::MAX);
            if child_idx < own {
                stack.push(child);
            }
        }
    }
    for raw in 0..total {
        if visited.get(raw).copied().unwrap_or(true) {
            continue;
        }
        let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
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
            for &child in tree.children_of(cur).iter().rev() {
                stack.push(child);
            }
        }
    }
    map
}

/// Remaps `Cell::Node(pos)` cells in `rows` through `dfs_map`.
#[must_use = "returns rows with DFS-remapped node positions"]
pub(crate) fn remap_nodes(rows: Vec<Vec<Cell>>, dfs_map: &[u32]) -> Vec<Vec<Cell>> {
    rows.into_iter()
        .map(|row| {
            row.into_iter()
                .map(|cell| match cell {
                    Cell::Node(pos) => {
                        if pos & 0x8000_0000 != 0 {
                            Cell::Node(pos)
                        } else {
                            let idx = usize::try_from(pos).unwrap_or(usize::MAX);
                            assert!(
                                idx < dfs_map.len(),
                                "unmapped node position {pos} (tree has {} elements)",
                                dfs_map.len()
                            );
                            Cell::Node(dfs_map.get(idx).copied().unwrap_or(pos))
                        }
                    }
                    other @ (Cell::Unlocated
                    | Cell::Name(_)
                    | Cell::Unknown(_)
                    | Cell::File(_)
                    | Cell::Span(..)
                    | Cell::Number(_)
                    | Cell::Flag(_)) => other,
                })
                .collect()
        })
        .collect()
}

/// Borrowed context for projecting the four native tree relations from `FileTree`.
pub(crate) struct TreeView<'a, I> {
    /// Finished file tree.
    pub(crate) tree: &'a FileTree<I>,
    /// Numbered token words slice.
    pub(crate) words: &'a [Symbol],
    /// Symbol arena holding numbered token spellings.
    pub(crate) symbols: &'a Symbols,
    /// Grammar kind names.
    pub(crate) kinds: &'a [NameText<'static>],
    /// Grammar field names.
    pub(crate) fields: &'a [NameText<'static>],
    /// Raw source bytes.
    pub(crate) source: &'a [u8],
    /// Display path for `file` column.
    pub(crate) shown: &'a str,
    /// Pre-order DFS remap table.
    pub(crate) dfs_map: &'a [u32],
}

/// Native tree relation kind for direct projection from `FileTree`.
#[derive(Clone, Copy)]
pub(crate) enum TreeRelation {
    /// Own syntax tree nodes/tokens.
    SyntaxTree,
    /// Own syntax parent-child edges.
    SyntaxChild,
    /// Full semantic tree (including embedded segments).
    SemanticSyntax,
    /// Full semantic parent-child edges.
    SemanticChild,
}

/// Projects one of the four native tree relations into decoded `Cell` rows.
#[must_use = "projects tree relation rows"]
pub(crate) fn project_tree_relation(
    relation: TreeRelation,
    view: &TreeView<'_, impl ryo_language::Instruments>,
) -> Vec<Vec<Cell>> {
    let total = usize::from(view.tree.element_count());
    let own = usize::try_from(u32::from(view.tree.own_end()))
        .unwrap_or(total)
        .min(total);
    let (limit, is_tree) = match relation {
        TreeRelation::SyntaxTree => (own, true),
        TreeRelation::SyntaxChild => (own, false),
        TreeRelation::SemanticSyntax => (total, true),
        TreeRelation::SemanticChild => (total, false),
    };
    let mut rows = Vec::new();
    if is_tree {
        for raw in 0..limit {
            let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
            let kind_idx = usize::from(u16::from(view.tree.kind_of(pos)));
            let kind_text = view
                .kinds
                .get(kind_idx)
                .map_or("", |name| <&str>::from(*name))
                .to_owned();
            let sym = view.words.get(raw).copied().unwrap_or(NO_SYMBOL);
            let word_text = if sym == NO_SYMBOL {
                String::new()
            } else {
                match SymbolTableService.text_of(view.symbols, ByteSlice::from(view.source), sym) {
                    SymbolText::Text(text) => <&str>::from(text).to_owned(),
                    SymbolText::NoBytes | SymbolText::NotUtf8 => String::new(),
                }
            };
            let span = view.tree.span_of(pos);
            let id = view.dfs_map.get(raw).copied().unwrap_or_default();
            rows.push(vec![
                Cell::Node(id),
                Cell::Name(kind_text),
                Cell::Name(word_text),
                Cell::File(view.shown.to_owned()),
                Cell::Span(
                    offset_to_point(view.source, span.start),
                    offset_to_point(view.source, span.end),
                ),
            ]);
        }
    } else {
        for raw in 0..limit {
            let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
            let parent = view.tree.parent_of(pos);
            if parent == pos {
                continue;
            }
            let parent_raw = usize::try_from(u32::from(parent)).unwrap_or(usize::MAX);
            if parent_raw >= limit {
                continue;
            }
            let parent_id = view.dfs_map.get(parent_raw).copied().unwrap_or_default();
            let child_id = view.dfs_map.get(raw).copied().unwrap_or_default();
            let ordinal = Integer::from(i64::from(u32::from(view.tree.ordinal_of(pos))));
            let field_idx = usize::from(u16::from(view.tree.field_of(pos)));
            let field_text = view
                .fields
                .get(field_idx)
                .map_or("none", |name| <&str>::from(*name))
                .to_owned();
            rows.push(vec![
                Cell::Node(parent_id),
                Cell::Node(child_id),
                Cell::Number(ordinal),
                Cell::Name(field_text),
                Cell::File(view.shown.to_owned()),
            ]);
        }
    }
    rows
}

ryo_replay::provider_fixture!(ryo_python::linked);

/// Silent `Instruments` kit shared by integration test binaries.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl ryo_language::Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: ryo_language::PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[ryo_language::MeasurementCount]) {}

    fn outcome(&self, _point: ryo_language::PointName, _outcome: ryo_language::OutcomeName) {}
}

/// Preserve the typed walk and project supplied to the registration entry point.
struct ConnectionRegistrar;

impl<I: ryo_language::Instruments> ryo_language::LanguageRegistration<I> for ConnectionRegistrar {
    type Registered = ryo_language::LanguageConnection<I>;

    fn register<W, P, D>(
        &mut self,
        name: ryo_language::LanguageName,
        build: ryo_language::LanguageBuild,
        walk: ryo_language::NumberedWalk<W, I, D>,
        project: P,
    ) -> Self::Registered
    where
        W: ryo_language::walk::interface::WalkUseCase<Instruments = I>,
        D: ryo_language::Dictionaries<Instruments = I>,
        P: ryo_language::ProjectEngine + 'static,
    {
        walk.into_connection(name, build, project)
    }
}

impl<I: ryo_language::Instruments> FixtureLanguage<I> {
    /// Run the registered pair with the selected recorder on both language and tree construction.
    pub(super) fn registered(kit: I) -> Result<Self, ryo_language::FixedNamesError> {
        Self::with(kit, |instruments| {
            ryo_python::register(
                instruments.clone(),
                ryo_language::DictionaryFactory::new(instruments),
                &mut ConnectionRegistrar,
            )
        })
    }
}
