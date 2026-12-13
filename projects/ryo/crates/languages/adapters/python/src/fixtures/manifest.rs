//! Compare a single requested manifest relation with the independently authored project examples.
use super::projects::{Reading, Show, WITH_A_BROKEN_MANIFEST, read_requested};
use crate::cases::{Case, Expect, Word};
use crate::domain::links::types::Linked;
use ryo_language::{CatalogMembership, ManifestItem, Relation, RelationsItem};

type Repository = &'static [(&'static str, &'static str)];

/// Require exact rows, ordered partial reports and a positive witness for this concrete item.
pub(crate) fn check<Item>(
    subject: &Item,
    relation: Relation,
    cases: &[Case<Repository, Reading, ()>],
) where
    Item: ManifestItem<crate::fixtures::contract::QuietKit, Derived = Linked>,
    CatalogMembership: From<[Item::Relation; 0]>,
    <Item::Relation as RelationsItem>::Row: Show,
{
    assert_eq!(Item::Relation::relation(), relation);
    if matches!(
        relation,
        Relation::FilePackage
            | Relation::PackageDependency
            | Relation::WorkspaceMember
            | Relation::ManifestDiagnostic
    ) {
        assert!(
            cases
                .iter()
                .any(|case| (case.input)() == WITH_A_BROKEN_MANIFEST),
            "exercise a refused manifest"
        );
    }
    if matches!(
        relation,
        Relation::FilePackage | Relation::PackageDependency | Relation::WorkspaceMember
    ) {
        let omitted = read_requested::<Item>(super::projects::WORKSPACE, &[]);
        assert_eq!(omitted.rows.len(), 0);
        assert_eq!(
            omitted.causes,
            &["Manifest projection was not requested during project resolution"]
        );
    }
    let mut emitted = false;
    for case in cases {
        assert_eq!(case.word, Word::Succeeds);
        let Expect::Value(expected) = &case.expect else {
            panic!("a manifest reader must specify its rows and partial reports");
        };
        let actual = read_requested::<Item>((case.input)(), &[relation]);
        assert_eq!(&actual, expected, "{:?}", case.name);
        emitted |= !actual.rows.is_empty();
    }
    assert!(emitted, "the contract must exercise a nonempty result");
    ryo_replay::report::contract_subject(std::any::type_name_of_val(&check::<Item>), subject);
}
