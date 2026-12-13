//! What the `project` contract promises: the manifests of a repository become the rows of
//! `package_dependency` and `workspace_member`, from what the files hold; no manifest, no rows;
//! a manifest that cannot be read is refused and gives no row.

use super::fixtures::two_roots;
use crate::cases::{Case, CaseName, Expect, Matched, Word, run, selects};
use crate::fixtures::contract::{
    Collect, Reading, read_project, want_file, want_name, want_span, written,
};
use crate::fixtures::project::{
    A_ALONE, A_DEPENDS_ON_B, A_DEPENDS_ON_PATCHED_B, REFUSED, TWO_MEMBERS, Wrote, held_manifest,
    linked, manifest, nothing, patched, use_case, with_request, workspace,
};
use crate::fixtures::reading::SHOWN;

/// What a row gives the contract: what its port would report, and the manifests of the repository.
#[derive(Clone, Copy)]
enum Given {
    /// A repository with no manifest.
    Nothing,
    /// A workspace of two members, one depending on the other.
    Workspace,
    /// A workspace of two members, one depending on the other by a version the workspace's `[patch]` puts in its directory.
    Patched,
    /// A manifest that cannot be read.
    Refused,
    /// Manifests of another language only.
    OtherManifests,
    /// A workspace of one package whose files link to one another, and the relations that say so are asked for.
    Linked,
    /// The same, and they are not asked for.
    LinkedButNotAsked,
    /// The same, asked for, with bytes that hold no note in place of the notes of one file.
    LinkedFromAnUnreadableNote,
    /// A manifest the run supplies that is not on disk.
    SuppliedNotOnDisk,
    /// A manifest the run supplies whose text differs from the one on disk, which cannot be read.
    SuppliedDiffersFromDisk,
    /// One contract, built once, serving the repositories of two roots.
    TwoRoots,
    /// A workspace with an invalid member glob pattern (`crates/[x`) is refused instead of silently matching nothing.
    InvalidWorkspaceGlob,
    /// An unparsable `.cargo/config.toml` on disk is surfaced in `resolved.refused`.
    UnparsableCargoConfig,
    /// Legacy config in the parent sets the output directory and shadows malformed modern config.
    ParentTargetDirectory,
}

/// Trace only row-time operations. Project resolution also needs the link policy.
#[derive(Clone)]
struct TracedRows {
    /// Keep the usual row representation.
    readers: crate::CargoRows<crate::fixtures::contract::QuietKit>,
    /// Number of manifest field accesses after resolution.
    names: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}
impl crate::domain::manifests::interface::RowReaders for TracedRows {
    fn links(&self) -> &impl crate::domain::links::interface::Links {
        &self.readers.links
    }
    fn dependencies(&self) -> &impl crate::domain::dependencies::interface::Dependencies {
        &self.readers.dependencies
    }
    fn packages(&self) -> &impl crate::domain::packages::interface::Packages {
        let _previous = self
            .names
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        &self.readers.packages
    }
}

/// The generated source-dependency item must get the chosen name interner from resolution.
fn verify_row_readers(input: &PreparedCase) -> Result<(), Failure> {
    use crate::fixtures::contract::QuietKit;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let names = Arc::new(AtomicUsize::new(0));
    let rows = TracedRows {
        readers: crate::cargo_rows(QuietKit),
        names: Arc::clone(&names),
    };
    let project = super::use_case::ProjectContract::new(
        crate::fixtures::project::project_ports_with_rows(input.held.clone(), rows),
        crate::domain::link_state::service::LinkStateService::new(QuietKit),
    );
    let linked = ryo_language::LinkedProject::new(project, QuietKit);
    let mut out = Collect::default();
    let relation = ryo_language::Relation::SourceDependency;
    let _resolved = with_request(
        &input.manifests,
        &input.notes,
        &input.files,
        relation,
        |request| {
            read_project(
                &linked,
                request,
                &mut ryo_language::Symbols::default(),
                &mut out,
            )
        },
    )?;
    assert_eq!(
        out.by_relation
            .get(&relation)
            .expect("one source dependency")
            .len(),
        1
    );
    assert_eq!(names.load(Ordering::Relaxed), 1);
    Ok(())
}

