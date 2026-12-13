//! What the `project` use case promises: no manifest is the language's, so a repository gives no rows and nothing is refused.

use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::{
    EntryObservation, FilePath, GivenProjectInventory, ObservedEntries, ObservedEntryState,
    ProjectError, ProjectRequest, ProjectSearchScope, Repository, RootPath,
};

/// Nothing: the contract reads no manifest.
type Input = ();
/// Summary of manifest count, refusal count, observed receipt order, and exact absence reasons.
type Value = (usize, usize, usize, bool);
/// Project resolution error.
type Failure = ProjectError;

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("names_no_manifest_and_refuses_none"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value((0, 0, 2, true)),
}];

/// Verifies empty manifests, preserved observed-entry receipts, and exact absence causes.
fn subject((): Input) -> Result<Value, Failure> {
    let contract = crate::build_project(crate::fixtures::contract::QuietKit);
    let observed = vec![
        EntryObservation {
            path: FilePath::from("a.toml".to_owned()),
            state: ObservedEntryState::File,
        },
        EntryObservation {
            path: FilePath::from("b.toml".to_owned()),
            state: ObservedEntryState::Missing,
        },
    ];
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::new(observed.clone());
    let root = RootPath::from(String::new());
    let request = ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        repository: Repository::Disk,
        root: &root,
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[],
    };
    let resolved = contract.resolve(&request)?;
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let context = crate::fixtures::contracts::CountedReader {
        reader: ryo_language::ProjectContextService,
        calls: std::sync::Arc::clone(&calls),
    };
    let kit = crate::fixtures::contract::QuietKit;
    let counted =
        super::use_case::ProjectContract::new(kit, ryo_language::FilesService::new(kit), context);
    assert_eq!(counted.resolve(&request)?.observed_entries, observed);
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
    let reasons_ok = format!(
        "{:?}",
        contract.module_identity::<crate::fixtures::contract::QuietKit>()
    )
    .contains("NotYetRead")
        && format!(
            "{:?}",
            contract.package_dependency::<crate::fixtures::contract::QuietKit>()
        )
        .contains("NoManifests")
        && format!(
            "{:?}",
            contract.workspace_member::<crate::fixtures::contract::QuietKit>()
        )
        .contains("NoManifests")
        && format!(
            "{:?}",
            contract.source_dependency::<crate::fixtures::contract::QuietKit>()
        )
        .contains("NoManifests")
        && format!(
            "{:?}",
            contract.manifest_diagnostic::<crate::fixtures::contract::QuietKit>()
        )
        .contains("NoManifests")
        && format!(
            "{:?}",
            contract.project_namespace_membership::<crate::fixtures::contract::QuietKit>()
        )
        .contains("NoManifests")
        && format!(
            "{:?}",
            contract.file_package::<crate::fixtures::contract::QuietKit>()
        )
        .contains("NoManifests")
        && format!(
            "{:?}",
            contract.analyzed_source::<crate::fixtures::contract::QuietKit>()
        )
        .contains("NoManifests")
        && resolved.observed_entries == observed
        && resolved.consulted.is_empty()
        && resolved.unlisted.is_empty();
    Ok((
        contract.manifests().len(),
        resolved.refused.len(),
        resolved.observed_entries.len(),
        reasons_ok,
    ))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
