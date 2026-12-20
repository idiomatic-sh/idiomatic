//! Scenarios covering source-link resolution, batched entry observations, and per-file row parity.
use super::{PYPROJECT, fake_read};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::fact_notes::types::{ImportSpelling, PythonFileNote};
use crate::domain::links::interface::LinksServicePort;
use crate::domain::links::types::{Link, Linked};
use crate::domain::packages::types::PackageSet;
use crate::domain::project_namespace::types::{EntryKind, MembershipState, NamespaceMembership};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::project as projects;
use crate::types::PythonManifests;
use ryo_language::FileId;
use ryo_language::ProjectNamespaceMembershipRow;
use ryo_language::Relation;
use ryo_language::Symbol;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::ProjectEntries;
use ryo_language::author::types::ProjectInventoryCompleteness;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::project_rows::types::{Delivery, ProjectFileRows};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::concepts::provider::interface::PerFileServicePort;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use ryo_language::{CellKind, CellWord, CellsServicePort as _, Value as CellValue};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Observe the provider's production project-entry contract at a fixed storage policy.
fn linked<P>(provider: P) -> impl LinkedServicePort
where
    P: ProjectUseCase<Derived = Linked> + PerFileServicePort,
{
    ryo_language::project::concepts::linked::factory::new(
        provider,
        PythonManifests,
        crate::fixtures::manifest::worker(),
        ryo_language::project::concepts::project_entry::factory::new(QuietKit),
    )
}
/// Resolve file and directory probes against the finite fixture inventory.
fn observed_for_files(candidates: &ProjectEntries, files: &[FilePath]) -> ObservedEntries {
    let entries: Vec<EntryObservation> = candidates
        .0
        .iter()
        .map(|path| {
            let prefix = format!("{}/", path.as_ref());
            let state = if files.contains(path) {
                ObservedEntryState::File
            } else if files.iter().any(|file| file.as_ref().starts_with(&prefix)) {
                ObservedEntryState::Directory
            } else {
                ObservedEntryState::Missing
            };
            EntryObservation {
                path: path.clone(),
                state,
            }
        })
        .collect();
    ObservedEntries::from(entries)
}

/// Formats collected namespace rows as sorted text lines.
fn shown_namespace_rows(
    symbols: &Symbols,
    rows: impl Iterator<Item = ProjectNamespaceMembershipRow>,
) -> Vec<String> {
    let text = |sym: Symbol| -> &str {
        match crate::fixtures::contracts::table(QuietKit).text_of(
            symbols,
            ByteSlice::from(&b""[..]),
            sym,
        ) {
            SymbolText::Text(name) => <&str>::from(name),
            SymbolText::NoBytes | SymbolText::NotUtf8 => "",
        }
    };
    let mut out: Vec<String> = rows
        .map(|row| {
            format!(
                "{} {} {} {}",
                text(row.root),
                text(row.path),
                text(row.membership),
                text(row.kind),
            )
        })
        .collect();
    out.sort();
    out
}

/// Count resolutions without changing the Python import policy.
struct RecordingLinks<'a, L> {
    /// The selected import resolver.
    inner: L,
    /// Calls observed by the project test.
    calls: &'a AtomicUsize,
}

impl<L: LinksServicePort> LinksServicePort for RecordingLinks<'_, L> {
    fn linked(&self, files: &[FilePath], notes: &[PythonFileNote], packages: PackageSet) -> Linked {
        let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        self.inner.linked(files, notes, packages)
    }
}

/// Both graphs must link the written alias to the second file with the original byte span.
fn check_links(
    contract: &impl ProjectUseCase<Derived = Linked>,
    request: &ProjectRequest<'_>,
) -> String {
    let resolved = match contract.resolve(request) {
        Ok(resolved) => resolved,
        Err(error) => return format!("err:{error:?}"),
    };
    assert_eq!(
        resolved.derived.analyzed,
        [FileId::from(0), FileId::from(1)]
    );
    assert_eq!(
        resolved.derived.dependencies,
        [Link {
            source: FileId::from(0),
            target: FileId::from(1),
            start: ryo_language::Offset::from(7),
            end: ryo_language::Offset::from(8),
            written: ImportSpelling("b".into()),
        }]
    );
    format!(
        "{}|{}",
        resolved.derived.analyzed.len(),
        resolved.derived.dependencies.len()
    )
}