/// What a row of the cases is given.
type Input = Given;
/// What the contract wrote, relation by relation, for the relations asked of it.
type Value = &'static [Wrote];
/// Project error type.
type Failure = ryo_language::ProjectError;

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("language_without_manifests_gives_an_empty_report"),
        word: Word::Succeeds,
        input: || Given::Nothing,
        expect: Expect::Value(&[
            nothing(ryo_language::Relation::PackageDependency),
            nothing(ryo_language::Relation::WorkspaceMember),
        ]),
    },
    Case {
        name: CaseName("manifests_of_another_language_are_not_asked_about"),
        word: Word::Succeeds,
        input: || Given::OtherManifests,
        expect: Expect::Value(&[
            nothing(ryo_language::Relation::PackageDependency),
            nothing(ryo_language::Relation::WorkspaceMember),
        ]),
    },
    Case {
        name: CaseName("a_workspace_gives_a_row_for_each_member_and_each_dependency"),
        word: Word::Succeeds,
        input: || Given::Workspace,
        expect: Expect::Value(&[A_DEPENDS_ON_B, TWO_MEMBERS]),
    },
    Case {
        name: CaseName("a_dependency_by_version_the_workspace_patches_to_a_member_is_a_row"),
        word: Word::Succeeds,
        input: || Given::Patched,
        expect: Expect::Value(&[A_DEPENDS_ON_PATCHED_B, TWO_MEMBERS]),
    },
    Case {
        name: CaseName(
            "the_files_of_a_package_that_link_give_a_dependency_and_a_row_for_each_file_examined",
        ),
        word: Word::Succeeds,
        input: || Given::Linked,
        expect: Expect::Value(&[
            A_DEPENDS_ON_B,
            TWO_MEMBERS,
            Wrote {
                relation: ryo_language::Relation::SourceDependency,
                reading: Reading {
                    rows: &[&[
                        want_file("a/src/b.rs"),
                        want_file("a/src/c.rs"),
                        want_span((1, 5), (1, 21)),
                        want_name("crate::c::thing"),
                    ]],
                    causes: &[],
                },
            },
            Wrote {
                relation: ryo_language::Relation::AnalyzedSource,
                reading: Reading {
                    rows: &[
                        &[want_file("a/src/b.rs")],
                        &[want_file("a/src/c.rs")],
                        &[want_file("a/src/lib.rs")],
                    ],
                    causes: &[],
                },
            },
        ]),
    },
    Case {
        name: CaseName("bytes_that_hold_no_note_refuse_the_links_and_lose_no_file_without_a_word"),
        word: Word::Refuses,
        input: || Given::LinkedFromAnUnreadableNote,
        expect: Expect::Refusal(|error| {
            selects(Matched(matches!(
                error,
                ryo_language::ProjectError::Context { .. }
            )))
        }),
    },
    Case {
        name: CaseName("the_files_are_not_read_when_no_relation_that_links_them_is_asked_for"),
        word: Word::Succeeds,
        input: || Given::LinkedButNotAsked,
        expect: Expect::Value(&[A_DEPENDS_ON_B, TWO_MEMBERS]),
    },
    Case {
        name: CaseName("a_manifest_the_run_supplies_is_read_though_it_is_not_on_disk"),
        word: Word::Succeeds,
        input: || Given::SuppliedNotOnDisk,
        expect: Expect::Value(&[nothing(ryo_language::Relation::PackageDependency), A_ALONE]),
    },
    Case {
        name: CaseName("the_text_the_run_supplies_is_read_in_place_of_the_text_on_disk"),
        word: Word::Succeeds,
        input: || Given::SuppliedDiffersFromDisk,
        expect: Expect::Value(&[nothing(ryo_language::Relation::PackageDependency), A_ALONE]),
    },
    Case {
        name: CaseName("one_contract_serves_the_repositories_of_two_roots"),
        word: Word::Succeeds,
        input: || Given::TwoRoots,
        expect: Expect::Value(&[
            Wrote {
                relation: ryo_language::Relation::WorkspaceMember,
                reading: Reading {
                    rows: &[&[want_file("Cargo.toml"), want_file("m/Cargo.toml")]],
                    causes: &[],
                },
            },
            Wrote {
                relation: ryo_language::Relation::WorkspaceMember,
                reading: Reading {
                    rows: &[&[want_file("Cargo.toml"), want_file("n/Cargo.toml")]],
                    causes: &[],
                },
            },
        ]),
    },
    Case {
        name: CaseName("a_manifest_that_cannot_be_read_is_refused_and_gives_no_row"),
        word: Word::Succeeds,
        input: || Given::Refused,
        expect: Expect::Value(REFUSED),
    },
    Case {
        name: CaseName("an_invalid_workspace_glob_is_refused_with_a_diagnostic"),
        word: Word::Succeeds,
        input: || Given::InvalidWorkspaceGlob,
        expect: Expect::Value(&[
            nothing(ryo_language::Relation::PackageDependency),
            nothing(ryo_language::Relation::WorkspaceMember),
        ]),
    },
    Case {
        name: CaseName("a_parent_cargo_config_places_outputs_relative_to_its_own_directory"),
        word: Word::Succeeds,
        input: || Given::ParentTargetDirectory,
        expect: Expect::Value(&[Wrote {
            relation: ryo_language::Relation::FilePackage,
            reading: Reading {
                rows: &[
                    &[want_file("a/Cargo.toml"), want_file("a/Cargo.toml")],
                    &[want_file("a/src/lib.rs"), want_file("a/Cargo.toml")],
                ],
                causes: &[],
            },
        }]),
    },
    Case {
        name: CaseName("an_unparsable_cargo_config_is_surfaced_as_refused"),
        word: Word::Succeeds,
        input: || Given::UnparsableCargoConfig,
        expect: Expect::Value(&[Wrote {
            relation: ryo_language::Relation::WorkspaceMember,
            reading: Reading {
                rows: &[&[want_file("a/Cargo.toml"), want_file("a/Cargo.toml")]],
                causes: &["`.cargo/config.toml` was refused: unclosed table, expected `]`"],
            },
        }]),
    },
];

