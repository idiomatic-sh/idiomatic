//! The `links` service's cases: where a specifier leads as TypeScript's resolution finds it, its file before its endings, its endings
//! before its `index`, an alias of `paths` before `baseUrl`, and a package of the repository or outside it is no file and no doubt.

use super::interface::ResolveLinks as _;
use super::service::LinksService;
use super::types::{
    Candidate, Cause, FilePlace, ImportOutcome, LinkResolver, Linked, TypeScriptImportLink,
    Unresolved,
};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::fact_notes::types::{Note, Specifier};
use crate::domain::packages::types::{
    AliasPattern, Containment, Declared, Directory, ManifestPath, Package, PackageSet, PathAlias,
    RepositoryPath,
};
use ryo_language::{ByteSpan, FileId, FilePath, ManifestInput};

/// A virtual manifest moves relative imports into the shared library.
struct LibraryRoot;
impl crate::domain::packages::interface::PackageLocations for LibraryRoot {
    fn directory<'a>(&self, _path: RepositoryPath<'a>) -> Directory<'a> {
        Directory("lib")
    }
    fn within(&self, _directory: Directory<'_>, _path: RepositoryPath<'_>) -> Containment {
        Containment::Inside
    }
}

/// Resolve an otherwise missing virtual module and number its source independently.
struct VirtualModule;
impl super::interface::Links for VirtualModule {
    type Resolver<
        I: ryo_language::Instruments,
        P: crate::domain::packages::interface::PackageLocations,
    > = LinkResolver<I, Self, P>;
    fn file_id(&self, _: FilePlace) -> FileId {
        FileId::from(41_u32)
    }
    fn normalized(&self, _: Directory<'_>, path: RepositoryPath<'_>) -> Option<Candidate> {
        (path.0 == "./virtual").then(|| Candidate("virtual-entry".into()))
    }
    fn probed(&self, _: &[FilePath], path: RepositoryPath<'_>) -> Option<FileId> {
        (path.0 == "virtual-entry").then(|| FileId::from(42_u32))
    }
    fn link_span(&self, link: &TypeScriptImportLink) -> ByteSpan {
        LinksService.link_span(link)
    }
    fn cause_of(&self, unresolved: &Unresolved) -> Cause {
        LinksService.cause_of(unresolved)
    }
    fn linked_in(&self, input: &ManifestInput<'_, Linked>) -> Linked {
        LinksService.linked_in(input)
    }
    fn packages_in<'a>(&self, input: &ManifestInput<'a, Linked>) -> &'a PackageSet {
        LinksService.packages_in(input)
    }
}

/// The files of the repository the cases import in, in the order of their paths.
const FILES: &[&str] = &[
    "base/tsconfig.json",
    "lib/b.ts",
    "lib/c/index.tsx",
    "src/a.ts",
    "src/a.vue",
    "src/m.mts",
    "src/tsconfig.json",
    "src/x/index.d.ts",
];

/// Expected outcome without non-const `FileId::from` in `const CASES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExpectedOutcome {
    /// Resolves to file index.
    File(u32),
    /// Unresolved repository import.
    Unresolved,
    /// External package import.
    Outside,
}

/// A specifier written in a file: the file, then the specifier.
type Input = (&'static str, &'static str);
type Value = ExpectedOutcome;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_relative_specifier_is_tried_with_each_ending"),
        word: Word::Succeeds,
        input: || ("src/x/y.ts", "../a"),
        expect: Expect::Value(ExpectedOutcome::File(3)),
    },
    Case {
        name: CaseName("a_specifier_that_names_a_file_is_it"),
        word: Word::Succeeds,
        input: || ("src/b.ts", "./a.vue"),
        expect: Expect::Value(ExpectedOutcome::File(4)),
    },
    Case {
        name: CaseName("a_javascript_ending_names_the_typescript_file"),
        word: Word::Succeeds,
        input: || ("src/b.ts", "./m.mjs"),
        expect: Expect::Value(ExpectedOutcome::File(5)),
    },
    Case {
        name: CaseName("a_directory_is_its_index"),
        word: Word::Succeeds,
        input: || ("src/b.ts", "./x"),
        expect: Expect::Value(ExpectedOutcome::File(7)),
    },
    Case {
        name: CaseName("base_url_resolves_without_any_paths_aliases"),
        word: Word::Succeeds,
        input: || ("plain/read.ts", "lib/b"),
        expect: Expect::Value(ExpectedOutcome::File(1)),
    },
    Case {
        name: CaseName("unrelated_paths_do_not_leak_into_a_base_only_configuration"),
        word: Word::Succeeds,
        input: || ("plain/read.ts", "@lib/c"),
        expect: Expect::Value(ExpectedOutcome::Outside),
    },
    Case {
        name: CaseName("an_alias_of_an_extended_configuration_holds"),
        word: Word::Succeeds,
        input: || ("src/b.ts", "@lib/c"),
        expect: Expect::Value(ExpectedOutcome::File(2)),
    },
    Case {
        name: CaseName("a_path_from_the_base_url_is_a_file"),
        word: Word::Succeeds,
        input: || ("src/b.ts", "lib/b"),
        expect: Expect::Value(ExpectedOutcome::File(1)),
    },
    Case {
        name: CaseName("an_alias_that_maps_to_no_file_is_unresolved"),
        word: Word::Succeeds,
        input: || ("src/b.ts", "@lib/none"),
        expect: Expect::Value(ExpectedOutcome::Unresolved),
    },
    Case {
        name: CaseName("a_relative_specifier_that_names_no_file_is_unresolved"),
        word: Word::Succeeds,
        input: || ("src/b.ts", "./none"),
        expect: Expect::Value(ExpectedOutcome::Unresolved),
    },
    Case {
        name: CaseName("a_relative_specifier_above_the_root_is_unresolved"),
        word: Word::Succeeds,
        input: || ("src/b.ts", "../../a"),
        expect: Expect::Value(ExpectedOutcome::Unresolved),
    },
    Case {
        name: CaseName("an_import_of_the_package_s_own_imports_is_unresolved"),
        word: Word::Succeeds,
        input: || ("src/b.ts", "#internal"),
        expect: Expect::Value(ExpectedOutcome::Unresolved),
    },
    Case {
        name: CaseName("a_package_is_outside_the_links"),
        word: Word::Succeeds,
        input: || ("src/b.ts", "react"),
        expect: Expect::Value(ExpectedOutcome::Outside),
    },
    Case {
        name: CaseName("a_file_no_configuration_holds_reads_no_alias"),
        word: Word::Succeeds,
        input: || ("b.ts", "@lib/c"),
        expect: Expect::Value(ExpectedOutcome::Outside),
    },
];

