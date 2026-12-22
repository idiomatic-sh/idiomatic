//! Exercise the production walk and catalog dispatch for a Go relation.

use crate::domain::file_view::types::{GoFillScratch, WalkWords, WalkedTree};
use crate::domain::grammar::interface::GrammarServicePort;
use crate::domain::grammar::types::{ByteIndex, Concrete, GrammarForm, Index};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::{PieceOrderingServicePort, PiecesServicePort};
use crate::domain::pieces::types::{AstPieces, PieceOrder, Placed};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tree_shapes::interface::TreeShapesServicePort;
use crate::domain::{declarations, expressions, statements, tree_shapes};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use crate::inbound::use_cases::walk::fixtures::{FillSummary, Reader};
use crate::lib_test::observe::Cell;
use crate::lib_test::wiring;
use ryo_language::CatalogMembership;
use ryo_language::Dictionary;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NodeId;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RelationsItem;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort as WalkScratch;

/// Build the production reader with separately measured worker and storage.
pub(crate) fn new<I>(
    worker: I,
    storage: I,
) -> Reader<impl WalkProviderServicePort<Instruments = I>, impl Dictionaries, impl FileTrees>
where
    I: Instruments,
{
    with_worker(contracts::walk_with(worker), storage)
}

/// Bind a selected worker to the same storage used by production-path checks.
pub(crate) fn with_worker<W>(
    worker: W,
    storage: impl Instruments,
) -> Reader<W, impl Dictionaries, impl FileTrees>
where
    W: WalkProviderServicePort,
{
    Reader::new(
        ryo_provider_fixtures::dictionaries(storage.clone()),
        worker,
        ryo_provider_fixtures::trees(storage),
    )
}

/// Decode a completed answer in the same traversal order as the typed reference.
pub(crate) fn reading<R>(summary: &FillSummary, path: &str, source: &str) -> Vec<Vec<Cell>>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
{
    let rows = crate::lib_test::observe::decode_columns(
        &summary.sink.columns,
        R::KINDS,
        &summary.lookup,
        source.as_bytes(),
        path,
        summary.unknowns,
    );
    crate::lib_test::observe::remap_nodes(rows, &summary.positions)
}

/// Bind the parser and the same projections as the provider worker.
pub(crate) fn parser_with(
    source: impl Trees + Send + Sync + 'static,
) -> impl SyntaxReadServicePort<QuietKit, Scratch: WalkScratch> {
    let grammar = crate::domain::grammar::factory::new(QuietKit);
    let (shapes, order) = tree_shapes(
        QuietKit,
        grammar.clone(),
        crate::domain::pieces::factory::new,
    );
    crate::outbound::syntax::adapters::tree_sitter_go::factory::new(
        QuietKit,
        crate::domain::buffers::factory::new(QuietKit, PointName::from("go.parser.reset")),
        source,
        grammar,
        shapes,
        order,
        crate::domain::roles::factory::new(
            QuietKit,
            crate::domain::siblings::factory::new(QuietKit),
        ),
    )
}

/// The file tree the adapter reads `bytes` into.
pub(crate) fn tree_of(bytes: &[u8]) -> impl TreeRead {
    crate::outbound::syntax::fixtures::contract::tree_of(
        &parser_with(wiring::source(QuietKit)),
        bytes,
    )
}

/// Attach the original bytes and a stable file identity.
pub(crate) fn walked<'a>(table: &'a FileColumns, source: &'a [u8]) -> WalkedTree<'a> {
    WalkedTree {
        lexical: None,
        table,
        source: ByteSlice::from(source),
        file: FileId::from(7_u32),
    }
}
/// Locate an occurrence without relying on the offsets of whitespace and punctuation.
pub(crate) fn position(tree: &WalkedTree<'_>, kind: Kind, ordinal: usize) -> Position {
    let Some(&pos) = tree.table[syntax_types::kind_bits(kind)].get(ordinal) else {
        panic!("missing {kind:?} in fixture")
    };
    pos
}