/// Runs the unparsable `.cargo/config.toml` refusal scenario on disk.
fn unparsable_cargo_config() -> Result<Value, Failure> {
    let Ok(dir) = tempfile::tempdir() else {
        return Err(ryo_language::ProjectError::Context {
            reason: ryo_language::ToolMessage::from("tempdir failed".to_owned()),
        });
    };
    let root_path = dir.path();
    drop(std::fs::create_dir_all(root_path.join(".cargo")));
    drop(std::fs::create_dir_all(root_path.join("a")));
    let manifest_text = "[package]\nname = \"a\"\n";
    drop(std::fs::write(
        root_path.join("a/Cargo.toml"),
        manifest_text,
    ));
    drop(std::fs::write(
        root_path.join(".cargo/config.toml"),
        "[build\nbroken",
    ));
    let contract = ryo_language::LinkedProject::new(
        crate::fixtures::contracts::project(),
        crate::fixtures::contract::QuietKit,
    );
    let (mut out, mut symbols) = (Collect::default(), ryo_language::Symbols::default());
    let search_scope = ryo_language::ProjectSearchScope::default();
    let given_inventory = ryo_language::GivenProjectInventory::default();
    let observed_entries = ryo_language::ObservedEntries::default();
    let root = ryo_language::RootPath::from(root_path.to_string_lossy().into_owned());
    let manifests = [manifest("a/Cargo.toml", manifest_text)];
    let files = [ryo_language::FilePath::from("a/Cargo.toml".to_owned())];
    let wanted = [ryo_language::Relation::WorkspaceMember];
    let resolved = read_project(
        &contract,
        &ryo_language::ProjectRequest {
            search_scope: &search_scope,
            given_inventory: &given_inventory,
            observed_entries: &observed_entries,
            repository: ryo_language::Repository::Disk,
            root: &root,
            manifests: &manifests,
            notes: &[],
            files: &files,
            wanted: &wanted,
        },
        &mut symbols,
        &mut out,
    )?;
    assert!(
        resolved
            .refused
            .iter()
            .any(|item| item.path.as_ref().ends_with(".cargo/config.toml")),
        "expected unparsable .cargo/config.toml to be reported in resolved.refused, got {:?}",
        resolved.refused
    );
    let numbered: Vec<&str> = ["a/Cargo.toml"]
        .into_iter()
        .chain(resolved.unlisted.iter().map(AsRef::<str>::as_ref))
        .collect();
    let wrote = vec![Wrote {
        relation: ryo_language::Relation::WorkspaceMember,
        reading: written(
            &out,
            &symbols,
            (&numbered, b""),
            (
                ryo_language::SourcePath::from(SHOWN),
                ryo_language::Relation::WorkspaceMember,
            ),
            &[],
        ),
    }];
    Ok(Box::leak(wrote.into_boxed_slice()))
}

