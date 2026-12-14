//! Reading a source with the language's own walk, for tests of relation items.

use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::fixtures::{FillProbe, FillSummary, all_columns};
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{CatalogMembership, Count, FactAnswer, Instruments, RelationsItem, SourcePath};

/// The path every source is read as, which a file cell of a row shows.
pub(crate) const SHOWN: &str = "item.md";

/// Reads `source` with the language's own walk for `Item`'s relation, returning the `FactAnswer`.
///
/// # Panics
///
/// Panics if walking `source` returns a `WalkError`.
#[must_use = "returns the fact fill answer produced by walking the sample source"]
pub(crate) fn reading<Item>(source: &'static str) -> FactAnswer
where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    new(QuietKit, QuietKit)
        .read_at::<Item>(SHOWN, source.as_bytes())
        .answer
}

/// Bind the production worker and independent storage for one sample.
pub(crate) fn new<I>(
    worker: I,
    storage: I,
) -> Reader<impl WalkProviderServicePort<Instruments = I>, I>
where
    I: Instruments,
{
    let language = crate::domain::language::factory::new(worker.clone());
    let view = crate::factory::build_view(worker.clone());
    Reader {
        walk: crate::factory::build_worker(worker, language, view),
        storage,
    }
}

/// One typed relation read with the caller's instruments.
pub(crate) struct Reader<W, I> {
    /// Production parser and relation readers.
    walk: W,
    /// Instruments for the file tree and dictionary.
    storage: I,
}

impl<W: WalkProviderServicePort<Instruments = I>, I: Instruments> Reader<W, I> {
    /// Keep the columns and dictionary alongside the production answer for a typed reference.
    pub(crate) fn read_at<Item>(self, shown: &str, source: &[u8]) -> FillSummary
    where
        Item: RelationsItem,
        CatalogMembership: From<[Item; 0]>,
    {
        let relation = Item::relation();
        let count = Count::from(Item::columns().len());
        match FillProbe::new(&self.walk, self.storage).fill(
            SourcePath::from(shown),
            SyntaxSource(source),
            relation,
            &all_columns(count),
        ) {
            Ok(summary) => summary,
            Err(error) => panic!("reading sample failed: {error:?}"),
        }
    }
}

/// Compare measured production rows with the complete typed relation fixture.
pub(crate) fn measured<Item>(name: &'static str, path: &'static str, source: &'static [u8]) -> usize
where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    use crate::domain::relations::collections::relations::fixtures::contract::{
        Source, check_with,
    };
    let point = ryo_replay::PointProbe::new(name);
    let reader = new(point.worker(), point.storage());
    check_with(
        Source::fixture(Item::relation(), path, source),
        Item::kinds(),
        |shown, bytes| {
            point
                .verify_once(|| reader.read_at::<Item>(shown, bytes))
                .expect("one service measurement on the worker")
        },
    )
}
