//! Shared typed expectation and cell-decoding helpers for Python conformance tests.
use super::tables_fake::{Cell, offset_to_point};
use super::wiring;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::MeasurementCount;
use ryo_language::NameText;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::types::ReaderRoles;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::{Element, FileColumns, FileSummary, Position, Symbol};
use ryo_python::settings::Settings;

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
    let total = usize::from(FileSummary::from(view.tree).elements);
    let own = usize::try_from(u32::from(FileSummary::from(view.tree).own_end))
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
            let kind_idx = usize::from(u16::from(Element::from((view.tree, pos)).kind));
            let kind_text = view
                .kinds
                .get(kind_idx)
                .map_or("", |name| <&str>::from(*name))
                .to_owned();
            let sym = view.words.get(raw).copied().unwrap_or(Symbol::NO_SYMBOL);
            let word_text = if sym == Symbol::NO_SYMBOL {
                String::new()
            } else {
                match wiring::table(QuietKit).text_of(
                    view.symbols,
                    ByteSlice::from(view.source),
                    sym,
                ) {
                    SymbolText::Text(text) => <&str>::from(text).to_owned(),
                    SymbolText::NoBytes | SymbolText::NotUtf8 => String::new(),
                }
            };
            let span = Element::from((view.tree, pos)).span;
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
            let parent = Element::from((view.tree, pos)).parent;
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
                Element::from((view.tree, pos)).ordinal,
            )));
            let field_idx = usize::from(u16::from(Element::from((view.tree, pos)).field));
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
pub(crate) fn provider<I>(
    kit: I,
) -> Result<LanguageConnection<impl NumberedServicePort, impl LinkedServicePort>, FixedNamesError>
where
    I: Instruments,
{
    configured_provider(kit, Settings::default())
}

/// Exercise a selected target through the production parser.
pub(crate) fn configured_provider<I>(
    kit: I,
    settings: Settings,
) -> Result<LanguageConnection<impl NumberedServicePort, impl LinkedServicePort>, FixedNamesError>
where
    I: Instruments,
{
    let project_kit = kit.clone();
    let dependencies = move || ProjectDependencies {
        files: ryo_language::author::concepts::files::factory::new(project_kit.clone()),
        context: ryo_language::author::concepts::project_context::factory::new(project_kit.clone()),
    };
    let dictionaries = ryo_provider_fixtures::dictionaries(kit.clone());
    let trees = ryo_provider_fixtures::trees(kit.clone());
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&trees).clone();
    let selected =
        ryo_language::factory::new(kit.clone(), dependencies, move |observer: I| TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_provider_fixtures::cells(observer.clone()),
            source: ReaderRoles {
                terms: ryo_provider_fixtures::terms(observer.clone()),
                selector: ryo_language::walk::factory::new(observer.clone()),
            },
            diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                observer.clone(),
                words.clone(),
                ryo_provider_fixtures::cells(observer.clone()),
            ),
            relations: settings,
        });
    ryo_python::factory::new(
        selected,
        dictionaries,
        ryo_provider_fixtures::cells(kit.clone()),
        ryo_provider_fixtures::catalog(kit.clone()),
        ryo_provider_fixtures::description(kit.clone()),
        &ryo_language::walk::concepts::registrar::factory::new(
            ryo_language::author::concepts::token_words::factory::new(
                wiring::table(kit.clone()),
                kit.clone(),
            ),
            trees,
            kit,
        ),
    )
}
ryo_replay::provider_fixture!(provider);

/// Silent `Instruments` kit shared by integration test binaries.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Expected answer for one typed relation fixture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Expected {
    /// Relation folder name.
    pub(crate) relation: &'static str,
    /// Independently declared rows and coverage.
    pub(crate) reading: Reading,
}

/// A complete relation observation on the source fixture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reading {
    /// Decoded cells using the fixture's independent node numbering.
    pub(crate) rows: Vec<Vec<Cell>>,
    /// Tree projections have no fact fill. Provider fills carry their original answer.
    pub(crate) answer: Option<FactAnswer>,
}
