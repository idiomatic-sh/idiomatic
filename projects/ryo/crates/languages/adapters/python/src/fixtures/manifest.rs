//! Compare a single requested manifest relation with the independently authored project examples.
use super::project as projects;
use super::project::{Reading, Show, Sink, WITH_A_BROKEN_MANIFEST};
use crate::cases::{Case, Expect, Word};
use crate::domain::links::types::Linked;
use crate::fixtures::contract::QuietKit;
use ryo_language::CatalogMembership;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort;
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
use ryo_language::connection::concepts::manifest_item::interface::Manifest;
use ryo_language::connection::concepts::manifest_item::interface::ManifestItemServicePort as ManifestItem;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;

type Repository = &'static [(&'static str, &'static str)];

/// Require exact rows, ordered partial reports and a positive witness for this concrete item.
pub(crate) fn check<Item, W>(
    worker: &W,
    subject: &Item,
    relation: Relation,
    cases: &[Case<Repository, Reading, ()>],
) where
    Item: ManifestItem<
            W,
            Sink<<<Item as Manifest>::Relation as RelationsItem>::Row>,
            Derived = Linked,
        >,
    CatalogMembership: From<[Item::Relation; 0]>,
    W: ManifestServicePort,
    ProjectFileRows: RowsServicePort<<Item::Relation as RelationsItem>::Row>,
    <Item::Relation as RelationsItem>::Row: Show,
{
    assert_eq!(Item::Relation::RELATION, relation);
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
    let mut emitted = false;
    for case in cases {
        assert_eq!(case.word, Word::Succeeds);
        let Expect::Value(expected) = &case.expect else {
            panic!("a manifest reader must specify its rows and partial reports");
        };
        let actual = projects::read_requested::<Item, W>(worker, (case.input)(), &[relation]);
        assert_eq!(&actual, expected, "{:?}", case.name);
        emitted |= !actual.rows.is_empty();
    }
    assert!(emitted, "the contract must exercise a nonempty result");
    ryo_replay::report::contract_subject(std::any::type_name_of_val(&check::<Item, W>), subject);
}

/// Worker shared across all rows of one fixture.
pub(crate) fn worker() -> impl ManifestServicePort<Kit = QuietKit> {
    ryo_language::connection::concepts::manifest::factory::new(
        QuietKit,
        super::contracts::table(QuietKit),
    )
}
