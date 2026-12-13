//! What the `project` use case promises: it names `go.mod` and `go.work`, reads the modules the manifests declare through the port,
//! refuses a manifest the tool cannot read without stopping the run, and links the files only when a relation of the links is asked
//! for.

use super::fixtures::fake_project;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::projects::notes_of;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::{
    AbsenceCause, Coverage, FilePath, GivenProjectInventory, LinkedProject, ManifestFile,
    ManifestText, ObservedEntries, ProjectEngine as _, ProjectError, ProjectRequest,
    ProjectSearchScope, Relation, Repository, RootPath,
};

/// Whether the run asks for a relation of the links between the files.
#[derive(Clone, Copy, Debug)]
enum Asked {
    /// It asks for `source_dependency`.
    Links,
    /// It asks for none.
    Nothing,
}

/// The files a repository holds, each with its path and its text, and what the run asks for.
type Input = (&'static [(&'static str, &'static str)], Asked);
/// How many manifests it names, how many modules the manifests declared, how many it refused and how many files it examined.
type Value = (usize, usize, usize, usize);
/// Project error type.
type Failure = ProjectError;

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("names_two_manifests_and_a_repository_without_one_gives_no_module"),
        word: Word::Succeeds,
        input: || (&[], Asked::Nothing),
        expect: Expect::Value((2, 0, 0, 0)),
    },
    Case {
        name: CaseName("a_manifest_that_names_a_module_declares_one"),
        word: Word::Succeeds,
        input: || (&[("go.mod", "module example.com/demo\n")], Asked::Nothing),
        expect: Expect::Value((2, 1, 0, 0)),
    },
    Case {
        name: CaseName("a_manifest_the_tool_cannot_read_is_refused_and_the_run_goes_on"),
        word: Word::Succeeds,
        input: || {
            (
                &[
                    ("a/go.mod", "module example.com/a\n)\n"),
                    ("go.mod", "module example.com/demo\n"),
                ],
                Asked::Nothing,
            )
        },
        expect: Expect::Value((2, 1, 1, 0)),
    },
    Case {
        name: CaseName("a_file_that_is_not_a_manifest_is_not_read"),
        word: Word::Succeeds,
        input: || {
            (
                &[("README.md", "module example.com/demo\n")],
                Asked::Nothing,
            )
        },
        expect: Expect::Value((2, 0, 0, 0)),
    },
    Case {
        name: CaseName("the_go_files_are_examined_when_a_relation_of_the_links_is_asked_for"),
        word: Word::Succeeds,
        input: || {
            (
                &[
                    ("a.go", "package a\n"),
                    ("go.mod", "module example.com/demo\n"),
                ],
                Asked::Links,
            )
        },
        expect: Expect::Value((2, 1, 0, 1)),
    },
    Case {
        name: CaseName("the_files_are_not_linked_when_no_relation_of_the_links_is_asked_for"),
        word: Word::Succeeds,
        input: || {
            (
                &[
                    ("a.go", "package a\n"),
                    ("go.mod", "module example.com/demo\n"),
                ],
                Asked::Nothing,
            )
        },
        expect: Expect::Value((2, 1, 0, 0)),
    },
];

/// Runs one `project` use case scenario.
fn subject((files, asked): Input) -> Result<Value, Failure> {
    let linked = LinkedProject::new(fake_project(), QuietKit);
    assert_eq!(
        linked.coverage(Relation::PackageDependency),
        Coverage::Answers
    );
    assert_eq!(
        linked.coverage(Relation::WorkspaceMember),
        Coverage::Answers
    );
    assert_eq!(
        linked.coverage(Relation::SourceDependency),
        Coverage::Answers
    );
    assert_eq!(
        linked.coverage(Relation::ManifestDiagnostic),
        Coverage::Answers
    );
    assert_eq!(linked.coverage(Relation::FilePackage), Coverage::Answers);
    assert_eq!(linked.coverage(Relation::AnalyzedSource), Coverage::Answers);
    assert_eq!(
        linked.coverage(Relation::ModuleIdentity),
        Coverage::Absent(AbsenceCause::NotYetRead)
    );
    assert_eq!(
        linked.coverage(Relation::ProjectNamespaceMembership),
        Coverage::Absent(AbsenceCause::NotYetRead)
    );
    let contract = fake_project();
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let manifests: Vec<ManifestFile> = files
        .iter()
        // The manifests are the files the language names as its manifests, as the engine hands them over, whether or not the
        // language also reads them as source (a `go.mod` is both).
        .filter(|(path, _)| {
            let name = path.rsplit('/').next().unwrap_or(path);
            contract
                .manifests()
                .iter()
                .any(|manifest| <&str>::from(*manifest) == name)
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
    let owned_notes: Vec<ryo_language::Bytes> = files
        .iter()
        .map(|(path, text)| notes_of(path, text))
        .collect();
    let note_slices: Vec<ryo_language::ByteSlice<'_>> = owned_notes
        .iter()
        .map(ryo_language::Bytes::as_slice)
        .collect();
    let wanted = match asked {
        Asked::Links => vec![Relation::SourceDependency],
        Asked::Nothing => Vec::new(),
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
        wanted: &wanted,
    })?;
    Ok((
        contract.manifests().len(),
        resolved.derived.linked.modules.manifests.len(),
        resolved.refused.len(),
        resolved.derived.linked.analyzed.len(),
    ))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
