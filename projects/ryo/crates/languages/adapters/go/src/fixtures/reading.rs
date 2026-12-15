//! Exercise the production walk and catalog dispatch for a Go relation.

use crate::domain::file_view::types::WalkedTree;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::walk_with;
use crate::inbound::use_cases::walk::fixtures::{FillSummary, Reader};
use ryo_language::walk::interface::{SyntaxOutboundPort, WalkProviderServicePort};
use ryo_language::{ByteSlice, FileColumns, FileId, Position};
use ryo_language::{CatalogMembership, RelationsItem};

/// Build the production reader with separately measured worker and storage.
pub(crate) fn new<I>(
    worker: I,
    storage: I,
) -> Reader<
    impl WalkProviderServicePort<Instruments = I>,
    impl ryo_language::Dictionaries,
    impl ryo_language::FileTrees,
>
where
    I: ryo_language::Instruments,
{
    Reader::new(
        ryo_language::testing::dictionaries::factory::new(storage.clone()),
        walk_with(worker),
        ryo_language::testing::trees::factory::new(storage),
    )
}

/// Decode a completed answer in the same traversal order as the typed reference.
pub(crate) fn reading<R>(
    summary: &FillSummary,
    path: &str,
    source: &str,
) -> Vec<Vec<super::decode::Cell>>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
{
    let rows = super::decode::decode_columns(
        &summary.sink.columns,
        R::kinds(),
        &summary.lookup,
        source.as_bytes(),
        path,
        summary.unknowns,
    );
    super::decode::remap_nodes(rows, &summary.positions)
}

/// Bind the parser and the same projections as the provider worker.
pub(crate) fn parser_with(
    source: impl ryo_language::Trees + Send + Sync + 'static,
) -> impl SyntaxOutboundPort<QuietKit, Scratch: ryo_language::WalkScratch> {
    let grammar = crate::domain::grammar::factory::new(QuietKit);
    let (shapes, order) = crate::factory::tree_shapes(
        QuietKit,
        grammar.clone(),
        crate::domain::pieces::factory::new,
    );
    crate::outbound::syntax::adapters::tree_sitter_go::factory::new(
        QuietKit, source, grammar, shapes, order,
    )
}

/// The file tree the adapter reads `bytes` into.
pub(crate) fn tree_of(bytes: &[u8]) -> impl ryo_language::TreeRead {
    crate::outbound::syntax::fixtures::contract::tree_of(
        &parser_with(ryo_language::LosslessTreesService),
        bytes,
    )
}

/// Attach the original bytes and a stable file identity.
pub(crate) fn walked<'a>(table: &'a FileColumns, source: &'a [u8]) -> WalkedTree<'a> {
    WalkedTree {
        table,
        source: ByteSlice::from(source),
        file: FileId::from(7_u32),
    }
}
/// Locate an occurrence without relying on the offsets of whitespace and punctuation.
pub(crate) fn position(tree: &WalkedTree<'_>, kind: Kind, ordinal: usize) -> Position {
    let Some(&pos) = tree.table[kind_bits(kind)].get(ordinal) else {
        panic!("missing {kind:?} in fixture")
    };
    pos
}

/// Use the real dictionary and scratch space for a row projection.
pub(crate) fn words<'a>(
    dictionary: &'a mut ryo_language::Dictionary,
    scratch: &'a mut crate::domain::file_view::types::GoFillScratch,
) -> crate::domain::file_view::types::WalkWords<'a> {
    use crate::domain::file_view::interface::FileViewServicePort as _;
    use ryo_language::Cells as _;
    crate::domain::file_view::factory::new(QuietKit, |file, at| {
        ryo_language::CellsService.node_id(file, at)
    })
    .words(dictionary, scratch)
}

/// Seed the projection dictionary so expected symbols are independent of lookup order.
pub(crate) fn seeded<const N: usize>(
    names: [&str; N],
) -> (ryo_language::Dictionary, [ryo_language::Symbol; N]) {
    let mut dictionary = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &ryo_language::FrozenDictionary::default(),
    );
    let symbols = names.map(|name| {
        ryo_language::Symbol::from(u32::from(ryo_language::Dictionaries::intern(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &mut dictionary,
            ryo_language::TextBytes::from(name.as_bytes()),
        )))
    });
    (dictionary, symbols)
}
