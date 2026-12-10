//! What the `project` use case promises: no manifest is the language's, so a repository gives no
//! rows, nothing is refused, and per-file project rows report unsupported.

use super::use_case::ProjectContract;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::{
    Bytes, FileId, GivenProjectInventory, ObservedEntries, PrimaryFileRole, ProjectEntries,
    ProjectError, ProjectRequest, ProjectSearchScope, Repository, RootPath, SourcePath, Symbols,
};

/// Scenarios exercising `ProjectContract`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Empty project resolution returns 0 manifests and 0 refusals.
    EmptyResolve,
    /// Markdown declares no manifests, so a README path is a source file rather than a manifest.
    PrimaryRole,
    /// Calling `file_rows` returns `ProjectError::Unsupported`.
    PerFileUnsupported,
}

/// Case input type.
type Input = Scenario;
/// Summary pair `(manifests, refused)` or role tag.
type Value = &'static str;
/// Project error type.
type Failure = ProjectError;

/// Minimal no-op `RowWriter` for testing `file_rows` refusal.
struct EmptyRowWriter;

/// Implements `Rows<Row>` as a no-op for every catalog relation on `EmptyRowWriter`.
macro_rules! noop_rows {
    (
        $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )*
    ) => {
        $(
            $(
                impl ryo_language::Rows<ryo_language::$row> for EmptyRowWriter {
                    fn write(&mut self, _row: ryo_language::$row) {}

                    fn partial(
                        &mut self,
                        _cause: ryo_language::ReportText<'_>,
                        _missing: ryo_language::Missing,
                    ) {
                    }

                    fn partial_at(
                        &mut self,
                        _file: FileId,
                        _cause: ryo_language::ReportText<'_>,
                        _missing: ryo_language::Missing,
                    ) {
                    }
                }
            )*
        )*
    };
}

ryo_language::each_relation!(noop_rows);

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

/// Runs one `ProjectContract` scenario.
fn subject(scenario: Input) -> Result<Value, Failure> {
    let contract = ProjectContract::new();
    let request = ProjectRequest {
        search_scope: ProjectSearchScope::default(),
        given_inventory: GivenProjectInventory::default(),
        observed_entries: ObservedEntries::default(),
        repository: Repository::Disk,
        root: RootPath::from(String::new()),
        manifests: Vec::new(),
        files: Vec::new(),
        notes: Vec::new(),
        wanted: Vec::new(),
    };
    match scenario {
        Scenario::EmptyResolve => {
            let mut entries = ProjectEntries::default();
            contract.project_entries(&request, &mut entries);
            contract.file_entries(
                &request,
                FileId::from(0_u32),
                &Bytes::default(),
                &mut entries,
            );
            let resolved = contract.resolve(&request)?;
            if contract.manifests().is_empty() && resolved.refused.is_empty() {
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
            let mut symbols = Symbols::default();
            let mut out = EmptyRowWriter;
            drop(contract.file_rows(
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
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