/// The configurations: `src/tsconfig.json` extends `base/tsconfig.json`, whose `paths` alias `@lib/*` and whose `baseUrl` is the root.
fn packages() -> PackageSet {
    PackageSet {
        entries: vec![
            Package {
                manifest: ManifestPath("plain/tsconfig.json".into()),
                declared: Declared {
                    base_url: Some(ManifestPath("".into())),
                    ..Declared::default()
                },
            },
            Package {
                manifest: ManifestPath("base/tsconfig.json".into()),
                declared: Declared {
                    base_url: Some(ManifestPath("".into())),
                    aliases: vec![PathAlias {
                        pattern: AliasPattern("@lib/*".into()),
                        targets: vec![ManifestPath("lib/*".into())],
                    }],
                    ..Declared::default()
                },
            },
            Package {
                manifest: ManifestPath("src/tsconfig.json".into()),
                declared: Declared {
                    extends: vec![ManifestPath("base/tsconfig.json".into())],
                    ..Declared::default()
                },
            },
        ],
        refused: Vec::new(),
    }
}

fn subject((path, specifier): Input) -> Value {
    let files: Vec<FilePath> = FILES
        .iter()
        .map(|each| FilePath::from((*each).to_owned()))
        .collect();
    let resolver = LinkResolver {
        instruments: crate::fixtures::contract::QuietKit,
        links: LinksService,
        packages: crate::domain::packages::service::PackagesService,
    };
    match resolver.outcome(
        &files,
        &packages(),
        RepositoryPath(path),
        &Specifier(specifier.into()),
    ) {
        ImportOutcome::File(file) => {
            ExpectedOutcome::File(u32::from(FileId::from(u32::from(file))))
        }
        ImportOutcome::Unresolved => ExpectedOutcome::Unresolved,
        ImportOutcome::Outside => ExpectedOutcome::Outside,
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));

    let relocated = LinkResolver {
        instruments: crate::fixtures::contract::QuietKit,
        links: LinksService,
        packages: LibraryRoot,
    };
    assert_eq!(
        relocated.outcome(
            &[FilePath::from("lib/b.ts".to_owned())],
            &PackageSet::default(),
            RepositoryPath("src/a.ts"),
            &Specifier("./b".into()),
        ),
        ImportOutcome::File(FileId::from(0_u32))
    );

    // Only the file with a decoded note counts as analyzed, even when it has no imports.
    let files = [
        FilePath::from("missing.ts".to_owned()),
        FilePath::from("empty.ts".to_owned()),
    ];
    let resolver = LinkResolver {
        instruments: crate::fixtures::contract::QuietKit,
        links: LinksService,
        packages: crate::domain::packages::service::PackagesService,
    };
    let found = resolver.linked(
        &files,
        &[None, Some(Note::default())],
        PackageSet::default(),
    );
    assert_eq!(found.analyzed, [FileId::from(1_u32)]);
    assert_eq!(found.dependencies, []);
    assert_eq!(found.unresolved, []);

    let custom = LinkResolver {
        instruments: crate::fixtures::contract::QuietKit,
        links: VirtualModule,
        packages: crate::domain::packages::service::PackagesService,
    };
    assert_eq!(
        custom.outcome(
            &files,
            &PackageSet::default(),
            RepositoryPath("empty.ts"),
            &Specifier("./virtual".into())
        ),
        ImportOutcome::File(FileId::from(42_u32))
    );
    let alternate = custom.linked(
        &files,
        &[None, Some(Note::default())],
        PackageSet::default(),
    );
    assert_eq!(alternate.analyzed, [FileId::from(41_u32)]);
}
