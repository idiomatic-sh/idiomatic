//! What the `project` use case promises: it names `pyproject.toml`, reads the packages the manifests declare through the port,
//! refuses a manifest the tool cannot read without stopping the run, links the files only when a relation of the links is asked
//! for, and matches batched observations against the returned project receipt.

use super::fixtures;
use super::fixtures::support::fake_contract;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::language::interface::LanguageServicePort as _;
use crate::fixtures::projects::notes_of;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::{
    ByteSlice, Bytes, FilePath, GivenProjectInventory, ManifestFile, ManifestText, ObservedEntries,
    ProjectError, ProjectRequest, ProjectSearchScope, Recognition, Relation, Repository, RootPath,
    SourcePath,
};

/// Whether the run asks for a relation of the links between the files.
#[derive(Clone, Copy, Debug)]
enum Asked {
    /// It asks for none.
    Nothing,
    /// It asks for package dependency projection.
    Packages,
}

/// What a row runs.
#[derive(Clone, Copy, Debug)]
enum Ask {
    /// The contract over the files a repository holds, each with its path and its text, and what the run asks for.
    Files(&'static [(&'static str, &'static str)], Asked),
    /// Use an alternate manifest service that returns a distinct dependency receipt.
    Substituted,
    /// One scenario of the contract's fixtures, which runs the contract over inputs of its own.
    Scenario(Scenario),
}

/// What a row observed.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    /// How many manifests the run names, how many packages the manifests declared, how many it refused and how many
    /// files it examined.
    Counts(usize, usize, usize, usize),
    /// Names exposed by the injected manifest reader.
    Names(&'static [ryo_language::ManifestName]),
    /// What a scenario observed, each check in order, joined by `|`.
    Observed(&'static str),
}

type Input = Ask;
type Value = Answer;
type Failure = ProjectError;

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("one_injected_service_selects_manifest_names_and_resolution_receipts"),
        word: Word::Succeeds,
        input: || Ask::Substituted,
        expect: Expect::Value(Answer::Names(&[ryo_language::ManifestName::literal(
            b"custom.cfg",
        )])),
    },
    Case {
        name: CaseName("names_one_manifest_and_a_repository_without_one_gives_no_package"),
        word: Word::Succeeds,
        input: || Ask::Files(&[], Asked::Nothing),
        expect: Expect::Value(Answer::Counts(1, 0, 0, 0)),
    },
    Case {
        name: CaseName("a_manifest_that_names_a_package_declares_one"),
        word: Word::Succeeds,
        input: || {
            Ask::Files(
                &[("pyproject.toml", "[project]\nname = \"demo\"\n")],
                Asked::Packages,
            )
        },
        expect: Expect::Value(Answer::Counts(1, 1, 0, 0)),
    },
    Case {
        name: CaseName("a_manifest_the_tool_cannot_read_is_refused_and_the_run_goes_on"),
        word: Word::Succeeds,
        input: || {
            Ask::Files(
                &[
                    ("a/pyproject.toml", "[project\nname"),
                    ("pyproject.toml", "[project]\nname = \"demo\"\n"),
                ],
                Asked::Packages,
            )
        },
        expect: Expect::Value(Answer::Counts(1, 1, 1, 0)),
    },
    Case {
        name: CaseName("a_file_that_is_not_a_manifest_is_not_read"),
        word: Word::Succeeds,
        input: || {
            Ask::Files(
                &[("README.md", "[project]\nname = \"demo\"\n")],
                Asked::Nothing,
            )
        },
        expect: Expect::Value(Answer::Counts(1, 0, 0, 0)),
    },
    Case {
        name: CaseName("the_files_are_not_linked_when_no_relation_of_the_links_is_asked_for"),
        word: Word::Succeeds,
        input: || {
            Ask::Files(
                &[
                    ("a.py", ""),
                    ("pyproject.toml", "[project]\nname = \"demo\"\n"),
                ],
                Asked::Packages,
            )
        },
        expect: Expect::Value(Answer::Counts(1, 1, 0, 0)),
    },
    Case {
        name: CaseName(
            "positive_namespace_facts_retain_actual_reader_partial_for_unobserved_roots",
        ),
        word: Word::Succeeds,
        input: || Ask::Scenario(Scenario::NamespacePartial),
        expect: Expect::Value(Answer::Observed(
            "true|true|true|true|true|true|true|true|true|true|true|true|true|true|true",
        )),
    },
    Case {
        name: CaseName("module_identity_only_preserves_inputs_without_projecting_or_validating"),
        word: Word::Succeeds,
        input: || Ask::Scenario(Scenario::ModuleIdentityOnly),
        expect: Expect::Value(Answer::Observed("1|(1, 1)|0|true|true|true|true")),
    },
    Case {
        name: CaseName("metadata_rejection_and_dependency_refusal_have_independent_applicability"),
        word: Word::Succeeds,
        input: || Ask::Scenario(Scenario::IndependentApplicability),
        expect: Expect::Value(Answer::Observed(
            "true|true|true|1|1|true|1|0|true|1|true|true",
        )),
    },
    Case {
        name: CaseName("primary_metadata_rejection_keeps_real_dependency_projection"),
        word: Word::Succeeds,
        input: || Ask::Scenario(Scenario::PrimaryMetadataRejection),
        expect: Expect::Value(Answer::Observed("true|1|\"requests>=2\"|true|1|true")),
    },
    Case {
        name: CaseName("the_python_files_are_examined_when_a_relation_of_the_links_is_asked_for"),
        word: Word::Succeeds,
        input: || Ask::Scenario(Scenario::LinksExamined),
        expect: Expect::Value(Answer::Observed("2|1")),
    },
    Case {
        name: CaseName("selected_workspace_controls_membership_and_dependency_overrides"),
        word: Word::Succeeds,
        input: || Ask::Scenario(Scenario::SelectedWorkspace),
        expect: Expect::Value(Answer::Observed("1|0|requests==2")),
    },
    Case {
        name: CaseName("batch_observations_match_project_receipt"),
        word: Word::Succeeds,
        input: || Ask::Scenario(Scenario::BatchObservations),
        expect: Expect::Value(Answer::Observed("true|true|true|true")),
    },
    Case {
        name: CaseName("a_file_read_alone_has_the_rows_it_has_in_the_whole_request"),
        word: Word::Succeeds,
        input: || Ask::Scenario(Scenario::FileReadAlone),
        expect: Expect::Value(Answer::Observed("matched")),
    },
    Case {
        name: CaseName("project_entries_prunes_absent_parent_children_while_preserving_membership"),
        word: Word::Succeeds,
        input: || Ask::Scenario(Scenario::PrunedEntries),
        expect: Expect::Value(Answer::Observed("0|true|0|true")),
    },
];

