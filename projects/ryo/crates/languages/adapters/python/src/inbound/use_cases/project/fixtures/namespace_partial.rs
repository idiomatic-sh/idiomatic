//! A group of the contract's cases.
//!
//! The case `positive_namespace_facts_retain_actual_reader_partial_for_unobserved_roots`.

use super::support::ReaderOutcome;
use crate::domain::project_namespace::constants::UNKNOWN_CONTEXT;
use crate::domain::project_namespace::interface::ProjectNamespaceServicePort as _;
use crate::domain::project_namespace::types::{
    EntryKind, EntryPresence, EntryShape, ImportedRoot, MembershipState,
};
use crate::fixtures::projects::notes_of;
use ryo_language::{GivenProjectInventory, ManifestItem as _, ObservedEntries, ProjectSearchScope};

/// Evaluates one namespace partial-observation combination and appends verdicts to `seen`.
fn run_namespace_case(
    module: bool,
    directory: bool,
    incomplete: bool,
    expected: &[EntryKind],
    seen: &mut Vec<String>,
) {
    let roots = [ImportedRoot {
        file: ryo_language::FileId::from(0),
        root: "acme".into(),
        path: "acme".into(),
    }];
    let search = [
        ryo_language::FilePath::from(String::from("src")),
        ryo_language::FilePath::from(String::from("lib")),
    ];
    let namespace_memberships =
        crate::domain::project_namespace::factory::new(crate::fixtures::contract::QuietKit)
            .memberships(Some(&search), &roots, vec![], |candidate, shape| {
                let file = shape == EntryShape::File;
                if candidate.as_ref().starts_with("lib/") && incomplete {
                    None
                } else {
                    Some(EntryPresence::from(match candidate.as_ref() {
                        "src/acme.py" => module && file,
                        "src/acme" => directory && !file,
                        _ => false,
                    }))
                }
            });
    let derived = crate::domain::links::types::Linked {
        namespace_memberships,
        ..Default::default()
    };
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = ryo_language::RootPath::from(String::new());
    let files = [ryo_language::FilePath::from(String::from("source.py"))];
    let owned_notes = [notes_of("source.py", "import acme\n")];
    let notes = [owned_notes[0].as_slice()];
    let wanted = [ryo_language::Relation::ProjectNamespaceMembership];
    let request = ryo_language::ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        repository: ryo_language::Repository::Given,
        root: &root,
        files: &files,
        manifests: &[],
        notes: &notes,
        wanted: &wanted,
    };
    seen.push(format!(
        "{:?}",
        derived
            .namespace_memberships
            .rows
            .iter()
            .map(|row| row.kind)
            .collect::<Vec<_>>()
            == expected
    ));
    let positives = derived
        .namespace_memberships
        .rows
        .iter()
        .filter(|row| row.kind != EntryKind::Unknown)
        .collect::<Vec<_>>();
    seen.push(format!("{:?}", !positives.is_empty()));
    seen.push(format!(
        "{:?}",
        positives
            .iter()
            .all(|row| row.state == MembershipState::Present)
    ));
    let mut output = ReaderOutcome::default();
    let mut symbols = ryo_language::Symbols::default();
    let input = ryo_language::ManifestInput {
        request: &request,
        derived: &derived,
    };
    (crate::domain::manifests::collections::manifests::project_namespace_membership::item::ProjectNamespaceMembershipItem::READER.read)(&crate::fixtures::contract::QuietKit, &input, &mut symbols, ryo_language::ManifestSink::from(&mut output));
    seen.push(format!("{:?}", output.rows == expected.len()));
    seen.push(format!(
        "{:?}",
        output.partial
            == if incomplete {
                vec![UNKNOWN_CONTEXT.to_owned()]
            } else {
                vec![]
            }
    ));
}

pub(crate) fn positive_namespace_facts_retain_actual_reader_partial_for_unobserved_roots() -> String
{
    let mut seen: Vec<String> = Vec::new();
    for (module, directory, incomplete, expected) in [
        (
            false,
            true,
            true,
            &[EntryKind::Namespace, EntryKind::Unknown][..],
        ),
        (
            true,
            false,
            true,
            &[EntryKind::Module, EntryKind::Unknown][..],
        ),
        (
            true,
            true,
            false,
            &[EntryKind::Module, EntryKind::Namespace][..],
        ),
    ] {
        run_namespace_case(module, directory, incomplete, expected, &mut seen);
    }
    seen.join("|")
}
