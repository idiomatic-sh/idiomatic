//! Shared typed expectation and cell-decoding helpers for Python conformance tests.

use ryo_language::{
    ByteSlice, LanguageConnection, NameText, SymbolTable as _, SymbolTableService, SymbolText,
    Symbols,
};
use ryo_python::settings::Settings;

include!("../../src/fixtures/reading.rs");

define_expected_rows! {
    BraceFormatFieldExpectedRow("brace_format_field") { id: Node, ordinal: Number, context: Symbol, parent_ordinal: Number, selector_kind: Symbol, selector_index: Number, index_overflow: Flag, selector_name: Symbol, file: File, span: Span }
    BraceFormatParseExpectedRow("brace_format_parse") { id: Node, representation: Symbol, outcome: Symbol, error_category: Symbol, automatic_count: Number, indexed_count: Number, keyword_count: Number, nested_field_count: Number, file: File, span: Span }
    FormatFieldExpectedRow("format_field") { id: Node, ordinal: Number, argument_kind: Symbol, mapping_key: Symbol, conversion: Symbol, width_mode: Symbol, precision_mode: Symbol, file: File, span: Span }
    FormatParseExpectedRow("format_parse") { id: Node, dialect: Symbol, representation: Symbol, outcome: Symbol, error_category: Symbol, error_character: Symbol, error_index: Number, positional_consumption: Number, mapping_present: Flag, dynamic_width: Flag, dynamic_precision: Flag, file: File, span: Span }
    FormatSpecificationExpectedRow("format_specification") { id: Node, ordinal: Number, parent_ordinal: Number, origin: Node, source_kind: Symbol, value: Symbol, outcome: Symbol, invalid_type: Symbol, selector: Symbol, conversion: Symbol, file: File, span: Span }
    IndentRegionExpectedRow("indent_region") { id: Node, parent: Node, indentation: Symbol, start_byte: Number, end_byte: Number, file: File, span: Span }
    LiteralExpressionParseExpectedRow("literal_expression_parse") { id: Node, dialect: Symbol, outcome: Symbol, file: File, span: Span }
    RawFormatFieldExpectedRow("raw_format_field") { id: Node, segment: Node, segment_ordinal: Number, ordinal: Number, segment_field_ordinal: Number, argument_kind: Symbol, mapping_key: Symbol, conversion: Symbol, width_mode: Symbol, precision_mode: Symbol, file: File, span: Span, flags: Symbol }
    RawFormatSegmentExpectedRow("raw_format_segment") { id: Node, segment: Node, segment_ordinal: Number, dialect: Symbol, outcome: Symbol, error_category: Symbol, error_character: Symbol, error_index: Number, positional_consumption: Number, mapping_present: Flag, dynamic_width: Flag, dynamic_precision: Flag, file: File, span: Span }
    SemanticChildExpectedRow("semantic_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SemanticSyntaxExpectedRow("semantic_syntax") { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
    SourceLocationExpectedRow("source_location") { id: Node, file: File, span: Span, start_line: Number, end_line: Number, start_byte: Number, end_byte: Number, start_column: Number, end_column: Number }
    SyntaxChildExpectedRow("syntax_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SyntaxTreeExpectedRow("syntax_tree") { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
    TokenLinkExpectedRow("token_link") { source: Node, target: Node, link_kind: Symbol, file: File, span: Span }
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
    view: &TreeView<'_, impl Instruments>,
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

/// Build the provider with the same instrumentation for files and dictionaries.
pub(crate) fn provider<I>(kit: I) -> Result<LanguageConnection<I>, ryo_language::FixedNamesError>
where
    I: Instruments,
{
    configured_provider(kit, Settings::default())
}

/// Exercise a selected target through the production parser.
pub(crate) fn configured_provider<I>(
    kit: I,
    settings: Settings,
) -> Result<LanguageConnection<I>, ryo_language::FixedNamesError>
where
    I: Instruments,
{
    let files = ryo_language::author::concepts::files::factory::new(kit.clone());
    let dictionaries = ryo_language::DictionaryFactory::new(kit.clone());
    ryo_python::factory::new(
        kit,
        files,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(SymbolTableService),
        settings,
    )
}

ryo_replay::provider_fixture!(provider);

/// Silent `Instruments` kit shared by integration test binaries.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: ryo_language::PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[ryo_language::MeasurementCount]) {}

    fn outcome(&self, _point: ryo_language::PointName, _outcome: ryo_language::OutcomeName) {}
}
