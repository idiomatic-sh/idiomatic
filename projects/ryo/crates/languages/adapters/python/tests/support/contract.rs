//! Shared typed expectation and cell-decoding helpers for Python conformance tests.
use ryo_language::Instruments;

use ryo_language::ProjectInputsServicePort as _;
use ryo_language::{
    ByteSlice, LanguageConnection, NameText, SymbolTable as _, SymbolTableService, SymbolText,
    Symbols,
};
use ryo_python::settings::Settings;

include!("../../src/fixtures/reading.rs");

/// Borrowed context for projecting the four native tree relations from `FileColumns`.
pub(crate) struct TreeView<'a> {
    /// Finished file tree.
    pub(crate) tree: &'a FileColumns,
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

/// Native tree relation kind for direct projection from `FileColumns`.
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
pub(crate) fn project_tree_relation(relation: TreeRelation, view: &TreeView<'_>) -> Vec<Vec<Cell>> {
    let total = usize::from(ryo_language::FileSummary::from(view.tree).elements);
    let own = usize::try_from(u32::from(
        ryo_language::FileSummary::from(view.tree).own_end,
    ))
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
            let kind_idx = usize::from(u16::from(
                ryo_language::Element::from((view.tree, pos)).kind,
            ));
            let kind_text = view
                .kinds
                .get(kind_idx)
                .map_or("", |name| <&str>::from(*name))
                .to_owned();
            let sym = view.words.get(raw).copied().unwrap_or(Symbol::NO_SYMBOL);
            let word_text = if sym == Symbol::NO_SYMBOL {
                String::new()
            } else {
                match SymbolTableService.text_of(view.symbols, ByteSlice::from(view.source), sym) {
                    SymbolText::Text(text) => <&str>::from(text).to_owned(),
                    SymbolText::NoBytes | SymbolText::NotUtf8 => String::new(),
                }
            };
            let span = ryo_language::Element::from((view.tree, pos)).span;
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
            let parent = ryo_language::Element::from((view.tree, pos)).parent;
            if parent == pos {
                continue;
            }
            let parent_raw = usize::try_from(u32::from(parent)).unwrap_or(usize::MAX);
            if parent_raw >= limit {
                continue;
            }
            let parent_id = view.dfs_map.get(parent_raw).copied().unwrap_or_default();
            let child_id = view.dfs_map.get(raw).copied().unwrap_or_default();
            let ordinal = Integer::from(i64::from(u32::from(
                ryo_language::Element::from((view.tree, pos)).ordinal,
            )));
            let field_idx = usize::from(u16::from(
                ryo_language::Element::from((view.tree, pos)).field,
            ));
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
pub(crate) fn provider<I>(kit: I) -> Result<LanguageConnection, ryo_language::FixedNamesError>
where
    I: Instruments,
{
    configured_provider(kit, Settings::default())
}

/// Exercise a selected target through the production parser.
pub(crate) fn configured_provider<I>(
    kit: I,
    settings: Settings,
) -> Result<LanguageConnection, ryo_language::FixedNamesError>
where
    I: Instruments,
{
    let dictionaries = ryo_language::testing::dictionaries::factory::new(kit.clone());
    let trees = ryo_language::testing::trees::factory::new(kit.clone());
    let words = dictionaries.clone();
    let lookup = ryo_language::FileTrees::lookup(&trees).clone();
    let project = kit.clone();
    let dependencies = ryo_language::factory::new(ryo_language::WalkSelection {
        instruments: kit.clone(),
        project: move || ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(project.clone()).files(),
            context: ryo_language::factory::new(project.clone()).context(),
        },
        worker: move |observer| ryo_language::TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: CellsService,
            source: (),
            diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
            relations: settings,
        },
    })
    .registration();
    ryo_python::factory::new(
        kit.clone(),
        dependencies,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(SymbolTableService, trees),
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
