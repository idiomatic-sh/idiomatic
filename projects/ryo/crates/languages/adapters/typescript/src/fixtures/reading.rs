//! Reading a source with the language's own walk, for the tests of the items of a relation.

use crate::fixtures::contract::{Reading, SampleText};
use ryo_language::{CatalogMembership, FillItem, SourcePath};

/// The path every source is read as, which a file cell of a row shows.
pub(crate) const SHOWN: &str = "item.ts";

/// What the item writes for `source`, read with the language's own walk.
///
/// # Panics
///
/// Panics when linking or reading the source fails.
#[must_use = "caller inspects the rows and columns returned for the sample"]
pub(crate) fn reading<Item>(source: &'static str) -> Reading
where
    Item: FillItem,
    CatalogMembership: From<[Item::Relation; 0]>,
{
    let language = match crate::fixtures::contracts::linked() {
        Ok(linked) => linked,
        Err(error) => panic!("typescript language links cleanly for fixture reading: {error}"),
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