/// Verifies Python files are examined when a link relation is requested.
fn python_files_examined_for_links() -> String {
    let contract = super::fake_contract();
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let manifests = [ManifestFile {
        path: FilePath::from("pyproject.toml".to_owned()),
        text: ManifestText::from("[project]\nname = \"demo\"\n".to_owned()),
    }];
    let files = [
        FilePath::from("a.py".to_owned()),
        FilePath::from("b.py".to_owned()),
    ];
    let owned_notes = [
        projects::notes_of("a.py", "import b\n"),
        projects::notes_of("b.py", "x = 1\n"),
    ];
    let notes = [
        ByteSlice::from(&owned_notes[0]),
        ByteSlice::from(&owned_notes[1]),
    ];
    let wanted = [Relation::SourceDependency, Relation::AnalyzedSource];
    let request = ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        repository: Repository::Given,
        root: &root,
        manifests: &manifests,
        files: &files,
        notes: &notes,
        wanted: &wanted,
    };
    let calls = AtomicUsize::new(0);
    let observed = super::project_contract(
        PYPROJECT,
        fake_read,
        RecordingLinks {
            inner: crate::domain::links::factory::new(QuietKit),
            calls: &calls,
        },
    );
    let ordinary = check_links(&contract, &request);
    let packages_only = ProjectRequest {
        wanted: &[Relation::FilePackage],
        ..request
    };
    let skipped = observed
        .resolve(&packages_only)
        .expect("file placement should succeed");
    assert_eq!(skipped.derived.analyzed, []);
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    assert_eq!(check_links(&observed, &request), "2|1");
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    ordinary
}

/// Verifies batched namespace observations match the project receipt and `file_entries`.
fn batch_observations_match_receipt() -> String {
    let contract = super::empty_contract();
    let files = vec![
        FilePath::from("app.py".to_owned()),
        FilePath::from("pkg/__init__.py".to_owned()),
        FilePath::from("pkg/mod.py".to_owned()),
    ];
    let notes = [
        projects::notes_of("app.py", "import pkg.mod\n"),
        projects::notes_of("pkg/__init__.py", ""),
        projects::notes_of("pkg/mod.py", ""),
    ];
    let search_scope = ProjectSearchScope::Declared(vec![FilePath::from(String::new())]);
    let given_inventory = GivenProjectInventory::default();
    let empty_observed = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let note_slices: Vec<ByteSlice<'_>> = notes.iter().map(ByteSlice::from).collect();
    let wanted = [Relation::ProjectNamespaceMembership];
    let mut request = ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &empty_observed,
        repository: Repository::Given,
        root: &root,
        manifests: &[],
        files: &files,
        notes: &note_slices,
        wanted: &wanted,
    };
    let mut entries = ProjectEntries::default();
    linked(super::empty_contract()).project_entries(&request, &mut entries);
    let mut file_entries = ProjectEntries::default();
    contract.file_entries(&request, FileId::from(0_u32), &notes[0], &mut file_entries);
    let entries_match = file_entries.0 == entries.0;
    let has_candidates = !entries.0.is_empty();
    let observed = observed_for_files(&entries, &files);
    let observations = observed.as_ref().to_vec();
    request.observed_entries = &observed;
    let resolved = match contract.resolve(&request) {
        Ok(resolved) => resolved,
        Err(error) => return format!("err:{error:?}"),
    };
    let receipt_matches = resolved.observed_entries == observations;
    let has_rows = !resolved.derived.namespace_memberships.rows.is_empty();
    format!("{has_candidates}|{receipt_matches}|{has_rows}|{entries_match}")
}

