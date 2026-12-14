//! The `project` use case's cases: it names no manifest, preserves observed entries, refuses none,
//! and answers `NoManifests` for every manifest relation.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::{
    AbsenceCause, Coverage, EntryObservation, FilePath, GivenProjectInventory, LinkedProject,
    ObservedEntries, ObservedEntryState, PrimaryFileRole, ProjectEngine as _, ProjectEntries,
    ProjectError, ProjectRequest, ProjectSearchScope, Relation, Repository, RootPath, SourcePath,
};

/// Case input type.
type Input = ();
/// Summary count of manifests, refusals, consulted, and unlisted entries (all 0).
type Value = usize;
/// Failure type from `ProjectUseCase::resolve`.
type Failure = ProjectError;

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("names_no_manifest_and_refuses_none"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(0),
}];

/// Exercises `ProjectUseCase` on an empty and observed-entry request, and verifies all 8 manifest relations report `NoManifests`.
fn subject((): Input) -> Result<Value, Failure> {
    let language = super::factory::new(
        QuietKit,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
    );
    assert_eq!(
        language.primary_role(SourcePath::from("index.html")),
        PrimaryFileRole::Source,
        "HTML source files must have PrimaryFileRole::Source"
    );
    let observed = ObservedEntries::new(vec![EntryObservation {
        path: FilePath::from("index.html".to_owned()),
        state: ObservedEntryState::File,
    }]);
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let root = RootPath::from(String::new());
    let request = ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed,
        repository: Repository::Disk,
        root: &root,
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[],
    };
    let mut entries = ProjectEntries::default();
    let no_entries = matches!(
        language.entry_source(),
        ryo_language::ProjectEntrySource::Absent
    );
    let resolved = language.resolve(&request)?;
    assert_eq!(
        resolved.observed_entries.as_slice(),
        observed.as_slice(),
        "observed entries must be preserved in order"
    );
    let manifest_count = language.manifests().len();
    let linked_project = LinkedProject::new(language, QuietKit);
    linked_project.project_entries(&request, &mut entries);
    assert!(
        no_entries && entries.0.is_empty(),
        "HTML declares no project entries"
    );
    let manifest_relations = [
        Relation::PackageDependency,
        Relation::WorkspaceMember,
        Relation::SourceDependency,
        Relation::ManifestDiagnostic,
        Relation::ModuleIdentity,
        Relation::ProjectNamespaceMembership,
        Relation::FilePackage,
        Relation::AnalyzedSource,
    ];
    let all_no_manifests = manifest_relations
        .iter()
        .all(|&rel| linked_project.coverage(rel) == Coverage::Absent(AbsenceCause::NoManifests));
    assert!(
        all_no_manifests,
        "all 8 manifest relations must report AbsenceCause::NoManifests"
    );
    Ok(
        manifest_count
            + resolved.refused.len()
            + resolved.consulted.len()
            + resolved.unlisted.len(),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
