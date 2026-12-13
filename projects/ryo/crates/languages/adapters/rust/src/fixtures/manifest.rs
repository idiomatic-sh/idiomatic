//! Test the exact project rows and reports with a shifted file inventory.
use super::project::{Inventory, RepositoryCase, Wrote, read_inventory};
use crate::cases::{Case, Expect, Word};
use crate::domain::links::types::ProjectRows;
use ryo_language::{CatalogMembership, ManifestItem, ProjectError, Relation, RelationsItem};

/// Exercise the same reader on a complete workspace and a refused manifest.
pub(crate) fn check<Item>(
    subject: &Item,
    relation: Relation,
    cases: &[Case<RepositoryCase, Wrote, ProjectError>],
) where
    Item: ManifestItem<
            crate::fixtures::contract::QuietKit,
            Derived = ProjectRows<super::project::FixtureReaders>,
        >,
    CatalogMembership: From<[Item::Relation; 0]>,
    super::contract::Collect: ryo_language::Rows<<Item::Relation as RelationsItem>::Row>,
{
    assert_eq!(Item::Relation::relation(), relation);
    let mut complete = false;
    let mut refused = false;
    let mut emitted = false;
    for case in cases {
        assert_eq!(case.word, Word::Succeeds);
        let Expect::Value(expected) = &case.expect else {
            panic!("a manifest reader must specify its rows and partial reports");
        };
        let input = (case.input)();
        let actual = read_inventory::<Item>(input, Inventory::WithUnrelatedFile)
            .expect("resolve the repository");
        assert_eq!(&actual, expected, "{:?}", case.name);
        emitted |= !actual.reading.rows.is_empty();
        complete |= matches!(input, RepositoryCase::Linked);
        refused |= matches!(input, RepositoryCase::Broken);
    }
    assert!(
        complete && refused && emitted,
        "both repositories and a positive witness are required"
    );
    ryo_replay::report::contract_subject(std::any::type_name_of_val(&check::<Item>), subject);
}
