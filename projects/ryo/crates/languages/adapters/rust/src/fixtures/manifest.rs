//! Test the exact project rows and reports with a shifted file inventory.
#[cfg(test)]
use super::contract;
use super::contract::ManifestExpected;
#[cfg(test)]
use super::project;
#[cfg(test)]
use super::project::{Inventory, RepositoryCase, Wrote};
#[cfg(test)]
use crate::cases::{Case, Expect, Word};
#[cfg(test)]
use crate::domain::links::types::Linked;
#[cfg(test)]
use ryo_language::CatalogMembership;
#[cfg(test)]
use ryo_language::Relation;
#[cfg(test)]
use ryo_language::RelationsItem;
#[cfg(test)]
use ryo_language::RowsServicePort as Rows;
#[cfg(test)]
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
#[cfg(test)]
use ryo_language::connection::concepts::manifest_item::interface::ManifestItemServicePort as ManifestItem;
#[cfg(test)]
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
#[cfg(test)]
use ryo_language::connection::errors::ProjectError;

mod invalid_manifest;
mod packages;
mod patched;

/// Independent oracle for each supported project fixture.
pub(super) fn expected() -> Vec<ManifestExpected> {
    vec![
        invalid_manifest::expected(),
        packages::expected(),
        patched::expected(),
    ]
}

/// Exercise the same reader on a complete workspace and a refused manifest.
#[cfg(test)]
pub(crate) fn check<Item, W>(
    worker: &W,
    subject: &Item,
    relation: Relation,
    cases: &[Case<RepositoryCase, Wrote, ProjectError>],
) where
    W: ManifestServicePort,
    Item: ManifestItem<W, ProjectFileRows, Derived = Linked>,
    CatalogMembership: From<[Item::Relation; 0]>,
    ProjectFileRows: Rows<<Item::Relation as RelationsItem>::Row>,
{
    assert_eq!(Item::Relation::RELATION, relation);
    let mut complete = false;
    let mut refused = false;
    let mut emitted = false;
    let mut missing_child = false;
    let checks_links = matches!(
        relation,
        Relation::FilePackage | Relation::AnalyzedSource | Relation::SourceDependency
    );
    for case in cases {
        assert_eq!(case.word, Word::Succeeds);
        let Expect::Value(expected) = &case.expect else {
            panic!("a manifest reader must specify its rows and partial reports");
        };
        let input = (case.input)();
        let actual =
            project::read_inventory::<Item, W>(worker, input, Inventory::WithUnrelatedFile)
                .expect("resolve the repository");
        assert_eq!(actual.relation, expected.relation, "{:?}", case.name);
        assert_eq!(
            actual.reading.causes, expected.reading.causes,
            "{:?}",
            case.name
        );
        // The extra file belongs to the root package whenever its manifest was accepted.
        let extra = [
            contract::want_file("000.txt"),
            contract::want_file("Cargo.toml"),
        ];
        let mut rows = expected.reading.rows.to_vec();
        if expected.relation == Relation::FilePackage && !matches!(input, RepositoryCase::Broken) {
            rows.insert(0, &extra);
        }
        assert_eq!(actual.reading.rows, rows, "{:?}", case.name);
        if checks_links && matches!(input, RepositoryCase::Linked) {
            assert!(
                !expected.reading.rows.is_empty(),
                "the linked project must exercise the reader"
            );
            assert_eq!(actual.reading.causes.len(), 0);
        }
        missing_child |= matches!(input, RepositoryCase::MissingChild);
        emitted |= !actual.reading.rows.is_empty();
        complete |= matches!(input, RepositoryCase::Linked);
        refused |= matches!(input, RepositoryCase::Broken);
    }
    assert!(
        complete && refused && emitted,
        "both repositories and a positive witness are required"
    );
    assert!(
        !checks_links || missing_child,
        "link readers require a missing-child case"
    );
    ryo_replay::report::contract_subject(std::any::type_name_of_val(&check::<Item, W>), subject);
}
