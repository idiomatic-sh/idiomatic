//! The `module_tree` service's cases, on values alone.

use crate::domain::module_tree::interface::ModuleTree as _;
use crate::domain::module_tree::service::ModuleTreeService;
use std::collections::{BTreeMap, BTreeSet};

use super::types::{
    Body, Cleanliness, EnclosingBlock, ModDeclaration, ModuleFacts, ModuleSegment, ModuleSpelling,
    WrittenPathRef,
};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::paths::types::RepoPath;
use crate::domain::paths::types::Section;
use crate::domain::rust_targets::types::WrittenPath;
use ryo_language::Offset;

/// A scenario: a repository of files with their facts, and the crate to draw the tree of.
type Fixture = fn() -> Repository;
/// The modules of the tree as `module=files`, then the gaps.
type Value = &'static str;
type Failure = ();

/// The files of a repository and the facts of each source file.
struct Repository {
    files: Vec<&'static str>,
    facts: Vec<(&'static str, ModuleFacts)>,
}

fn declares(names: &[&str]) -> Vec<ModDeclaration> {
    names
        .iter()
        .map(|name| ModDeclaration {
            gate: crate::domain::module_tree::types::TestGate::Always,
            reach: crate::domain::module_tree::types::Exposure::Dependents,
            around: Vec::new(),
            name: ModuleSegment((*name).into()),
            body: Body::File,
            path: Section::Absent,
        })
        .collect()
}

fn writes(segments: &[&str]) -> WrittenPathRef {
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

fn facts(declared: Vec<ModDeclaration>, written: Vec<WrittenPathRef>) -> ModuleFacts {
    ModuleFacts {
        clean: Cleanliness::Clean,
        declared,
        written,
    }
}

/// A package `p` rooted at `p/src/lib.rs`.
fn package(files: Vec<&'static str>, facts: Vec<(&'static str, ModuleFacts)>) -> Repository {
    Repository { files, facts }
}

fn a_module_file_owns_its_directory() -> Repository {
    package(
        vec![
            "p/Cargo.toml",
            "p/src/lib.rs",
            "p/src/net/mod.rs",
            "p/src/net/tcp.rs",
        ],
        vec![
            (
                "p/src/lib.rs",
                facts(declares(&["net"]), vec![writes(&["net", "tcp", "open"])]),
            ),
            ("p/src/net/mod.rs", facts(declares(&["tcp"]), Vec::new())),
            ("p/src/net/tcp.rs", facts(Vec::new(), Vec::new())),
        ],
    )
}

fn a_path_attribute_names_the_file() -> Repository {
    let mut declared = declares(&["elsewhere"]);
    declared[0].path = Section::Present(WrittenPath("../shared/x.rs".into()));
    package(
        vec!["p/Cargo.toml", "p/shared/x.rs", "p/src/lib.rs"],
        vec![
            (
                "p/src/lib.rs",
                facts(declared, vec![writes(&["elsewhere", "f"])]),
            ),
            ("p/shared/x.rs", facts(Vec::new(), Vec::new())),
        ],
    )
}

fn an_inline_block_has_its_children_in_a_directory_of_its_name() -> Repository {
    let inside = vec![ModDeclaration {
        gate: crate::domain::module_tree::types::TestGate::Always,
        reach: crate::domain::module_tree::types::Exposure::Dependents,
        around: vec![EnclosingBlock {
            name: ModuleSegment("outer".into()),
            path: Section::Absent,
        }],
        name: ModuleSegment("leaf".into()),
        body: Body::File,
        path: Section::Absent,
    }];
    let mut declared = vec![ModDeclaration {
        gate: crate::domain::module_tree::types::TestGate::Always,
        reach: crate::domain::module_tree::types::Exposure::Dependents,
        around: Vec::new(),
        name: ModuleSegment("outer".into()),
        body: Body::Inline,
        path: Section::Absent,
    }];
    declared.extend(inside);
    package(
        vec!["p/Cargo.toml", "p/src/lib.rs", "p/src/outer/leaf.rs"],
        vec![
            (
                "p/src/lib.rs",
                facts(declared, vec![writes(&["outer", "leaf", "g"])]),
            ),
            ("p/src/outer/leaf.rs", facts(Vec::new(), Vec::new())),
        ],
    )
}

fn a_module_with_no_file() -> Repository {
    package(
        vec!["p/Cargo.toml", "p/src/lib.rs"],
        vec![("p/src/lib.rs", facts(declares(&["b"]), Vec::new()))],
    )
}

fn a_module_with_two_files() -> Repository {
    package(
        vec![
            "p/Cargo.toml",
            "p/src/b.rs",
            "p/src/b/mod.rs",
            "p/src/lib.rs",
        ],
        vec![
            ("p/src/lib.rs", facts(declares(&["b"]), Vec::new())),
            ("p/src/b.rs", facts(Vec::new(), Vec::new())),
            ("p/src/b/mod.rs", facts(Vec::new(), Vec::new())),
        ],
    )
}

fn a_module_loaded_in_a_cycle() -> Repository {
    let mut declared = declares(&["again"]);
    declared[0].path = Section::Present(WrittenPath("lib.rs".into()));
    package(
        vec!["p/Cargo.toml", "p/src/lib.rs"],
        vec![("p/src/lib.rs", facts(declared, Vec::new()))],
    )
}

/// The rows of this part's cases.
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
        name: CaseName("directory_lookup_uses_the_module_workers_paths"),
        word: Word::Succeeds,
        input: || Scenario::Injected,
        expect: Expect::Value("selected"),
    },
    Case {
        name: CaseName("a_module_file_owns_its_directory"),
        word: Word::Succeeds,
        input: || Scenario::Original(a_module_file_owns_its_directory),
        expect: Expect::Value("crate=p/src/lib.rs net=p/src/net/mod.rs net::tcp=p/src/net/tcp.rs"),
    },
    Case {
        name: CaseName("a_path_attribute_names_the_file_of_the_module"),
        word: Word::Succeeds,
        input: || Scenario::Original(a_path_attribute_names_the_file),
        expect: Expect::Value("crate=p/src/lib.rs elsewhere=p/shared/x.rs"),
    },
    Case {
        name: CaseName("an_inline_block_has_its_children_in_a_directory_of_its_name"),
        word: Word::Succeeds,
        input: || Scenario::Original(an_inline_block_has_its_children_in_a_directory_of_its_name),
        expect: Expect::Value(
            "crate=p/src/lib.rs outer=p/src/lib.rs outer::leaf=p/src/outer/leaf.rs",
        ),
    },
    Case {
        name: CaseName("a_module_with_no_file_is_a_gap_in_the_tree"),
        word: Word::Succeeds,
        input: || Scenario::Original(a_module_with_no_file),
        expect: Expect::Value(
            "crate=p/src/lib.rs | p/src/lib.rs declares module `b` with no source files",
        ),
    },
    Case {
        name: CaseName("a_module_with_two_files_is_a_gap_in_the_tree"),
        word: Word::Succeeds,
        input: || Scenario::Original(a_module_with_two_files),
        expect: Expect::Value(
            "crate=p/src/lib.rs | p/src/lib.rs declares module `b` with two source files",
        ),
    },
    Case {
        name: CaseName("a_module_loaded_in_a_cycle_is_a_gap_in_the_tree"),
        word: Word::Succeeds,
        input: || Scenario::Original(a_module_loaded_in_a_cycle),
        expect: Expect::Value(
            "crate=p/src/lib.rs again=p/src/lib.rs | p/src/lib.rs declares module `again` as p/src/lib.rs, which is already being loaded",
        ),
    },
];

