//! What the `project` use case promises: no manifest is the language's, so a repository gives no rows and nothing is refused.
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
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::errors::ProjectError;
use ryo_language::connection::types::Coverage;
use ryo_language::project::concepts::linked::interface::LinkedServicePort as _;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as _;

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
    let contract = super::factory::new(
        QuietKit,
        ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
    );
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
    let observed_entries = ObservedEntries::from(observed.clone());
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
    let manifest_count = contract.manifests().len();
    let linked =
        ryo_language::link!(@project contract,QuietKit,crate::lib_test::wiring::table(QuietKit));
    let no_manifests = [
        Relation::PackageDependency,
        Relation::WorkspaceMember,
        Relation::SourceDependency,
        Relation::ManifestDiagnostic,
        Relation::ProjectNamespaceMembership,
        Relation::FilePackage,
        Relation::AnalyzedSource,
    ]
    .into_iter()
    .all(|rel| linked.coverage(rel) == Coverage::Absent(AbsenceCause::NoManifests));
    let mod_id =
        linked.coverage(Relation::ModuleIdentity) == Coverage::Absent(AbsenceCause::NotYetRead);
    let reasons_ok = no_manifests
        && mod_id
        && resolved.observed_entries == observed
        && resolved.consulted.is_empty()
        && resolved.unlisted.is_empty();
    Ok((
        manifest_count,
        resolved.refused.len(),
        resolved.observed_entries.len(),
        reasons_ok,
    ))
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