/// Runs the contract over the row's files, or the scenario the row names.
fn subject(ask: Input) -> Result<Value, Failure> {
    let (files, asked) = match ask {
        Ask::Substituted => return substituted(),
        Ask::Files(files, asked) => (files, asked),
        Ask::Scenario(given) => return Ok(Answer::Observed(scenario(given))),
    };
    let contract = fake_contract();
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let manifests: Vec<ManifestFile> = files
        .iter()
        .filter(|(path, _)| {
            crate::language(crate::fixtures::contract::QuietKit).recognizes(SourcePath::from(*path))
                == Recognition::Declines
        })
        .map(|(path, text)| ManifestFile {
            path: FilePath::from((*path).to_owned()),
            text: ManifestText::from((*text).to_owned()),
        })
        .collect();
    let file_paths: Vec<FilePath> = files
        .iter()
        .map(|(path, _)| FilePath::from((*path).to_owned()))
        .collect();
    let owned_notes: Vec<Bytes> = files
        .iter()
        .map(|(path, text)| notes_of(path, text))
        .collect();
    let note_slices: Vec<ByteSlice<'_>> = owned_notes.iter().map(Bytes::as_slice).collect();
    let wanted: &[Relation] = match asked {
        Asked::Nothing => &[],
        Asked::Packages => &[Relation::PackageDependency],
    };
    let resolved = contract.resolve(&ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        repository: Repository::Disk,
        root: &root,
        manifests: &manifests,
        files: &file_paths,
        notes: &note_slices,
        wanted,
    })?;
    Ok(Answer::Counts(
        contract.manifests().len(),
        resolved.derived.packages.packages.len(),
        resolved.refused.len(),
        resolved.derived.analyzed.len(),
    ))
}

