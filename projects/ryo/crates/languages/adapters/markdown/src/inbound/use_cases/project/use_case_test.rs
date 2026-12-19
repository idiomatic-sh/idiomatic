//! What the `project` use case promises: no manifest is the language's, so a repository gives no
//! rows, nothing is refused, and per-file project rows report unsupported.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::FileId;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::manifest::types::PerFileSupport;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::errors::ProjectError;
use ryo_language::project::concepts::linked::interface::LinkedServicePort as _;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as _;

/// Scenarios exercising `ProjectUseCase`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Empty project resolution returns 0 manifests and 0 refusals.
    EmptyResolve,
    /// Markdown declares no manifests, so a README path is a source file rather than a manifest.
    PrimaryRole,
    /// Calling `file_rows` through `LinkedProject` returns `ProjectError::Unsupported`.
    PerFileUnsupported,
}

/// Case input type.
type Input = Scenario;
/// Summary pair `(manifests, refused)` or role tag.
type Value = &'static str;
/// Project error type.
type Failure = ProjectError;

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("names_no_manifest_and_refuses_none"),
        word: Word::Succeeds,
        input: || Scenario::EmptyResolve,
        expect: Expect::Value("0,0"),
    },
    Case {
        name: CaseName("readme_is_not_a_manifest_primary_role"),
        word: Word::Succeeds,
        input: || Scenario::PrimaryRole,
        expect: Expect::Value("other"),
    },
    Case {
        name: CaseName("file_rows_returns_unsupported"),
        word: Word::Refuses,
        input: || Scenario::PerFileUnsupported,
        expect: Expect::Error(ProjectError::Unsupported),
    },
];

/// Runs one `ProjectUseCase` scenario.
fn subject(scenario: Input) -> Result<Value, Failure> {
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
            let no_entries = matches!(
                contract.entry_source(),
                ryo_language::project::concepts::project_entry::interface::ProjectEntrySource::Absent
            );
            let resolved = contract.resolve(&request)?;
            let no_manifests = contract.manifests().is_empty();
            if no_entries && no_manifests && resolved.refused.is_empty() {
                Ok("0,0")
            } else {
                Ok("unexpected")
            }
        }
        Scenario::PrimaryRole => {
            let role = contract.primary_role(SourcePath::from("README.md"));
            Ok(match role {
                PrimaryFileRole::Configuration => "manifest",
                PrimaryFileRole::Source => "other",
            })
        }
        Scenario::PerFileUnsupported => {
            let connection = crate::fixtures::contracts::linked().expect("valid registration");
            let linked = connection.as_ref().project.as_ref();
            assert_eq!(linked.per_file_support(), PerFileSupport::Unsupported);
            let mut symbols = Symbols::default();
            let mut out = ProjectFileRows::default();
            drop(linked.file_rows(
                &request,
                FileId::from(0_u32),
                &Bytes::default(),
                &ObservedEntries::default(),
                &mut symbols,
                &mut out,
            )?);
            Ok("unexpected")
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
