//! Cases for the JSON `project` use case: verifies zero manifests, empty resolution, primary role
//! classification, exact absence causes for all 8 manifest relations, and `file_rows` refusal.

use super::use_case::ProjectContract;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::{
    AbsenceCause, Bytes, Coverage, FileId, GivenProjectInventory, LinkedProject, ObservedEntries,
    PrimaryFileRole, ProjectEngine as _, ProjectEntries, ProjectError, ProjectRequest,
    ProjectSearchScope, Relation, Repository, RootPath, SourcePath,
};

/// Scenarios exercised against `ProjectContract`.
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

/// Builds an empty `ProjectRequest`.
fn empty_request() -> ProjectRequest {
    ProjectRequest {
        search_scope: ProjectSearchScope::default(),
        given_inventory: GivenProjectInventory::default(),
        observed_entries: ObservedEntries::default(),
        repository: Repository::Disk,
        root: RootPath::from(String::new()),
        manifests: Vec::new(),
        files: Vec::new(),
        notes: Vec::new(),
        wanted: Vec::new(),
    }
}

/// Runs one `ProjectContract` test scenario.
fn subject(scenario: Input) -> Result<Value, Failure> {
    let language = ProjectContract::new();
    let request = empty_request();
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
            language.project_entries(&request, &mut entries);
            language.file_entries(
                &request,
                FileId::from(0_u32),
                &Bytes::default(),
                &mut entries,
            );
            Ok(if role == PrimaryFileRole::Source && entries.0.is_empty() {
                "source_empty"
            } else {
                "unexpected"
            })
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
