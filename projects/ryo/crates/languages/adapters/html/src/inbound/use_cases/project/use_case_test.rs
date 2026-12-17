//! The `project` use case's cases: it names no manifest, preserves observed entries, refuses none,
//! and answers `NoManifests` for every manifest relation.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::AbsenceCause;
use ryo_language::Relation;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::errors::ProjectError;
use ryo_language::connection::types::Coverage;
use ryo_language::project::concepts::linked::interface::LinkedServicePort as _;
use ryo_language::project::concepts::project_entry::interface::ProjectEntrySource;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as _;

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
        ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
    );
    assert_eq!(
        language.primary_role(SourcePath::from("index.html")),
        PrimaryFileRole::Source,
        "HTML source files must have PrimaryFileRole::Source"
    );
    let observed = ObservedEntries::from(vec![EntryObservation {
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
    assert!(
        matches!(language.entry_source(), ProjectEntrySource::Absent),
        "HTML declares no project entries"
    );
    let resolved = language.resolve(&request)?;
    assert_eq!(
        resolved.observed_entries.as_slice(),
        observed.as_ref(),
        "observed entries must be preserved in order"
    );
    let manifest_count = language.manifests().len();
    let linked_project =
        ryo_language::link!(@project language,QuietKit,crate::lib_test::wiring::table(QuietKit));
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
    cases::run(CASES, Word::Succeeds, subject);
}