fn subject(made: Fixture) -> Value {
    let made = made();
    let files: BTreeSet<RepoPath> = made
        .files
        .iter()
        .map(|each| RepoPath((*each).into()))
        .collect();
    let facts: BTreeMap<RepoPath, ModuleFacts> = made
        .facts
        .into_iter()
        .map(|(path, each)| (RepoPath(path.into()), each))
        .collect();
    let drawn = ModuleTreeService::new(
        crate::domain::paths::service::PathsService,
        crate::fixtures::contract::QuietKit,
    )
    .tree(
        &files,
        &RepoPath("p".into()),
        &RepoPath("p/src/lib.rs".into()),
        &|path| facts.get(path),
    );
    let modules: Vec<String> = drawn
        .modules
        .iter()
        .map(|(module, owners)| {
            let name = if module.is_empty() {
                "crate".to_owned()
            } else {
                module
                    .iter()
                    .map(|each| &**each)
                    .collect::<Vec<_>>()
                    .join("::")
            };
            let owners: Vec<&str> = owners.iter().map(|owner| &*owner.0).collect();
            format!("{name}={}", owners.join(","))
        })
        .collect();
    let gaps: Vec<String> = drawn.gaps.iter().map(ToString::to_string).collect();
    let shown = if gaps.is_empty() {
        modules.join(" ")
    } else {
        format!("{} | {}", modules.join(" "), gaps.join("; "))
    };
    // The answer is leaked: a case compares it with text that lives for the whole run.
    Box::leak(shown.into_boxed_str())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| {
        Ok(match input {
            Scenario::Original(fixture) => subject(fixture),
            Scenario::Injected => directory_lookup_uses_the_module_workers_paths(),
        })
    });
}

