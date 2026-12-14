//! What the `project` use case promises: it names `pyproject.toml`, reads the packages the manifests declare through the port,
//! refuses a manifest the tool cannot read without stopping the run, links the files only when a relation of the links is asked
//! for, and matches batched observations against the returned project receipt.

use super::fixtures;
use super::fixtures::support::fake_contract;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::projects::notes_of;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::walk::interface::LanguageServicePort as _;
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
    /// One scenario of the contract's fixtures, which runs the contract over inputs of its own.
    Scenario(Scenario),
    /// Reuse the production project with different file lists and selected relations.
    PackageRows,
    /// Classify an explicit input using the production manifest registry.
    PrimaryRole(&'static str),
}

/// What a row observed.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    /// How many manifests the run names, how many packages the manifests declared, how many it refused and how many
    /// files it examined.
    Counts(usize, usize, usize, usize),
    /// What a scenario observed, each check in order, joined by `|`.
    Observed(&'static str),
    /// Wiring, workspace, placement and membership calls for three successive requests.
    PackageCalls([[usize; 4]; 3]),
    /// The primary role for an explicitly selected file.
    Role(ryo_language::PrimaryFileRole),
}

type Input = Ask;
type Value = Answer;
type Failure = ProjectError;

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("package_rows_follow_current_files_and_demand"),
        word: Word::Succeeds,
        input: || Ask::PackageRows,
        expect: Expect::Value(Answer::PackageCalls([
            [1, 0, 0, 1],
            [1, 1, 0, 2],
            [0, 0, 1, 0],
        ])),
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
    Case {
        name: CaseName("explicit_root_manifest"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("pyproject.toml"),
        expect: Expect::Value(Answer::Role(ryo_language::PrimaryFileRole::Configuration)),
    },
    Case {
        name: CaseName("explicit_nested_manifest"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("pkg/pyproject.toml"),
        expect: Expect::Value(Answer::Role(ryo_language::PrimaryFileRole::Configuration)),
    },
    Case {
        name: CaseName("explicit_alternative_manifest"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("Pipfile"),
        expect: Expect::Value(Answer::Role(ryo_language::PrimaryFileRole::Configuration)),
    },
    Case {
        name: CaseName("explicit_source_module"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("invalid.py"),
        expect: Expect::Value(Answer::Role(ryo_language::PrimaryFileRole::Source)),
    },
    Case {
        name: CaseName("explicit_explicit_text"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("input.txt"),
        expect: Expect::Value(Answer::Role(ryo_language::PrimaryFileRole::Source)),
    },
    Case {
        name: CaseName("explicit_stub"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("module.pyi"),
        expect: Expect::Value(Answer::Role(ryo_language::PrimaryFileRole::Source)),
    },
    Case {
        name: CaseName("explicit_manifest_with_suffix"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("pyproject.toml.py"),
        expect: Expect::Value(Answer::Role(ryo_language::PrimaryFileRole::Source)),
    },
    Case {
        name: CaseName("explicit_unrelated_toml"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("other.toml"),
        expect: Expect::Value(Answer::Role(ryo_language::PrimaryFileRole::Source)),
    },
    Case {
        name: CaseName("explicit_unregistered_lockfile"),
        word: Word::Succeeds,
        input: || Ask::PrimaryRole("poetry.lock"),
        expect: Expect::Value(Answer::Role(ryo_language::PrimaryFileRole::Source)),
    },
];

/// Runs the contract over the row's files, or the scenario the row names.
fn subject(ask: Input) -> Result<Value, Failure> {
    let (files, asked) = match ask {
        Ask::PackageRows => return package_rows_follow_current_files_and_demand(),
        Ask::PrimaryRole(path) => {
            return Ok(Answer::Role(
                crate::fixtures::contracts::project().primary_role(SourcePath::from(path)),
            ));
        }
        Ask::Files(files, asked) => (files, asked),
        Ask::Scenario(given) => return Ok(Answer::Observed(scenario(given))),
    };
    let contract = fake_contract();
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let language = crate::domain::language::factory::new(crate::fixtures::contract::QuietKit);
    let manifests: Vec<ManifestFile> = files
        .iter()
        .filter(|(path, _)| language.recognizes(SourcePath::from(*path)) == Recognition::Declines)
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

/// Count the four package passes on the kit selected by the production project factory.
#[derive(Clone, Debug, Default)]
struct ProjectKit(std::sync::Arc<[std::sync::atomic::AtomicUsize; 4]>);

impl ProjectKit {
    fn take_calls(&self) -> [usize; 4] {
        self.0
            .each_ref()
            .map(|count| count.swap(0, std::sync::atomic::Ordering::SeqCst))
    }
}

impl ryo_language::Instruments for ProjectKit {
    type Start = ();

    fn enter(&self, point: ryo_language::PointName) {
        let points = [
            "ryo_python::domain::dependencies::service::DependencyReader.wirings_in",
            "ryo_python::domain::packages::service::PackageReader.holdings_in",
            "ryo_python::domain::packages::service::PackageReader.placed_in",
            "ryo_python::domain::patterns::service::WorkspaceMatcher.members_of",
        ];
        for (name, calls) in points.into_iter().zip(self.0.iter()) {
            if ryo_language::PointName::from(name) == point {
                let _previous = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }

    fn leave(&self, _start: Self::Start, _counts: &[ryo_language::MeasurementCount]) {}
    fn outcome(&self, _point: ryo_language::PointName, _outcome: ryo_language::OutcomeName) {}
}

fn package_rows_follow_current_files_and_demand() -> Result<Value, Failure> {
    use crate::domain::packages::types::{FilePlacement, Wiring, WorkspaceMembership};
    use crate::fixtures::contract::QuietKit;
    use ryo_language::{FileId, ProjectInputsServicePort as _};

    let kit = ProjectKit::default();
    let project = crate::factory::build_project(
        kit.clone(),
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
    );
    let manifests = [
        ManifestFile {
            path: FilePath::from("lib/pyproject.toml".to_owned()),
            text: ManifestText::from("[project]\nname = 'lib'".to_owned()),
        },
        ManifestFile {
            path: FilePath::from("pyproject.toml".to_owned()),
            text: ManifestText::from("[project]\nname = 'app'\ndependencies = ['lib']\n[tool.uv.workspace]\nmembers = ['lib']".to_owned()),
        },
    ];
    let resolve = |files: &[FilePath], wanted: &[Relation]| {
        project.resolve(&ProjectRequest {
            search_scope: &ProjectSearchScope::default(),
            given_inventory: &GivenProjectInventory::default(),
            observed_entries: &ObservedEntries::default(),
            repository: Repository::Disk,
            root: &RootPath::from(String::new()),
            manifests: &manifests,
            files,
            notes: &vec![ByteSlice::from(&[][..]); files.len()],
            wanted,
        })
    };
    let first =
        ["lib/pyproject.toml", "pyproject.toml"].map(|path| FilePath::from(path.to_owned()));
    let second = ["app.py", "lib/pyproject.toml", "pyproject.toml"]
        .map(|path| FilePath::from(path.to_owned()));
    let edges = |rows: &[Wiring]| {
        rows.iter()
            .map(|row| (row.source, row.target))
            .collect::<Vec<_>>()
    };
    let initial = resolve(&first, &[Relation::PackageDependency])?.derived;
    assert_eq!(initial.placements.rows, vec![]);
    assert_eq!(initial.holdings.rows, vec![]);
    assert_eq!(
        edges(&initial.wirings.rows),
        vec![(FileId::from(1), FileId::from(0))]
    );
    let dependency_calls = kit.take_calls();

    let next = resolve(
        &second,
        &[Relation::PackageDependency, Relation::WorkspaceMember],
    )?
    .derived;
    assert_eq!(
        edges(&next.wirings.rows),
        vec![(FileId::from(2), FileId::from(1))]
    );
    assert_eq!(next.placements.rows, vec![]);
    assert_eq!(
        next.holdings.rows,
        vec![WorkspaceMembership {
            workspace: FileId::from(2),
            package: FileId::from(1)
        }]
    );
    let combined_calls = kit.take_calls();

    let ownership = resolve(&second, &[Relation::FilePackage])?.derived;
    assert_eq!(ownership.wirings.rows, vec![]);
    assert_eq!(ownership.holdings.rows, vec![]);
    assert_eq!(
        ownership.placements.rows,
        vec![
            FilePlacement {
                path: FileId::from(0),
                package: FileId::from(2)
            },
            FilePlacement {
                path: FileId::from(1),
                package: FileId::from(1)
            },
            FilePlacement {
                path: FileId::from(2),
                package: FileId::from(2)
            }
        ]
    );
    Ok(Answer::PackageCalls([
        dependency_calls,
        combined_calls,
        kit.take_calls(),
    ]))
}
