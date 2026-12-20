//! The `links` service's cases, on values alone: facts of files go in, and the links between the files come out.
use super::types::{FileExaminations, LinkRun, Linked, PackageModuleTrees, SourceDependencyLink};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::dependencies::types::{ExternCrate, Externs};
use crate::domain::links::interface::LinksServicePort;
use crate::domain::module_tree::types::{
    Body, Cleanliness, Exposure, ModDeclaration, ModuleFacts, ModuleSegment, ModuleSpelling,
    TestGate, WrittenPathRef,
};
use crate::domain::package_index::interface::PackageIndexServicePort as PackageIndex;
use crate::domain::package_index::types::{Index, IndexedProject, ListIndex, OwningPackage};
use crate::domain::paths::types::{RepoPath, Section};
use crate::domain::rust_targets::types::PackageTargetRoots;
use crate::fixtures::contract::QuietKit;
use ryo_language::DependencyKind;
use ryo_language::Offset;
use ryo_language::author::types::FilePath;

/// A scenario: a repository of files with their facts, and what to link.
pub(super) type Fixture = fn() -> Repository;
/// The links as `source -> target`, then the files analyzed, all by path.
pub(super) type Value = &'static str;
pub(super) type Failure = ();

/// The files of a repository, the crate roots Cargo declares by package directory, the outputs, and the facts of each source file.
/// `externs` are the libraries each package depends on, as `(package directory, name its code writes, library's package directory,
/// library root)`.
pub(super) struct Repository {
    files: Vec<&'static str>,
    roots: Vec<(&'static str, &'static str)>,
    outputs: Vec<&'static str>,
    facts: Vec<(&'static str, ModuleFacts)>,
    externs: Vec<(&'static str, &'static str, &'static str, &'static str)>,
}

pub(super) fn declares(names: &[&str]) -> Vec<ModDeclaration> {
    names
        .iter()
        .map(|name| ModDeclaration {
            gate: TestGate::Always,
            reach: Exposure::Dependents,
            around: Vec::new(),
            name: ModuleSegment((*name).into()),
            body: Body::File,
            path: Section::Absent,
        })
        .collect()
}

pub(super) fn writes(segments: &[&str]) -> WrittenPathRef {
    WrittenPathRef {
        segments: segments
            .iter()
            .map(|each| ModuleSegment((*each).into()))
            .collect(),
        enclosing: Vec::new(),
        start: Offset::from(1),
        end: Offset::from(2),
        text: ModuleSpelling(segments.join("::").into()),
        bound: None,
        scope: None,
    }
}

pub(super) fn facts(declared: Vec<ModDeclaration>, written: Vec<WrittenPathRef>) -> ModuleFacts {
    ModuleFacts {
        clean: Cleanliness::Clean,
        declared,
        written,
    }
}

/// A package `p` rooted at `p/src/lib.rs`.
pub(super) fn package(
    files: Vec<&'static str>,
    facts: Vec<(&'static str, ModuleFacts)>,
) -> Repository {
    Repository {
        files,
        roots: vec![("p", "p/src/lib.rs")],
        outputs: Vec::new(),
        facts,
        externs: Vec::new(),
    }
}

fn a_path_from_the_crate_root() -> Repository {
    package(
        vec!["p/Cargo.toml", "p/src/b.rs", "p/src/c.rs", "p/src/lib.rs"],
        vec![
            ("p/src/lib.rs", facts(declares(&["b", "c"]), Vec::new())),
            (
                "p/src/b.rs",
                facts(Vec::new(), vec![writes(&["crate", "c", "thing"])]),
            ),
            ("p/src/c.rs", facts(Vec::new(), Vec::new())),
        ],
    )
}

fn a_child_named_bare() -> Repository {
    package(
        vec!["p/Cargo.toml", "p/src/b.rs", "p/src/lib.rs"],
        vec![
            (
                "p/src/lib.rs",
                facts(declares(&["b"]), vec![writes(&["b", "f"])]),
            ),
            ("p/src/b.rs", facts(Vec::new(), Vec::new())),
        ],
    )
}

fn a_path_from_the_module_above() -> Repository {
    package(
        vec![
            "p/Cargo.toml",
            "p/src/a.rs",
            "p/src/a/b.rs",
            "p/src/lib.rs",
            "p/src/s.rs",
        ],
        vec![
            ("p/src/lib.rs", facts(declares(&["a", "s"]), Vec::new())),
            ("p/src/a.rs", facts(declares(&["b"]), Vec::new())),
            (
                "p/src/a/b.rs",
                facts(Vec::new(), vec![writes(&["super", "super", "s", "x"])]),
            ),
            ("p/src/s.rs", facts(Vec::new(), Vec::new())),
        ],
    )
}

fn a_file_no_crate_root_declares_is_not_analyzed() -> Repository {
    package(
        vec!["p/Cargo.toml", "p/src/lib.rs", "p/src/orphan.rs"],
        vec![
            ("p/src/lib.rs", facts(Vec::new(), Vec::new())),
            (
                "p/src/orphan.rs",
                facts(Vec::new(), vec![writes(&["crate", "x"])]),
            ),
        ],
    )
}

fn a_file_with_a_syntax_error_is_not_analyzed() -> Repository {
    let mut broken = facts(Vec::new(), Vec::new());
    broken.clean = Cleanliness::Broken;
    package(
        vec!["p/Cargo.toml", "p/src/b.rs", "p/src/lib.rs"],
        vec![
            ("p/src/lib.rs", facts(declares(&["b"]), Vec::new())),
            ("p/src/b.rs", broken),
        ],
    )
}

fn a_path_into_its_own_file_is_no_dependency() -> Repository {
    package(
        vec!["p/Cargo.toml", "p/src/b.rs", "p/src/lib.rs"],
        vec![
            ("p/src/lib.rs", facts(declares(&["b"]), Vec::new())),
            (
                "p/src/b.rs",
                facts(Vec::new(), vec![writes(&["crate", "b", "x"])]),
            ),
        ],
    )
}

fn files_in_an_output_directory_belong_to_no_package() -> Repository {
    let mut made = a_path_from_the_crate_root();
    made.files.push("p/target/debug/build/gen.rs");
    made.outputs.push("p/target");
    made.facts.push((
        "p/target/debug/build/gen.rs",
        facts(Vec::new(), vec![writes(&["crate", "x"])]),
    ));
    made
}

/// The production worker and its substitution control.
#[derive(Clone, Copy)]
enum Scenario {
    /// Original project fixtures.
    Original(Fixture),
    /// Swap one project collaborator and compare outcomes.
    Injected,
}

/// Case input for the worker fixtures and substitution control.
type Input = Scenario;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("file_placement_uses_the_selected_ownership_index"),
        word: Word::Succeeds,
        input: || Scenario::Injected,
        expect: Expect::Value("selected"),
    },
    Case {
        name: CaseName("a_path_from_the_crate_root_names_the_file_of_the_module"),
        word: Word::Succeeds,
        input: || Scenario::Original(a_path_from_the_crate_root),
        expect: Expect::Value("p/src/b.rs -> p/src/c.rs | p/src/b.rs p/src/c.rs p/src/lib.rs"),
    },
    Case {
        name: CaseName("a_child_named_bare_is_the_file_of_the_child"),
        word: Word::Succeeds,
        input: || Scenario::Original(a_child_named_bare),
        expect: Expect::Value("p/src/lib.rs -> p/src/b.rs | p/src/b.rs p/src/lib.rs"),
    },
    Case {
        name: CaseName("super_goes_to_the_module_above"),
        word: Word::Succeeds,
        input: || Scenario::Original(a_path_from_the_module_above),
        expect: Expect::Value(
            "p/src/a/b.rs -> p/src/s.rs | p/src/a.rs p/src/a/b.rs p/src/lib.rs p/src/s.rs",
        ),
    },
    Case {
        name: CaseName("a_file_no_crate_root_declares_is_not_analyzed"),
        word: Word::Succeeds,
        input: || Scenario::Original(a_file_no_crate_root_declares_is_not_analyzed),
        expect: Expect::Value(" | p/src/lib.rs"),
    },
    Case {
        name: CaseName("a_file_with_a_syntax_error_is_not_analyzed"),
        word: Word::Succeeds,
        input: || Scenario::Original(a_file_with_a_syntax_error_is_not_analyzed),
        expect: Expect::Value(" | p/src/lib.rs"),
    },
    Case {
        name: CaseName("a_path_into_its_own_file_is_no_dependency"),
        word: Word::Succeeds,
        input: || Scenario::Original(a_path_into_its_own_file_is_no_dependency),
        expect: Expect::Value(" | p/src/b.rs p/src/lib.rs"),
    },
    Case {
        name: CaseName("files_in_an_output_directory_belong_to_no_package"),
        word: Word::Succeeds,
        input: || Scenario::Original(files_in_an_output_directory_belong_to_no_package),
        expect: Expect::Value("p/src/b.rs -> p/src/c.rs | p/src/b.rs p/src/c.rs p/src/lib.rs"),
    },
];