/// Inputs prepared for one contract scenario of `project`.
struct PreparedCase {
    /// Held repository files for the in-memory fixture adapter.
    held: Vec<(&'static str, &'static str)>,
    /// Manifests explicitly passed in `ProjectRequest.manifests`.
    manifests: Vec<ryo_language::ManifestFile>,
    /// File notes aligned with `files`.
    notes: Vec<ryo_language::Bytes>,
    /// File paths listed in `ProjectRequest.files`.
    files: Vec<ryo_language::FilePath>,
    /// Relations queried by the scenario.
    wanted: Vec<ryo_language::Relation>,
}

/// Builds the repository, manifest, note, file, and relation inputs for `given`.
fn prepare_case(given: Given) -> PreparedCase {
    let (mut notes, mut files) = (Vec::new(), Vec::new());
    let mut wanted = vec![
        ryo_language::Relation::PackageDependency,
        ryo_language::Relation::WorkspaceMember,
    ];
    let (held, manifests) = match given {
        Given::Linked | Given::LinkedButNotAsked | Given::LinkedFromAnUnreadableNote => {
            let (mut made, listed) = linked();
            if matches!(given, Given::LinkedFromAnUnreadableNote)
                && let Some(slot) = made.get_mut(2)
            {
                *slot = ryo_language::Bytes::from(vec![0xFF]);
            }
            notes = made;
            files = listed;
            if matches!(given, Given::Linked | Given::LinkedFromAnUnreadableNote) {
                wanted.extend([
                    ryo_language::Relation::SourceDependency,
                    ryo_language::Relation::AnalyzedSource,
                ]);
            }
            (
                workspace(),
                vec![held_manifest(&workspace(), "a/Cargo.toml")],
            )
        }
        Given::Nothing | Given::TwoRoots | Given::UnparsableCargoConfig => (Vec::new(), Vec::new()),
        Given::ParentTargetDirectory => {
            wanted = vec![ryo_language::Relation::FilePackage];
            files = ["a/Cargo.toml", "a/out/generated.rs", "a/src/lib.rs"]
                .map(|path| ryo_language::FilePath::from(path.to_owned()))
                .to_vec();
            (
                vec![
                    (".cargo/config", "[build]\ntarget-dir = \"a/out\"\n"),
                    (".cargo/config.toml", "[build\nbroken"),
                ],
                vec![manifest("a/Cargo.toml", "[package]\nname = \"a\"\n")],
            )
        }
        Given::InvalidWorkspaceGlob => {
            let bad_glob = vec![
                ("Cargo.toml", "[workspace]\nmembers = [\"crates/[x\"]\n"),
                ("crates/alpha/Cargo.toml", "[package]\nname = \"alpha\"\n"),
            ];
            let supplied = vec![held_manifest(&bad_glob, "Cargo.toml")];
            (bad_glob, supplied)
        }
        Given::OtherManifests => (
            workspace(),
            vec![
                manifest("package.json", "{}"),
                manifest("pyproject.toml", ""),
            ],
        ),
        Given::Workspace => (
            workspace(),
            ["Cargo.toml", "a/Cargo.toml", "b/Cargo.toml"]
                .map(|path| held_manifest(&workspace(), path))
                .to_vec(),
        ),
        Given::Patched => (
            patched(),
            ["Cargo.toml", "a/Cargo.toml", "b/Cargo.toml"]
                .map(|path| held_manifest(&patched(), path))
                .to_vec(),
        ),
        Given::Refused => {
            let broken = vec![("Cargo.toml", "[package\nbroken")];
            let supplied = vec![held_manifest(&broken, "Cargo.toml")];
            (broken, supplied)
        }
        Given::SuppliedNotOnDisk => (
            Vec::new(),
            vec![manifest("a/Cargo.toml", "[package]\nname = \"a\"\n")],
        ),
        Given::SuppliedDiffersFromDisk => (
            vec![("a/Cargo.toml", "[package\nbroken")],
            vec![manifest("a/Cargo.toml", "[package]\nname = \"a\"\n")],
        ),
    };
    if files.is_empty() {
        files = manifests.iter().map(|each| each.path.clone()).collect();
        files.sort();
    }
    PreparedCase {
        held,
        manifests,
        notes,
        files,
        wanted,
    }
}

