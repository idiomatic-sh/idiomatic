//! Project resolution preserves valid manifests, reports malformed manifests, and links the files only when a relation of the links
//! is asked for.

use super::fixtures::{fake_project, fake_resolve_counts};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::projects::{WORKSPACE, project, request};
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::{Files, ManifestName, PrimaryFileRole, Relation, SourcePath};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// Whether the run asks for a relation of the links between the files.
#[derive(Clone, Copy, Debug)]
enum Asked {
    /// It asks for `source_dependency`.
    Links,
    /// It asks for `package_dependency` (manifests only, no source links).
    PackagesOnly,
}

/// The files of a repository, each with its path and its text, and what the run asks for.
type Input = (&'static [(&'static str, &'static str)], Asked);
/// How many manifests it names, how many packages it declared, how many it refused and how many files it examined.
type Value = (usize, usize, usize, usize);
type Failure = ryo_language::ProjectError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("npm_manifests_and_configs"),
        word: Word::Succeeds,
        input: || (WORKSPACE, Asked::PackagesOnly),
        expect: Expect::Value((3, 6, 0, 0)),
    },
    Case {
        name: CaseName("the_files_are_examined_when_a_relation_of_the_links_is_asked_for"),
        word: Word::Succeeds,
        input: || (WORKSPACE, Asked::Links),
        expect: Expect::Value((3, 6, 0, 2)),
    },
    Case {
        name: CaseName("broken_manifest_is_reported"),
        word: Word::Succeeds,
        input: || {
            (
                &[("package.json", "{}"), ("broken/package.json", "{")],
                Asked::PackagesOnly,
            )
        },
        expect: Expect::Value((3, 1, 1, 0)),
    },
];

fn subject((files, asked): Input) -> Result<Value, Failure> {
    let language = project();
    let wanted = match asked {
        Asked::Links => vec![Relation::SourceDependency],
        Asked::PackagesOnly => vec![Relation::PackageDependency],
    };
    let owned = request(files, wanted);
    let resolved = owned.with_request(|req| language.resolve(req))?;
    Ok((
        language.manifests().len(),
        resolved.derived.packages.entries.len(),
        resolved.refused.len(),
        resolved.derived.analyzed.len(),
    ))
}

/// Classifier that checks the exact manifest list received from the selected reader.
struct CheckingFiles(Arc<AtomicUsize>);

impl Files for CheckingFiles {
    fn primary_role_from_manifests(
        &self,
        path: SourcePath<'_>,
        names: impl Iterator<Item = ManifestName>,
    ) -> PrimaryFileRole {
        let names: Vec<_> = names.map(<&str>::from).collect();
        assert_eq!(names, ["package.json"]);
        let _previous = self.0.fetch_add(1, Ordering::Relaxed);
        if <&str>::from(path)
            .rsplit('/')
            .next()
            .is_some_and(|base| names.contains(&base))
        {
            PrimaryFileRole::Configuration
        } else {
            PrimaryFileRole::Source
        }
    }
}

/// Classification is independent of the production project's broader manifest list.
fn check_file_roles() {
    let calls = Arc::new(AtomicUsize::new(0));
    let contract = fake_project(ManifestReadingFake, CheckingFiles(Arc::clone(&calls)));
    assert_eq!(
        contract.primary_role(SourcePath::from("web/package.json")),
        PrimaryFileRole::Configuration
    );
    assert_eq!(
        contract.primary_role(SourcePath::from("web/tsconfig.json")),
        PrimaryFileRole::Source
    );
    assert_eq!(calls.load(Ordering::Relaxed), 2);
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
    check_file_roles();
    let owned = request(&[("package.json", "{}")], vec![Relation::PackageDependency]);
    let counts = owned.with_request(|req| fake_resolve_counts(ManifestReadingFake, req));
    assert_eq!(counts, Ok((1, 0)));
}
