//! Scenarios covering source-link resolution, batched entry observations, and per-file row parity.

use super::support::{FakeReaders, empty_contract, fake_contract, project_contract};
use crate::domain::fact_notes::types::{ImportSpelling, Note};
use crate::domain::links::{
    interface::LinksServicePort,
    types::{Link, Linked},
};
use crate::domain::packages::types::PackageSet;
use crate::domain::project_namespace::types::{EntryKind, MembershipState};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::projects::notes_of;
use ryo_language::project::interface::{PerFileProject as _, ProjectUseCase as _};
use ryo_language::{
    ByteSlice, EntryObservation, FileId, FilePath, GivenProjectInventory, ManifestFile,
    ManifestText, ObservedEntries, ObservedEntryState, ProjectEntries, ProjectRequest,
    ProjectSearchScope, Relation, Repository, RootPath,
};
use ryo_language::{LinkedProject, ProjectEngine as _, ProjectInputsServicePort as _};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Captures `ProjectNamespaceMembershipRow` records from `file_rows`.
#[derive(Default)]
struct NamespaceCollect {
    /// Emitted namespace membership rows.
    rows: Vec<ryo_language::ProjectNamespaceMembershipRow>,
}

/// Helper trait forwarding only `ProjectNamespaceMembershipRow`.
trait RecordRow: Sized {
    /// Records `self` into `out` when it is a namespace membership row.
    fn record(self, _out: &mut Vec<ryo_language::ProjectNamespaceMembershipRow>) {}
}

impl RecordRow for ryo_language::ProjectNamespaceMembershipRow {
    fn record(self, out: &mut Vec<ryo_language::ProjectNamespaceMembershipRow>) {
        out.push(self);
    }
}

/// Implements `Rows` for every catalog relation row type on `NamespaceCollect`.
macro_rules! impl_namespace_rows {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl ryo_language::Rows<ryo_language::$row> for NamespaceCollect {
                fn write(&mut self, row: ryo_language::$row) {
                    RecordRow::record(row, &mut self.rows);
                }
                fn partial(&mut self, _cause: ryo_language::ReportText<'_>, _missing: ryo_language::Missing) {}
                fn partial_at(&mut self, _file: FileId, _cause: ryo_language::ReportText<'_>, _missing: ryo_language::Missing) {}
            }
        )* )*
    };
}

/// Implements no-op `RecordRow` for non-namespace row types.
macro_rules! impl_noop_record {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl_noop_record!(@one $variant, $row);
        )* )*
    };
    (@one ProjectNamespaceMembership, $row:ident) => {};
    (@one $other:ident, $row:ident) => {
        impl RecordRow for ryo_language::$row {}
    };
}

ryo_language::each_relation!(impl_noop_record);
ryo_language::each_relation!(impl_namespace_rows);

/// Observes each candidate path against `files`.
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
    ObservedEntries::new(entries)
}

/// Formats collected namespace rows as sorted text lines.
fn shown_namespace_rows(
    symbols: &ryo_language::Symbols,
    rows: &[ryo_language::ProjectNamespaceMembershipRow],
) -> Vec<String> {
    use ryo_language::SymbolTable as _;
    let text = |sym: ryo_language::Symbol| -> &str {
        match ryo_language::SymbolTableService.text_of(symbols, ByteSlice::from(&b""[..]), sym) {
            ryo_language::SymbolText::Text(name) => <&str>::from(name),
            ryo_language::SymbolText::NoBytes | ryo_language::SymbolText::NotUtf8 => "",
        }
    };
    let mut out: Vec<String> = rows
        .iter()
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
    fn linked(&self, files: &[FilePath], notes: &[Option<Note>], packages: PackageSet) -> Linked {
        let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        self.inner.linked(files, notes, packages)
    }
}

