//! A group of the contract's cases.
//!
//! The case `positive_namespace_facts_retain_actual_reader_partial_for_unobserved_roots`.
use super::support::ReaderOutcome;
use crate::domain::links::types::Linked;
use crate::domain::manifests::collections::manifests::project_namespace_membership::item::ProjectNamespaceMembershipItem;
use crate::domain::project_namespace::constants::UNKNOWN_CONTEXT;
use crate::domain::project_namespace::interface::ProjectNamespaceServicePort as _;
use crate::domain::project_namespace::types::{
    EntryKind, EntryPresence, EntryShape, ImportedRoot, MembershipState,
};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::projects;
use ryo_language::{
    FileId, FilePath, GivenProjectInventory, ManifestInput, ManifestItem as _, ManifestSink,
    ObservedEntries, ProjectRequest, ProjectSearchScope, Relation, Repository, RootPath, Symbols,
};

/// Evaluates one namespace partial-observation combination and appends verdicts to `seen`.
fn run_namespace_case(
    module: bool,
    directory: bool,
    incomplete: bool,
    expected: &[EntryKind],
    seen: &mut Vec<String>,
) {
    let roots = [ImportedRoot {
        file: FileId::from(0),
        root: "acme".into(),
        path: "acme".into(),
    }];
    let search = [
        FilePath::from(String::from("src")),
        FilePath::from(String::from("lib")),
    ];
    let namespace_memberships = crate::domain::project_namespace::factory::new(QuietKit)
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
    let derived = Linked {
        namespace_memberships,
        ..Default::default()
    };
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let files = [FilePath::from(String::from("source.py"))];
    let owned_notes = [projects::notes_of("source.py", "import acme\n")];
    let notes = [owned_notes[0].as_slice()];
    let wanted = [Relation::ProjectNamespaceMembership];
    let request = ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        repository: Repository::Given,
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
    let mut symbols = Symbols::default();
    let input = ManifestInput {
        request: &request,
        derived: &derived,
    };
    (ProjectNamespaceMembershipItem::READER.read)(
        &QuietKit,
        &input,
        &mut symbols,
        ManifestSink::from(&mut output),
    );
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
