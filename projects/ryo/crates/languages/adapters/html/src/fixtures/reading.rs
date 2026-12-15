//! Reading a source with the language's own walk, for tests of relation items.

use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::fixtures::{FillProbe, FillSummary, all_columns};
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{CatalogMembership, Count, FactAnswer, Instruments, RelationsItem, SourcePath};

/// The path every source is read as, which a file cell of a row shows.
pub(crate) const SHOWN: &str = "item.html";

/// Reads `source` with the language's own walk for `Item`'s relation, returning the `FactAnswer`.
#[must_use = "returns the FactAnswer produced by filling this relation item"]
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
    Reader {
        walk: crate::factory::build_worker(
            worker.clone(),
            ryo_language::testing::dictionaries::factory::new(worker),
            ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                storage.clone(),
            ))
            .clone(),
            language,
        ),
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
        let count = Count::from(Item::TYPED_COLUMNS.len());
        match FillProbe::new(
            &self.walk,
            (self.storage).clone(),
            ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
                self.storage,
            )),
        )
        .fill(
            SourcePath::from(shown),
            ryo_language::ByteSlice::from(source),
            relation,
            all_columns(count),
        ) {
            Ok(summary) => summary,
            Err(error) => panic!("reading sample failed: {error:?}"),
        }
    }
}

/// Bind the file view returned by the factory to one test file.
pub(crate) fn file_reader<'worker, 'f, I, V>(
    worker: &'worker V,
    scratch: &'f mut crate::domain::file_view::types::HtmlScratch,
) -> V::Reader<'worker, 'f>
where
    I: Instruments,
    V: crate::domain::file_view::interface::FileViewServicePort<I>,
{
    V::Reader::from((worker, scratch))
}