pub(super) fn subject(made: Fixture) -> Value {
    let made = made();
    let files: Vec<FilePath> = made
        .files
        .iter()
        .map(|each| FilePath::from((*each).to_owned()))
        .collect();
    let mut roots = PackageTargetRoots::default();
    for (package, root) in &made.roots {
        roots
            .entry(RepoPath((*package).into()))
            .or_default()
            .extend([RepoPath((*root).into())]);
    }
    let outputs: Vec<RepoPath> = made
        .outputs
        .iter()
        .map(|each| RepoPath((*each).into()))
        .collect();
    let mut known: Vec<Option<ModuleFacts>> = vec![None; files.len()];
    for (path, each) in made.facts {
        if let Ok(place) = files.binary_search_by(|file| file.as_ref().cmp(path)) {
            known[place] = Some(each);
        }
    }
    let mut externs = Externs::default();
    for (package, name, directory, root) in made.externs {
        externs
            .by_package
            .entry(RepoPath(package.into()))
            .or_default()
            .entry(ModuleSegment(name.into()))
            .or_default()
            .push(ExternCrate {
                directory: RepoPath(directory.into()),
                root: RepoPath(root.into()),
                kind: DependencyKind::Normal,
            });
    }
    let linked = link(&files, &roots, &outputs, &known, &externs);
    let links: Vec<String> = linked
        .dependencies
        .iter()
        .map(|SourceDependencyLink { source, target, .. }| {
            format!(
                "{} -> {}",
                files[source.0].as_ref(),
                files[target.0].as_ref()
            )
        })
        .collect();
    let analyzed: Vec<&str> = linked
        .analyzed
        .iter()
        .map(|place| files[place.0].as_ref())
        .collect();
    // The answer is leaked: a case compares it with text that lives for the whole run.
    let gaps = if linked.gaps.is_empty() {
        String::new()
    } else {
        format!(
            " | {}",
            linked
                .gaps
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<String>>()
                .join("; ")
        )
    };
    Box::leak(format!("{} | {}{gaps}", links.join(", "), analyzed.join(" ")).into_boxed_str())
}