/// Use the real dictionary and scratch space for a row projection.
pub(crate) fn words<'a>(
    dictionary: &'a mut Dictionary,
    scratch: &'a mut GoFillScratch,
) -> WalkWords<'a> {
    WalkWords::from((dictionary, scratch))
}

/// Seed the projection dictionary so expected symbols are independent of lookup order.
pub(crate) fn seeded<const N: usize>(names: [&str; N]) -> (Dictionary, [Symbol; N]) {
    let mut dictionary = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let symbols = names.map(|name| {
        Symbol::from(u32::from(Dictionaries::intern(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &mut dictionary,
            TextBytes::from(name.as_bytes()),
        )))
    });
    (dictionary, symbols)
}

/// Share the worker's grammar and piece writer across all syntax projections.
pub(crate) fn tree_shapes<I, G, P>(
    instruments: I,
    grammar: G,
    writer: impl FnOnce(I, G) -> P,
) -> (
    impl TreeShapesServicePort + Send + Sync,
    impl PieceOrderingServicePort + Send + Sync,
)
where
    I: Instruments,
    G: GrammarServicePort + Clone + Send + Sync,
    P: PiecesServicePort + Clone + Send + Sync,
{
    let pieces = writer(instruments.clone(), grammar.clone());
    let declarations =
        declarations::factory::new(instruments.clone(), grammar.clone(), pieces.clone());
    let expressions = expressions::factory::new(
        instruments.clone(),
        grammar.clone(),
        pieces.clone(),
        declarations.clone(),
    );
    let statements = statements::factory::new(instruments.clone(), grammar.clone(), pieces.clone());
    let shapes = tree_shapes::factory::new(
        instruments,
        grammar,
        pieces.clone(),
        declarations,
        expressions,
        statements,
    );
    (shapes, pieces)
}

/// Independent packed identifier used by row oracles.
pub(crate) fn node_cell(tree: &WalkedTree<'_>, position: Position) -> NodeId {
    ((u64::from(u32::from(tree.file)) << 32) | u64::from(u32::from(position))).into()
}

// The nodes of `go/ast` a service of the domain finds over the library's tree of a source, for the cases of the services that build them.

/// The kinds of the nodes of `go/ast` that `build` finds over the library's tree of `source`, in the order it finds them: what one
/// service of the domain finds, and nothing of the others.
///
/// # Panics
///
/// When the source cannot be read, which never happens for a Go file.
#[cfg(test)]
pub(crate) fn found_by(
    source: &'static str,
    build: impl FnOnce(&Concrete<'_>, &mut AstPieces),
) -> String {
    let parsed = crate::outbound::syntax::fixtures::library::concreted(source);
    assert!(
        parsed.is_some(),
        "the source could not be read by tree-sitter-go"
    );
    let Some(tree) = parsed else {
        return String::new();
    };
    let mut pieces = AstPieces::default();
    build(&tree, &mut pieces);
    pieces
        .nodes
        .iter()
        .map(|placed| <&str>::from(syntax_types::kind_name(Kind::Node(placed.kind))))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Locate the last matching construct in preorder in a small Go contract fixture.
pub(crate) fn construct(source: &'static str, form: GrammarForm) -> (Concrete<'static>, Index) {
    let Some(tree) = crate::outbound::syntax::fixtures::library::concreted(source) else {
        panic!("cannot parse {source}")
    };
    let Some(at) = tree
        .nodes
        .iter()
        .rposition(|node| node.form == form)
        .and_then(|index| u32::try_from(index).ok())
    else {
        panic!("missing {form:?} in {source}")
    };
    (tree, Index(at))
}

/// Independent node kinds and byte spans in discovery order.
pub(crate) fn placed(nodes: &[(Node, u32, u32)]) -> AstPieces {
    AstPieces {
        nodes: nodes
            .iter()
            .enumerate()
            .map(|(order, &(kind, start, end))| Placed {
                kind,
                start: ByteIndex(start),
                end: ByteIndex(end),
                order: PieceOrder(u32::try_from(order).unwrap_or(u32::MAX)),
            })
            .collect(),
        ..AstPieces::default()
    }
}
