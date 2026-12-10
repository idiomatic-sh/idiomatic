//! Unit tests for manifest value types (`ManifestText`, `ManifestInput`, `ManifestReader`, `Support`).

use super::types::{
    ManifestInput, ManifestReader, ManifestText, ProjectRequest, Support, SupportAnswer,
};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    GivenProjectInventory, ObservedEntries, ProjectSearchScope, Repository, RootPath,
};
use core::marker::PhantomData;
use ryo_relations::workspace_member::{WorkspaceMember, WorkspaceMemberRow};
use ryo_relations::{AbsenceCause, Rows};

fn noop_read(_: &ManifestInput<'_, ()>, _: &mut Symbols, _: &mut dyn Rows<WorkspaceMemberRow>) {}

#[test]
fn manifest_types_round_trip_and_format() {
    let text = ManifestText::from("[package]".to_owned());
    assert_eq!(text.as_ref(), "[package]", "ManifestText borrows str");
    assert_eq!(
        String::from(text),
        "[package]",
        "ManifestText converts to String"
    );

    let request = ProjectRequest {
        root: RootPath::from("/repo".to_owned()),
        repository: Repository::Given,
        search_scope: ProjectSearchScope::Undeclared,
        given_inventory: GivenProjectInventory::default(),
        observed_entries: ObservedEntries::default(),
        manifests: Vec::new(),
        files: Vec::new(),
        notes: Vec::new(),
        wanted: Vec::new(),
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

    let reader = ManifestReader::<WorkspaceMember> {
        read: noop_read,
        relation: PhantomData,
    };
    let reader_copy = reader;
    assert!(
        format!("{reader_copy:?}").contains("ManifestReader"),
        "ManifestReader implements Copy and Debug"
    );

    let reads = Support::reads(reader);
    assert!(
        matches!(reads.as_answer(), SupportAnswer::Reads(_)),
        "Support::reads stores Reads"
    );
    let absent = Support::<()>::absent(AbsenceCause::NoManifests);
    assert_eq!(
        absent.as_answer(),
        &SupportAnswer::NotInThisLanguage(AbsenceCause::NoManifests),
        "Support::absent stores AbsenceCause"
    );
}
