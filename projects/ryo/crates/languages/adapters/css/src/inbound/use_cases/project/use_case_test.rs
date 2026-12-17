//! What the `project` use case promises: no manifest is the language's, so a repository gives no rows, nothing is refused, and every manifest relation is absent with `NoManifests`.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::AbsenceCause;
use ryo_language::Relation;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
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

use ryo_language::project::concepts::provider::interface::ProviderServicePort as _;

/// Nothing: the contract reads no manifest.
type Input = ();
/// `(manifest_count, refused_count, all_eight_absent_no_manifests, primary_role_is_source)`.
type Value = (usize, usize, bool, bool);
/// Project resolution error.
type Failure = ProjectError;

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("names_no_manifest_and_refuses_none"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value((0, 0, true, true)),
}];

/// Verifies empty project resolution and `AbsenceCause::NoManifests` across all 8 manifest relations.
fn subject((): Input) -> Result<Value, Failure> {
    let contract = super::factory::new(
        QuietKit,
        ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
    );
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let resolved = contract.resolve(&ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        repository: Repository::Disk,
        root: &root,
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[],
    })?;
    let primary_is_source =
        contract.primary_role(SourcePath::from("styles/site.css")) == PrimaryFileRole::Source;
    let manifest_count = contract.manifests().len();
    let engine =
        ryo_language::link!(@project contract,QuietKit,crate::lib_test::wiring::table(QuietKit));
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
        .into_iter()
        .all(|rel| engine.coverage(rel) == Coverage::Absent(AbsenceCause::NoManifests));
    Ok((
        manifest_count,
        resolved.refused.len(),
        all_no_manifests,
        primary_is_source,
    ))
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