fn check(service: &impl LinksServicePort) {
    assert_eq!(service.gaps_in(&PackageModuleTrees::default()).len(), 0);
}

#[test]
fn succeeds() {
    let service = crate::factory::link_merger(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| {
        Ok(match input {
            Scenario::Original(fixture) => subject(fixture),
            Scenario::Injected => file_placement_uses_the_selected_ownership_index(),
        })
    });
}

/// Links the files one after the other: the same pieces the `project` contract spreads over the machine.
fn link(
    files: &[FilePath],
    roots: &PackageTargetRoots,
    outputs: &[RepoPath],
    facts: &[Option<ModuleFacts>],
    externs: &Externs,
) -> Linked {
    let IndexedProject {
        kept,
        owners: packages,
    } = crate::factory::package_index(QuietKit).build(files, outputs, roots);
    let run = LinkRun {
        kept: &kept,
        files,
        facts,
    };
    let merger = crate::factory::link_merger(QuietKit);
    let trees: PackageModuleTrees = packages
        .directories
        .iter()
        .map(|package| {
            let drawn = merger.draw(run, package);
            (drawn.directory, drawn.trees)
        })
        .collect();
    let examined = FileExaminations(
        files
            .iter()
            .enumerate()
            .map(|(place, file)| {
                merger.examine(run, &packages, &trees, externs, ListIndex(place), file)
            })
            .collect(),
    );
    merger.merged(run, merger.gaps_in(&trees), examined)
}

#[cfg(test)]
mod aliases;
#[cfg(test)]
mod external;

/// Ownership replacement for the file placement pass.
struct NoOwner;

impl PackageIndex for NoOwner {
    fn build(
        &self,
        files: &[FilePath],
        outputs: &[RepoPath],
        roots: &PackageTargetRoots,
    ) -> IndexedProject {
        crate::factory::package_index(QuietKit).build(files, outputs, roots)
    }
    fn package_of<'a>(&self, _: &'a Index, _: &RepoPath) -> OwningPackage<'a> {
        OwningPackage::Outside
    }
}

fn file_placement_uses_the_selected_ownership_index() -> Value {
    let files = ["p/Cargo.toml", "p/src/lib.rs"].map(|name| FilePath::from(name.to_owned()));
    let indexed = || {
        crate::factory::package_index(QuietKit).build(&files, &[], &PackageTargetRoots::default())
    };
    let worker = crate::factory::link_merger(QuietKit);
    let baseline = worker.packaged_in(&files, indexed());
    assert_eq!(baseline.len(), 2);
    let swapped = super::factory::new(
        crate::domain::paths::factory::new(QuietKit),
        crate::factory::dependency_batch(QuietKit),
        NoOwner,
        crate::domain::module_tree::factory::new(
            crate::domain::paths::factory::new(QuietKit),
            QuietKit,
        ),
        crate::domain::fact_notes::factory::new(QuietKit),
        QuietKit,
    );
    let changed = swapped.packaged_in(&files, indexed());
    assert_eq!(changed.len(), 0);
    "selected"
}
