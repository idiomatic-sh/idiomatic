//! Reading a source with the language's own walk, for tests of relation items.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TomlScratch;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::fixtures;
use crate::inbound::use_cases::walk::fixtures::{FillProbe, FillSummary};
use ryo_language::CatalogMembership;
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::RelationsItem;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::FactAnswer;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;

/// The path every source is read as, which a file cell of a row shows.
pub(crate) const SHOWN: &str = "item.toml";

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
    Reader {
        walk: crate::fixtures::contracts::worker(worker, storage.clone()),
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
        let relation = Item::RELATION;
        let count = Count::from(Item::TYPED_COLUMNS.len());
        match FillProbe::new(
            &self.walk,
            (self.storage).clone(),
            FileTrees::empty(&ryo_provider_fixtures::trees(self.storage)),
        )
        .fill(
            SourcePath::from(shown),
            ByteSlice::from(source),
            relation,
            fixtures::all_columns(count),
        ) {
            Ok(summary) => summary,
            Err(error) => panic!("reading sample failed: {error:?}"),
        }
    }
}

/// Bind the file view returned by the factory to one test file.
pub(crate) fn file_reader<'worker, 'f, I, V>(
    worker: &'worker V,
    scratch: &'f mut TomlScratch,
) -> V::Reader<'worker, 'f>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
{
    V::Reader::from((worker, scratch))
}
