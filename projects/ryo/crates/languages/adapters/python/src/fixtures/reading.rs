//! Reading a source with the language's own walk, for the tests of the items of a relation: the
//! dimension checks for the relation served by the production worker.

use crate::fixtures::contract::{Reading, SampleText};
use ryo_language::{CatalogMembership, RelationsItem, SourcePath};

/// The path every source is read as, which a file cell of a row shows.
pub(crate) const SHOWN: &str = "item.py";

/// What the item writes for `source`, read with the language's own walk.
///
/// # Panics
///
/// Panics when linking or reading the source fails.
#[must_use = "caller inspects the dimensions of the returned table"]
pub(crate) fn reading<Item>(source: &'static str) -> Reading
where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    let language = match crate::fixtures::contracts::linked() {
        Ok(linked) => linked,
        Err(error) => panic!("python language links cleanly for fixture reading: {error}"),
    };
    match crate::fixtures::contract::reading::<Item>(
        &language,
        SourcePath::from(SHOWN),
        SampleText(source),
    ) {
        Ok(read) => read,
        Err(error) => panic!("the source is read: {error}"),
    }
}