/// Retain the repository layout but deny resolution of relative module paths.
struct NoModules(crate::domain::paths::service::PathsService);

use crate::domain::paths::types::{
    Asked, Entry, EntryName, Height, Lying, Ownership, Relative, Settlement,
};
impl crate::domain::paths::interface::Paths for NoModules {
    type Selector<I: ryo_language::Instruments> = crate::domain::paths::types::ProjectSelector<I>;
    fn present<T>(&self, section: Section<T>) -> Option<T> {
        self.0.present(section)
    }

    fn directory_of(&self, path: &RepoPath) -> RepoPath {
        self.0.directory_of(path)
    }

    fn name_of(&self, path: &RepoPath) -> EntryName {
        self.0.name_of(path)
    }

    fn join(&self, directory: &RepoPath, relative: &Relative) -> Option<RepoPath> {
        self.0.join(directory, relative)
    }

    fn written(&self, directory: &RepoPath, relative: &Relative) -> RepoPath {
        self.0.written(directory, relative)
    }

    fn manifest_in(&self, directory: &RepoPath) -> RepoPath {
        self.0.manifest_in(directory)
    }

    fn within(&self, path: &RepoPath, directory: &RepoPath) -> Lying {
        self.0.within(path, directory)
    }

    fn stem(&self, file: &RepoPath) -> EntryName {
        self.0.stem(file)
    }

    fn owns_directory(&self, file: &RepoPath) -> Ownership {
        self.0.owns_directory(file)
    }

    fn lexical_join(&self, _: &RepoPath, _: &Relative) -> Option<RepoPath> {
        None
    }

    fn found_above(&self, directory: &RepoPath, height: Height, name: &EntryName) -> RepoPath {
        self.0.found_above(directory, height, name)
    }

    fn told<K, V>(&self, asked: &mut Asked<K, V>, key: &K, pending: impl FnOnce() -> V) -> V
    where
        K: Ord + Clone,
        V: Clone,
    {
        self.0.told(asked, key, pending)
    }

    fn settlement_of<K, V>(&self, asked: &Asked<K, V>) -> Settlement
    where
        K: Ord,
    {
        self.0.settlement_of(asked)
    }

    fn entries_among(
        &self,
        files: &[ryo_language::FilePath],
        supplied: &[ryo_language::ManifestFile],
        directory: &RepoPath,
    ) -> Vec<Entry> {
        self.0.entries_among(files, supplied, directory)
    }

    fn fulfil<K, V>(&self, asked: &mut Asked<K, V>, answer: impl FnMut(&K) -> V)
    where
        K: Ord,
    {
        self.0.fulfil(asked, answer);
    }
}

fn directory_lookup_uses_the_module_workers_paths() -> Value {
    use crate::fixtures::contract::QuietKit;
    let ordinary = crate::domain::paths::service::PathsService;
    let root = RepoPath("p/src/lib.rs".into());
    let child = RepoPath("p/src/leaf.rs".into());
    let files = BTreeSet::from([root.clone(), child.clone()]);
    let package = RepoPath("p".into());
    let known = facts(declares(&["leaf"]), Vec::new());
    let lookup = |file: &RepoPath| (file == &root).then_some(&known);
    let complete =
        ModuleTreeService::new(ordinary, QuietKit).tree(&files, &package, &root, &lookup);
    let missing = ModuleTreeService::new(NoModules(ordinary), QuietKit)
        .tree(&files, &package, &root, &lookup);
    assert!(complete.files.contains_key(&child));
    assert!(!missing.files.contains_key(&child));
    assert_eq!(missing.gaps.len(), 1);
    "selected"
}