/// Which scenario of the contract's fixtures a row runs: each runs the contract over inputs of its own.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// The `positive_namespace_facts_retain_actual_reader_partial_for_unobserved_roots` scenario.
    NamespacePartial,
    /// The `module_identity_only_preserves_inputs_without_projecting_or_validating` scenario.
    ModuleIdentityOnly,
    /// The `metadata_rejection_and_dependency_refusal_have_independent_applicability` scenario.
    IndependentApplicability,
    /// The `primary_metadata_rejection_keeps_real_dependency_projection` scenario.
    PrimaryMetadataRejection,
    /// Examining Python files when source-link relations are requested.
    LinksExamined,
    /// Swap the workspace policy for both package projections.
    SelectedWorkspace,
    /// Batch observations matching the project receipt and `file_entries`.
    BatchObservations,
    /// Per-file `file_rows` matching the whole-project resolution.
    FileReadAlone,
    /// REQ-LANGUAGES-8 end-to-end probe pruning across Disk and Given repositories.
    PrunedEntries,
}

/// Runs the scenario the row names: what it observed, each check in order, joined by `|`.
fn scenario(given: Scenario) -> &'static str {
    let observed = match given {
        Scenario::NamespacePartial => fixtures::namespace_partial::positive_namespace_facts_retain_actual_reader_partial_for_unobserved_roots(),
        Scenario::ModuleIdentityOnly => fixtures::module_identity_only::module_identity_only_preserves_inputs_without_projecting_or_validating(),
        Scenario::IndependentApplicability => fixtures::independent_applicability::metadata_rejection_and_dependency_refusal_have_independent_applicability(),
        Scenario::PrimaryMetadataRejection => fixtures::primary_metadata_rejection::primary_metadata_rejection_keeps_real_dependency_projection(),
        Scenario::SelectedWorkspace => fixtures::links_and_receipts::selected_workspace(),
        Scenario::LinksExamined => fixtures::links_and_receipts::python_files_examined_for_links(),
        Scenario::BatchObservations => fixtures::links_and_receipts::batch_observations_match_receipt(),
        Scenario::FileReadAlone => fixtures::links_and_receipts::file_read_alone_matches_whole(),
        Scenario::PrunedEntries => {
            fixtures::links_and_receipts::project_entries_prunes_absent_parent_children()
        }
    };
    Box::leak(observed.into_boxed_str())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

/// Simulates a provider whose manifest format and dependencies have no Python defaults.
struct SelectedReading;

impl super::service::ManifestReading for SelectedReading {
    fn manifests(&self) -> &'static [ryo_language::ManifestName] {
        const NAMES: &[ryo_language::ManifestName] =
            &[ryo_language::ManifestName::literal(b"custom.cfg")];
        NAMES
    }

    fn read_packages(&self, request: &ProjectRequest<'_>) -> super::service::ReadPackages {
        assert_eq!(request.wanted, &[Relation::FilePackage]);
        super::service::ReadPackages {
            linked: crate::domain::links::types::Linked::default(),
            consulted: vec![ryo_language::ProjectDependency {
                path: FilePath::from("included.cfg".to_owned()),
                state: ryo_language::ProjectDependencyState::Missing,
            }],
        }
    }
}

/// Exercise the public project operations with a substitute at the composition boundary.
fn substituted() -> Result<Value, Failure> {
    use crate::fixtures::contract::QuietKit;
    let project = crate::project_using(
        crate::manifest_policies(crate::Patterns::new(QuietKit), QuietKit),
        SelectedReading,
        crate::filesystem(QuietKit),
        crate::postcard(QuietKit),
    );
    let resolved = project.resolve(&ProjectRequest {
        search_scope: &ProjectSearchScope::default(),
        given_inventory: &GivenProjectInventory::default(),
        observed_entries: &ObservedEntries::default(),
        repository: Repository::Disk,
        root: &RootPath::from(String::new()),
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[Relation::FilePackage],
    })?;
    assert_eq!(
        resolved.consulted,
        [ryo_language::ProjectDependency {
            path: FilePath::from("included.cfg".to_owned()),
            state: ryo_language::ProjectDependencyState::Missing,
        }]
    );
    Ok(Answer::Names(project.manifests()))
}