/// Keep file and note positions in a single order across both request forms.
fn ordered_imports() -> (Vec<FilePath>, Vec<Bytes>) {
    let mut sorted = projects::IMPORTS.to_vec();
    sorted.sort_unstable();
    sorted
        .into_iter()
        .map(|(path, text)| {
            (
                FilePath::from(path.to_owned()),
                projects::notes_of(path, text),
            )
        })
        .unzip()
}

/// Render the grouped rows for comparison with a single file's response.
fn grouped_rows(all: &[NamespaceMembership], file_id: FileId) -> Vec<String> {
    let mut wanted: Vec<String> = all
        .iter()
        .filter(|row| row.file == file_id)
        .map(|row| {
            format!(
                "{} {} {} {}",
                row.root.0,
                row.path.0,
                match row.state {
                    MembershipState::Present => "present",
                    MembershipState::Absent => "absent",
                    MembershipState::Unknown => "unknown",
                },
                match row.kind {
                    EntryKind::Module => "module",
                    EntryKind::Package => "package",
                    EntryKind::Namespace => "namespace",
                    EntryKind::Absent => "absent",
                    EntryKind::Unknown => "unknown",
                }
            )
        })
        .collect();
    wanted.sort();
    wanted
}

/// Observe each resolution mode independently of candidate collection.
#[derive(Default)]
struct ContextCalls {
    /// Lookups against populated batches.
    lookups: AtomicUsize,
    /// Borrowed observation receipts.
    receipts: AtomicUsize,
}

/// Record each call while preserving the selected observation policy.
struct RecordingContext<C> {
    /// Lookup and receipt policy.
    inner: C,
    /// Counters shared with the caller.
    calls: Arc<ContextCalls>,
}

impl<C: ProjectContextServicePort> ProjectContextServicePort for RecordingContext<C> {
    fn receipt<'a>(&'a self, entries: &'a ObservedEntries) -> &'a [EntryObservation] {
        let _previous = self.calls.receipts.fetch_add(1_usize, Ordering::Relaxed);
        self.inner.receipt(entries)
    }

    fn state(&self, entries: &ObservedEntries, path: &FilePath) -> ObservedEntryState {
        if !entries.as_ref().is_empty() {
            let _previous = self.calls.lookups.fetch_add(1_usize, Ordering::Relaxed);
        }
        self.inner.state(entries, path)
    }
}

/// Drain only this file's rows and check every typed namespace column.
fn file_rows(symbols: &Symbols, file_id: FileId, out: &mut ProjectFileRows) -> Vec<String> {
    let mut collected = ryo_provider_fixtures::collect(QuietKit);
    let Delivery = Delivery::from((out, &mut collected));
    let cells = ryo_provider_fixtures::cells(QuietKit);
    let symbol = |word: &u64| {
        let CellValue::Symbol(name) = cells.decode(CellKind::Symbol, CellWord::from(*word)) else {
            panic!("expected symbol")
        };
        name
    };
    let rows = collected
        .rows()
        .get(&Relation::ProjectNamespaceMembership)
        .into_iter()
        .flatten()
        .map(|row| {
            let [file, root, path, membership, kind] = row.as_slice() else {
                panic!("expected all five namespace columns")
            };
            assert_eq!(
                cells.decode(CellKind::File, CellWord::from(*file)),
                CellValue::File(file_id)
            );
            ProjectNamespaceMembershipRow {
                file: file_id,
                root: symbol(root),
                path: symbol(path),
                membership: symbol(membership),
                kind: symbol(kind),
            }
        });
    shown_namespace_rows(symbols, rows)
}

