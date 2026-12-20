//! A group of the contract's cases.
//!
//! The case `positive_namespace_facts_retain_actual_reader_partial_for_unobserved_roots`.
use super::ReaderOutcome;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::links::types::Linked;
use crate::domain::manifests::collections::manifests::project_namespace_membership::item::ProjectNamespaceMembershipItem;
use crate::domain::project_namespace::constants::UNKNOWN_CONTEXT;
use crate::domain::project_namespace::interface::{
    NamespaceQueriesServicePort as _, ProjectNamespaceServicePort,
};
use crate::domain::project_namespace::types::{
    EntryKind, EntryPresence, EntryShape, ImportedRoot, IncompleteNoteFiles, MembershipState,
    ObservedPresence, SearchRoots,
};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::project as projects;
use ryo_language::FileId;
use ryo_language::Relation;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::connection::concepts::manifest::interface::ManifestReader;
use ryo_language::connection::concepts::manifest::types::ManifestInput;
use ryo_language::connection::concepts::manifest::types::ManifestSink;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::manifest_item::interface::ManifestItemServicePort as _;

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
    let namespace_memberships = bound(
        &crate::domain::project_namespace::factory::new(QuietKit),
        |candidate: &FilePath, shape: EntryShape| {
            let file = shape == EntryShape::File;
            if candidate.as_ref().starts_with("lib/") && incomplete {
                ObservedPresence::Unobserved
            } else {
                ObservedPresence::Observed(EntryPresence::from(match candidate.as_ref() {
                    "src/acme.py" => module && file,
                    "src/acme" => directory && !file,
                    _ => false,
                }))
            }
        },
    )
    .memberships(
        SearchRoots::Declared(&search),
        &roots,
        IncompleteNoteFiles::default(),
    );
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
    let notes = [ByteSlice::from(&owned_notes[0])];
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
    let ManifestReader::Declared { read, .. } = ProjectNamespaceMembershipItem::READER;
    read(
        &crate::fixtures::manifest::worker(),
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

fn positive_namespace_facts_retain_actual_reader_partial_for_unobserved_roots() -> String {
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

type Input = ();
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("positive_namespace_facts_retain_actual_reader_partial_for_unobserved_roots"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(
        "true|true|true|true|true|true|true|true|true|true|true|true|true|true|true",
    ),
}];

fn subject((): Input) -> Value {
    let observed = positive_namespace_facts_retain_actual_reader_partial_for_unobserved_roots();
    Box::leak(observed.into_boxed_str())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Use the same bound observation source as production.
fn bound<S, F>(service: &S, lookup: F) -> S::Session<'_, F>
where
    S: ProjectNamespaceServicePort,
    F: Fn(&FilePath, EntryShape) -> ObservedPresence,
{
    service.session()(lookup)
}
