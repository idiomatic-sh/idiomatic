//! Unit assertions for items read through the Rust walk.

use crate::fixtures::contract::decode_columns;
use crate::fixtures::reading::{SHOWN, reading};
use ryo_language::{CatalogMembership, FactAnswer, FillExtent, RelationsItem};

/// A reference file with independent typed rows, or a short boundary example.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Source {
    /// Name of the fixture directory and its Rust source.
    Fixture(&'static str, &'static str),
    /// A local case whose row count the caller checks.
    Sample(&'static str),
}

/// Verify complete coverage and compare each decoded cell to the pinned reference.
pub(crate) fn check<Item>(input: Source) -> usize
where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    let (path, source) = match input {
        Source::Fixture(folder, source) => (format!("{folder}/input.rs"), source),
        Source::Sample(source) => (SHOWN.to_owned(), source),
    };
    let result = reading::<Item>(&path, source);
    assert_eq!(result.answer, FactAnswer::Answered(FillExtent::Asked));
    assert_eq!(usize::from(result.columns), Item::columns().len());
    if let Source::Fixture(folder, _) = input {
        let mut expected = crate::fixtures::stated_relations()
            .into_iter()
            .find(|reference| reference.relation == folder)
            .unwrap_or_else(|| panic!("missing reference rows for {folder}"));
        expected.rows.sort();
        let rows = decode_columns(
            &result.sink,
            Item::kinds(),
            &result.lookup,
            source.as_bytes(),
            &path,
            &[],
        );
        assert_eq!(rows, expected.rows, "{folder}");
    }
    usize::from(result.rows)
}
