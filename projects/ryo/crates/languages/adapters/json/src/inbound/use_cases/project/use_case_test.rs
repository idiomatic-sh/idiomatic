//! Cases for the JSON `project` use case: verifies zero manifests, empty resolution, primary role
//! classification, exact absence causes for all 8 manifest relations, and `file_rows` refusal.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::{
    AbsenceCause, Coverage, GivenProjectInventory, LinkedProject, ObservedEntries, PerFileSupport,
    PrimaryFileRole, ProjectEngine as _, ProjectEntries, ProjectError, ProjectRequest,
    ProjectSearchScope, Relation, Repository, RootPath, SourcePath,
};

/// Scenarios exercised against `ProjectUseCase`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Resolving an empty repository names no manifests and refuses none.
    EmptyResolve,
    /// Every manifest relation reports its exact absence cause (`NoManifests` or `NotYetRead`).
    AbsenceCauses,
    /// Primary file role classifies ordinary JSON paths as `Source` and appends no entries.
    PrimaryRoleAndEntries,
}

/// Case input type.
type Input = Scenario;
/// Case expected value.
type Value = &'static str;
/// Case failure type.
type Failure = ProjectError;

/// Project behavioral cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("names_no_manifest_and_refuses_none"),
        word: Word::Succeeds,
        input: || Scenario::EmptyResolve,
        expect: Expect::Value("0"),
    },
    Case {
        name: CaseName("answers_every_manifest_relation_with_its_absence_cause"),
        word: Word::Succeeds,
        input: || Scenario::AbsenceCauses,
        expect: Expect::Value("all_absent"),
    },
    Case {
        name: CaseName("classifies_json_paths_as_source_and_adds_no_entries"),
        word: Word::Succeeds,
        input: || Scenario::PrimaryRoleAndEntries,
        expect: Expect::Value("source_empty"),
    },
];

/// Runs one `ProjectUseCase` test scenario.
fn subject(scenario: Input) -> Result<Value, Failure> {
    let language = super::factory::new(
        QuietKit,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
    );
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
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
    match scenario {
        Scenario::EmptyResolve => {
            let resolved = language.resolve(&request)?;
            Ok(
                if language.manifests().is_empty() && resolved.refused.is_empty() {
                    "0"
                } else {
                    "unexpected"
                },
            )
        }
        Scenario::AbsenceCauses => {
            let linked = LinkedProject::new(language, QuietKit);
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
            let mod_id = linked.coverage(Relation::ModuleIdentity)
                == Coverage::Absent(AbsenceCause::NotYetRead);
            Ok(if no_manifests && mod_id {
                "all_absent"
            } else {
                "mismatch"
            })
        }
        Scenario::PrimaryRoleAndEntries => {
            let role = language.primary_role(SourcePath::from("package.json"));
            let mut entries = ProjectEntries::default();
            let no_entries = matches!(
                language.entry_source(),
                ryo_language::ProjectEntrySource::Absent
            );
            let linked = LinkedProject::new(language, QuietKit);
            linked.project_entries(&request, &mut entries);
            Ok(
                if role == PrimaryFileRole::Source
                    && no_entries
                    && entries.0.is_empty()
                    && linked.per_file_support() == PerFileSupport::Unsupported
                {
                    "source_empty"
                } else {
                    "unexpected"
                },
            )
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