/// Both graphs must link the written alias to the second file with the original byte span.
fn check_links(
    contract: &impl ryo_language::project::interface::ProjectUseCase<Derived = Linked>,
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
pub(in super::super) fn python_files_examined_for_links() -> String {
    let contract = fake_contract();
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
    let owned_notes = [notes_of("a.py", "import b\n"), notes_of("b.py", "x = 1\n")];
    let notes = [owned_notes[0].as_slice(), owned_notes[1].as_slice()];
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
    let observed = project_contract(
        FakeReaders,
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
pub(in super::super) fn batch_observations_match_receipt() -> String {
    let contract = empty_contract();
    let files = vec![
        FilePath::from("app.py".to_owned()),
        FilePath::from("pkg/__init__.py".to_owned()),
        FilePath::from("pkg/mod.py".to_owned()),
    ];
    let notes = [
        notes_of("app.py", "import pkg.mod\n"),
        notes_of("pkg/__init__.py", ""),
        notes_of("pkg/mod.py", ""),
    ];
    let search_scope = ProjectSearchScope::Declared(vec![FilePath::from(String::new())]);
    let given_inventory = GivenProjectInventory::default();
    let empty_observed = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let note_slices: Vec<ByteSlice<'_>> = notes.iter().map(ryo_language::Bytes::as_slice).collect();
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
    LinkedProject::new(empty_contract(), QuietKit).project_entries(&request, &mut entries);
    let mut file_entries = ProjectEntries::default();
    contract.file_entries(&request, FileId::from(0_u32), &notes[0], &mut file_entries);
    let entries_match = file_entries.0 == entries.0;
    let has_candidates = !entries.0.is_empty();
    let observed = observed_for_files(&entries, &files);
    let observations = observed.as_slice().to_vec();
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
fn ordered_imports() -> (Vec<FilePath>, Vec<ryo_language::Bytes>) {
    let mut sorted = crate::fixtures::projects::IMPORTS.to_vec();
    sorted.sort_unstable();
    sorted
        .into_iter()
        .map(|(path, text)| (FilePath::from(path.to_owned()), notes_of(path, text)))
        .unzip()
}

/// Render the grouped rows for comparison with a single file's response.
fn grouped_rows(
    all: &[crate::domain::project_namespace::types::NamespaceMembership],
    file_id: FileId,
) -> Vec<String> {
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

impl<C: ryo_language::ProjectContextServicePort> ryo_language::ProjectContextServicePort
    for RecordingContext<C>
{
    fn receipt<'a>(&'a self, entries: &'a ObservedEntries) -> &'a [EntryObservation] {
        let _previous = self.calls.receipts.fetch_add(1_usize, Ordering::Relaxed);
        self.inner.receipt(entries)
    }

    fn state(&self, entries: &ObservedEntries, path: &FilePath) -> ObservedEntryState {
        if !entries.as_slice().is_empty() {
            let _previous = self.calls.lookups.fetch_add(1_usize, Ordering::Relaxed);
        }
        self.inner.state(entries, path)
    }
}

/// Verifies reading each file alone yields the exact rows it yields in the whole request.
pub(in super::super) fn file_read_alone_matches_whole() -> String {
    let calls = Arc::new(ContextCalls::default());
    let build = || {
        crate::factory::build_project(
            QuietKit,
            ryo_language::ProjectDependencies {
                files: ryo_language::factory::new(QuietKit).files(),
                context: RecordingContext {
                    inner: ryo_language::factory::new(QuietKit).context(),
                    calls: Arc::clone(&calls),
                },
            },
        )
    };
    let contract = build();
    let linked = LinkedProject::new(build(), QuietKit);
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
        let note_slices: Vec<ByteSlice<'_>> =
            notes.iter().map(ryo_language::Bytes::as_slice).collect();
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
        let all = resolved.derived.namespace_memberships.rows.clone();
        if all.is_empty() {
            return "empty-whole".to_owned();
        }
        for (at, note) in notes.iter().enumerate() {
            let file_id = FileId::from(u32::try_from(at).unwrap_or(u32::MAX));
            let mut entries = ProjectEntries::default();
            contract.file_entries(&skeleton, file_id, note, &mut entries);
            let own = observed_for_files(&entries, &files);
            let mut symbols = ryo_language::Symbols::default();
            let mut out = NamespaceCollect::default();
            let alone =
                match contract.file_rows(&skeleton, file_id, note, &own, &mut symbols, &mut out) {
                    Ok(receipt) => receipt,
                    Err(error) => return format!("alone-err:{error:?}"),
                };
            if alone.observed_entries != own.as_slice().to_vec() {
                return format!("receipt-mismatch:{at}");
            }
            let wanted = grouped_rows(&all, file_id);
            if shown_namespace_rows(&symbols, &out.rows) != wanted {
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
pub(in super::super) fn project_entries_prunes_absent_parent_children() -> String {
    let contract = empty_contract();
    let note = notes_of("app.py", "import pkg.sub\n");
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
        completeness: ryo_language::ProjectInventoryCompleteness::CompleteWithinDeclaredScope,
    };
    let empty_observed = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let files = [FilePath::from("app.py".to_owned())];
    let note_slices = [note.as_slice()];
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
    LinkedProject::new(empty_contract(), QuietKit)
        .project_entries(&given_req, &mut project_entries);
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