/// Verifies reading each file alone yields the exact rows it yields in the whole request.
fn file_read_alone_matches_whole() -> String {
    let calls = Arc::new(ContextCalls::default());
    let build = || {
        crate::factory::build_project(
            QuietKit,
            ProjectDependencies {
                files: ryo_language::author::concepts::files::factory::new(QuietKit),
                context: RecordingContext {
                    inner: ryo_language::author::concepts::project_context::factory::new(QuietKit),
                    calls: Arc::clone(&calls),
                },
            },
            &crate::fixtures::contracts::ordinary(QuietKit),
        )
    };
    let contract = build();
    let linked = linked(build());
    let (files, notes) = ordered_imports();
    if files.len() <= 5_usize {
        return "too-few-files".to_owned();
    }
    for search in [
        vec![FilePath::from(String::new())],
        vec![
            FilePath::from(String::new()),
            FilePath::from("packages/lib_one/src".to_owned()),
        ],
    ] {
        let search_scope = ProjectSearchScope::Declared(search);
        let given_inventory = GivenProjectInventory::default();
        let empty_observed = ObservedEntries::default();
        let root = RootPath::from(String::new());
        let note_slices: Vec<ByteSlice<'_>> = notes.iter().map(ByteSlice::from).collect();
        let wanted_relations = [Relation::ProjectNamespaceMembership];
        let skeleton = ProjectRequest {
            search_scope: &search_scope,
            given_inventory: &given_inventory,
            observed_entries: &empty_observed,
            repository: Repository::Given,
            root: &root,
            manifests: &[],
            files: &files,
            notes: &[],
            wanted: &wanted_relations,
        };
        let mut whole = ProjectRequest {
            notes: &note_slices,
            ..skeleton
        };
        let mut candidates = ProjectEntries::default();
        linked.project_entries(&whole, &mut candidates);
        let whole_observed = observed_for_files(&candidates, &files);
        whole.observed_entries = &whole_observed;
        let resolved = match contract.resolve(&whole) {
            Ok(resolved) => resolved,
            Err(error) => return format!("whole-err:{error:?}"),
        };
        if calls.lookups.swap(0_usize, Ordering::Relaxed) == 0_usize
            || calls.receipts.swap(0_usize, Ordering::Relaxed) != 1_usize
        {
            return "grouped-context-bypassed".to_owned();
        }
        let all = &resolved.derived.namespace_memberships.rows;
        if all.is_empty() {
            return "empty-whole".to_owned();
        }
        for (at, note) in notes.iter().enumerate() {
            let file_id = FileId::from(u32::try_from(at).unwrap_or(u32::MAX));
            let mut entries = ProjectEntries::default();
            contract.file_entries(&skeleton, file_id, note, &mut entries);
            let own = observed_for_files(&entries, &files);
            let mut symbols = Symbols::default();
            let mut out = ProjectFileRows::default();
            let alone =
                match contract.file_rows(&skeleton, file_id, note, &own, &mut symbols, &mut out) {
                    Ok(receipt) => receipt,
                    Err(error) => return format!("alone-err:{error:?}"),
                };
            if alone.observed_entries.as_slice() != own.as_ref() {
                return format!("receipt-mismatch:{at}");
            }
            let wanted = grouped_rows(all, file_id);
            if file_rows(&symbols, file_id, &mut out) != wanted {
                return format!("rows-mismatch:{at}");
            }
        }
        if calls.lookups.swap(0_usize, Ordering::Relaxed) == 0_usize
            || calls.receipts.swap(0_usize, Ordering::Relaxed) != files.len()
        {
            return "per-file-context-bypassed".to_owned();
        }
    }
    "matched".to_owned()
}

