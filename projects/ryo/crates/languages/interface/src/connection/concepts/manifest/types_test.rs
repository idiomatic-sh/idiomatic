//! Unit tests for manifest value types (`ManifestText`, `ManifestInput`, `ManifestReader`, `Support`).
use super::types::{
    ManifestInput, ManifestReader, ManifestText, ProjectRequest, Support, SupportAnswer,
};
use crate::author::types::{
    GivenProjectInventory, ObservedEntries, ProjectSearchScope, Repository, RootPath,
};
use core::marker::PhantomData;
use instrumentation::Off;
use ryo_relations::catalog::schema::WorkspaceMember;
use ryo_relations::terms::types::AbsenceCause;

#[test]
fn manifest_types_round_trip_and_format() {
    let text = ManifestText::from("[package]".to_owned());
    assert_eq!(text.as_ref(), "[package]", "ManifestText borrows str");
    assert_eq!(
        String::from(text),
        "[package]",
        "ManifestText converts to String"
    );

    let root = RootPath::from("/repo".to_owned());
    let search_scope = ProjectSearchScope::Undeclared;
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let request = ProjectRequest {
        root: &root,
        repository: Repository::Given,
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[],
    };
    let derived = ();
    let input = ManifestInput {
        request: &request,
        derived: &derived,
    };
    let copied = input;
    assert!(
        format!("{copied:?}").contains("ManifestInput"),
        "ManifestInput implements Debug"
    );

    let reader = ManifestReader::<WorkspaceMember, (), Off> {
        read: |_, _, _, _| {},
        relation: PhantomData,
    };
    let reader_copy = reader;
    assert!(
        format!("{reader_copy:?}").contains("ManifestReader"),
        "ManifestReader implements Copy and Debug"
    );

    let reads = Support::reads(reader);
    assert!(
        matches!(<&SupportAnswer<_>>::from(&reads), SupportAnswer::Reads(_)),
        "Support::reads stores Reads"
    );
    let absent = Support::<()>::Support::from(AbsenceCause::NoManifests);
    assert_eq!(
        <&SupportAnswer<_>>::from(&absent),
        &SupportAnswer::NotInThisLanguage(AbsenceCause::NoManifests),
        "Support::absent stores AbsenceCause"
    );
}