/// Runs one `project` contract scenario.
fn subject(given: Input) -> Result<Value, Failure> {
    if matches!(given, Given::TwoRoots) {
        return Ok(two_roots(
            ryo_language::NameText::from("m"),
            ryo_language::NameText::from("n"),
        ));
    }
    if matches!(given, Given::UnparsableCargoConfig) {
        return unparsable_cargo_config();
    }
    let prepared = prepare_case(given);
    if matches!(given, Given::Linked) {
        verify_project_demands(&prepared)?;
        verify_row_readers(&prepared)?;
    }
    let contract = ryo_language::LinkedProject::new(
        use_case(prepared.held),
        crate::fixtures::contract::QuietKit,
    );
    let listed: Vec<String> = prepared
        .files
        .iter()
        .map(|each| each.as_ref().to_owned())
        .collect();
    let mut wrote = Vec::new();
    for relation in prepared.wanted {
        let (mut out, mut symbols) = (Collect::default(), ryo_language::Symbols::default());
        let resolved = with_request(
            &prepared.manifests,
            &prepared.notes,
            &prepared.files,
            relation,
            |req| read_project(&contract, req, &mut symbols, &mut out),
        )?;
        if matches!(given, Given::InvalidWorkspaceGlob) {
            assert!(
                resolved
                    .refused
                    .iter()
                    .any(|item| item.reason.as_ref().contains("crates/[x")),
                "invalid workspace glob must be refused, got {:?}",
                resolved.refused
            );
            wrote.push(nothing(relation));
            continue;
        }
        let numbered: Vec<&str> = listed
            .iter()
            .map(String::as_str)
            .chain(resolved.unlisted.iter().map(AsRef::<str>::as_ref))
            .collect();
        wrote.push(Wrote {
            relation,
            reading: written(
                &out,
                &symbols,
                (&numbered, &[b'x'; 32]),
                (ryo_language::SourcePath::from(SHOWN), relation),
                &[],
            ),
        });
    }
    Ok(Box::leak(wrote.into_boxed_slice()))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}

/// Request listing alone and then both linking and placement on the same worker.
fn verify_project_demands(input: &PreparedCase) -> Result<(), Failure> {
    use ryo_language::Relation;
    use ryo_language::project::interface::ProjectUseCase as _;
    let project = use_case(input.held.clone());
    with_request(
        &input.manifests,
        &input.notes,
        &input.files,
        Relation::WorkspaceMember,
        |request| {
            let listing = project.resolve(request)?.derived.facts;
            assert_eq!(listing.placement.len(), 0);
            assert_eq!(listing.analyzed.len(), 0);
            let listed = listing
                .located
                .expect("the workspace was read")
                .listed
                .expect("manifest numbering");
            assert!(!listed.is_empty());
            let alternate = super::use_case::ProjectContract::new(
                crate::fixtures::project::project_ports(input.held.clone()),
                OffsetListing,
            );
            let numbered = alternate
                .resolve(request)?
                .derived
                .facts
                .located
                .expect("the workspace was read")
                .listed
                .expect("custom numbering");
            assert!(numbered.keys().eq(listed.keys()));
            assert_ne!(listed, numbered);
            assert_eq!(
                numbered.values().next().copied(),
                Some(ryo_language::FileId::from(9_000_u32))
            );
            let links = project
                .resolve(&ryo_language::ProjectRequest {
                    wanted: &[Relation::SourceDependency],
                    ..*request
                })?
                .derived
                .facts;
            assert!(
                links
                    .located
                    .expect("the workspace was read")
                    .listed
                    .is_none()
            );
            assert_ne!(links.analyzed.len(), 0);
            assert_eq!(links.placement.len(), 0);
            let wanted = [
                Relation::SourceDependency,
                Relation::FilePackage,
                Relation::PackageDependency,
            ];
            let mixed = project
                .resolve(&ryo_language::ProjectRequest {
                    wanted: &wanted,
                    ..*request
                })?
                .derived
                .facts;
            assert_ne!(mixed.placement.len(), 0);
            assert_ne!(mixed.analyzed.len(), 0);
            assert_eq!(
                mixed
                    .located
                    .expect("the workspace was read")
                    .listed
                    .expect("manifest numbering"),
                listed
            );
            Ok(())
        },
    )
}

/// Start manifest numbers outside the small fixture's inventory so the selected worker is observable.
struct OffsetListing;
impl crate::domain::link_state::interface::LinkState for OffsetListing {
    fn located_of(
        &self,
        _: &[ryo_language::FilePath],
        names: std::collections::BTreeSet<crate::domain::paths::types::RepoPath>,
        packages: crate::domain::packages::types::Packages,
    ) -> crate::domain::packages::types::Located {
        let listed = names
            .into_iter()
            .zip((9_000_u32..).map(ryo_language::FileId::from))
            .collect();
        crate::domain::packages::types::Located {
            packages,
            listed: Some(listed),
        }
    }
}