/// REQ-LANGUAGES-8 end-to-end: `project_entries` and `file_entries` omit child probes under
/// `Absent` parents while preserving membership across a second `Present` root.
fn project_entries_prunes_absent_parent_children() -> String {
    let contract = super::empty_contract();
    let note = projects::notes_of("app.py", "import pkg.sub\n");
    let search = vec![
        FilePath::from("root_absent".to_owned()),
        FilePath::from("root_present".to_owned()),
    ];
    let search_scope = ProjectSearchScope::Declared(search);
    let given_inventory = GivenProjectInventory {
        entries: vec![
            EntryObservation {
                path: FilePath::from("root_present/pkg".to_owned()),
                state: ObservedEntryState::Directory,
            },
            EntryObservation {
                path: FilePath::from("root_present/pkg/__init__.py".to_owned()),
                state: ObservedEntryState::File,
            },
            EntryObservation {
                path: FilePath::from("root_present/pkg/sub.py".to_owned()),
                state: ObservedEntryState::File,
            },
        ],
        completeness: ProjectInventoryCompleteness::CompleteWithinDeclaredScope,
    };
    let empty_observed = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let files = [FilePath::from("app.py".to_owned())];
    let note_slices = [ByteSlice::from(&note)];
    let wanted = [Relation::ProjectNamespaceMembership];
    let mut given_req = ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &empty_observed,
        repository: Repository::Given,
        root: &root,
        manifests: &[],
        files: &files,
        notes: &note_slices,
        wanted: &wanted,
    };
    let mut project_entries = ProjectEntries::default();
    linked(super::empty_contract()).project_entries(&given_req, &mut project_entries);
    let project_absent_children = project_entries
        .0
        .iter()
        .filter(|path| {
            path.as_ref().starts_with("root_absent/pkg/sub")
                || path.as_ref().starts_with("root_absent/pkg/__init__")
        })
        .count();
    let project_present_sub = project_entries
        .0
        .iter()
        .any(|path| path.as_ref() == "root_present/pkg/sub.py");

    let mut file_entries = ProjectEntries::default();
    contract.file_entries(&given_req, FileId::from(0_u32), &note, &mut file_entries);
    let file_absent_children = file_entries
        .0
        .iter()
        .filter(|path| {
            path.as_ref().starts_with("root_absent/pkg/sub")
                || path.as_ref().starts_with("root_absent/pkg/__init__")
        })
        .count();
    let observed = observed_for_files(
        &file_entries,
        &[
            FilePath::from("root_present/pkg/__init__.py".to_owned()),
            FilePath::from("root_present/pkg/sub.py".to_owned()),
        ],
    );
    given_req.observed_entries = &observed;
    let resolved = match contract.resolve(&given_req) {
        Ok(resolved) => resolved,
        Err(err) => return format!("resolve:{err:?}"),
    };
    let sub_present = resolved
        .derived
        .namespace_memberships
        .rows
        .iter()
        .any(|row| {
            &*row.path == "pkg.sub"
                && row.state == MembershipState::Present
                && row.kind == EntryKind::Module
        });
    format!("{project_absent_children}|{project_present_sub}|{file_absent_children}|{sub_present}")
}

#[derive(Debug, Clone, Copy)]
enum Input {
    LinksExamined,
    BatchObservations,
    FileReadAlone,
    PrunedEntries,
}
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_python_files_are_examined_when_a_relation_of_the_links_is_asked_for"),
        word: Word::Succeeds,
        input: || Input::LinksExamined,
        expect: Expect::Value("2|1"),
    },
    Case {
        name: CaseName("batch_observations_match_project_receipt"),
        word: Word::Succeeds,
        input: || Input::BatchObservations,
        expect: Expect::Value("true|true|true|true"),
    },
    Case {
        name: CaseName("a_file_read_alone_has_the_rows_it_has_in_the_whole_request"),
        word: Word::Succeeds,
        input: || Input::FileReadAlone,
        expect: Expect::Value("matched"),
    },
    Case {
        name: CaseName("project_entries_prunes_absent_parent_children_while_preserving_membership"),
        word: Word::Succeeds,
        input: || Input::PrunedEntries,
        expect: Expect::Value("0|true|0|true"),
    },
];

fn subject(input: Input) -> Value {
    let observed = match input {
        Input::LinksExamined => python_files_examined_for_links(),
        Input::BatchObservations => batch_observations_match_receipt(),
        Input::FileReadAlone => file_read_alone_matches_whole(),
        Input::PrunedEntries => project_entries_prunes_absent_parent_children(),
    };
    Box::leak(observed.into_boxed_str())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
