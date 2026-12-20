//! Pure project namespace policy over imported roots and one engine-observed entry batch.
use super::constants::{
    DIRECTORY_SUFFIX, INIT_SUFFIX, MODULE_SUFFIX, STUB_INIT_SUFFIX, STUB_SUFFIX,
};
use super::interface::{NamespaceQueriesServicePort, ProjectNamespaceServicePort};
use super::types::{
    CandidatePaths, EntryKind, EntryPresence, EntryShape, FileImportedRoots, FilesystemPath,
    ImportPath, ImportedRoot, ImportedRoots, IncompleteNoteFiles, MembershipState,
    NamespaceMembership, NamespaceMemberships, ObservedPresence, Prefix, PrefixProbeOutcome,
    ProbeBuffer, SearchRoots,
};
use crate::domain::fact_notes::types::{Note, PythonFileNote};
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::TableOrdinal;
use ryo_language::author::types::FilePath;
use std::collections::{BTreeMap, BTreeSet};

/// Dotted prefixes and their filesystem spellings, from the first component onward.
fn prefixes(path: &ImportPath) -> Vec<Prefix> {
    let raw = path.0.as_ref();
    let mut dotted = String::with_capacity(raw.len());
    let mut filesystem = String::with_capacity(raw.len());
    let mut result = Vec::new();
    for component in raw.split('.').filter(|component| !component.is_empty()) {
        if !dotted.is_empty() {
            dotted.push('.');
            filesystem.push('/');
        }
        dotted.push_str(component);
        filesystem.push_str(component);
        result.push(Prefix {
            dotted: ImportPath::from(dotted.as_str()),
            filesystem: FilesystemPath(filesystem.clone()),
        });
    }
    result
}

/// Builds a repository-relative candidate path into reusable `buf` without `format!`.
fn join_probe(
    buf: &mut ProbeBuffer,
    search: &FilePath,
    filesystem: &FilesystemPath,
    suffix: NameText<'_>,
) -> FilePath {
    buf.0.clear();
    let root = search.as_ref();
    if !root.is_empty() {
        buf.0.push_str(root);
        buf.0.push('/');
    }
    buf.0.push_str(filesystem.0.as_str());
    buf.0.push_str(<&str>::from(suffix));
    FilePath::from(buf.0.clone())
}

/// Sorts unique prefixes parent-first (shallowest depth first, then lexicographically).
fn sorted_prefixes(roots: &[ImportedRoot]) -> Vec<Prefix> {
    let unique: BTreeSet<Prefix> = roots.iter().flat_map(|root| prefixes(&root.path)).collect();
    let mut ordered: Vec<Prefix> = unique.into_iter().collect();
    ordered.sort_by(|left, right| {
        left.dotted
            .matches('.')
            .count()
            .cmp(&right.dotted.matches('.').count())
            .then_with(|| left.dotted.cmp(&right.dotted))
    });
    ordered
}

/// The `project_namespace` concept's implementation.
#[derive(Debug)]
pub(super) struct ProjectNamespaceService<I, F = ()> {
    /// Observation source bound for this call.
    lookup: F,
    /// Kit bound to the linked project.
    instruments: I,
}

impl<I: Instruments> ProjectNamespaceService<I> {
    /// Bind the project kit before either file or project resolution.
    #[must_use = "returns the namespace resolver"]
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            instruments,
            lookup: (),
        }
    }
}

impl<I: Instruments> ProjectNamespaceServicePort for ProjectNamespaceService<I> {
    fn imported_roots(&self, notes: &[PythonFileNote]) -> ImportedRoots {
        let mut roots = BTreeSet::new();
        for (number, note) in notes.iter().enumerate() {
            let PythonFileNote::Recorded(note) = note else {
                continue;
            };
            let file_id = FileId::from(TableOrdinal::from_index(number).0);
            roots.extend(self.imported_roots_of(file_id, note));
        }
        ImportedRoots(roots.into_iter().collect())
    }

    fn imported_roots_of(&self, number: FileId, note: &Note) -> FileImportedRoots {
        let mut roots = BTreeSet::new();
        for import in &note.imports {
            if import.level.0 != 0 {
                continue;
            }
            let Some(root) = import
                .path
                .0
                .split('.')
                .next()
                .filter(|root| !root.is_empty())
            else {
                continue;
            };
            let _: bool = roots.insert(ImportedRoot {
                file: number,
                root: root.into(),
                path: ImportPath(import.path.0.clone()),
            });
        }
        FileImportedRoots(roots)
    }

    type Session<'a, F>
        = ProjectNamespaceService<&'a I, F>
    where
        Self: 'a,
        F: Fn(&FilePath, EntryShape) -> ObservedPresence;

    fn session<'a, F>(&'a self) -> impl FnOnce(F) -> Self::Session<'a, F>
    where
        F: Fn(&FilePath, EntryShape) -> ObservedPresence,
    {
        move |lookup| ProjectNamespaceService {
            instruments: &self.instruments,
            lookup,
        }
    }
}

impl<I: Instruments, F: Fn(&FilePath, EntryShape) -> ObservedPresence>
    ProjectNamespaceService<&I, F>
{
    /// Classifies one prefix across all declared `search_roots`, skipping the five child probes under
    /// any root where the parent directory was already observed `EntryPresence::Absent` (REQ-LANGUAGES-8),
    /// and skipping `__init__.py`/`__init__.pyi` when the prefix's own directory is `Absent`.
    /// A parent answered `Unknown` (`None`) is still probed so uncertainty is never lost.
    fn classify(
        &self,
        search_roots: SearchRoots<'_>,
        prefix: &Prefix,
        parent_directories: Option<&[Option<EntryPresence>]>,
        buf: &mut ProbeBuffer,
    ) -> PrefixProbeOutcome {
        let SearchRoots::Declared(search_roots) = search_roots else {
            return PrefixProbeOutcome {
                kinds: vec![EntryKind::Unknown],
                directories: Vec::new(),
            };
        };
        let mut module_present = false;
        let mut package_present = false;
        let mut namespace_present = false;
        let mut unknown = false;
        let mut dir_states = Vec::with_capacity(search_roots.len());
        let fs = &prefix.filesystem;
        for (root_index, search) in search_roots.iter().enumerate() {
            let parent_absent = parent_directories
                .and_then(|states| states.get(root_index))
                .is_some_and(|state| *state == Some(EntryPresence::Absent));
            if parent_absent {
                dir_states.push(Some(EntryPresence::Absent));
                continue;
            }
            let module = Option::<EntryPresence>::from((self.lookup)(
                &join_probe(buf, search, fs, NameText::from(MODULE_SUFFIX)),
                EntryShape::File,
            ));
            let stub = Option::<EntryPresence>::from((self.lookup)(
                &join_probe(buf, search, fs, NameText::from(STUB_SUFFIX)),
                EntryShape::File,
            ));
            let directory = Option::<EntryPresence>::from((self.lookup)(
                &join_probe(buf, search, fs, NameText::from(DIRECTORY_SUFFIX)),
                EntryShape::Directory,
            ));
            dir_states.push(directory);
            module_present |=
                module == Some(EntryPresence::Present) || stub == Some(EntryPresence::Present);
            if directory == Some(EntryPresence::Absent) {
                unknown |= module.is_none() || stub.is_none();
                continue;
            }
            let initializer = Option::<EntryPresence>::from((self.lookup)(
                &join_probe(buf, search, fs, NameText::from(INIT_SUFFIX)),
                EntryShape::File,
            ));
            let stub_initializer = Option::<EntryPresence>::from((self.lookup)(
                &join_probe(buf, search, fs, NameText::from(STUB_INIT_SUFFIX)),
                EntryShape::File,
            ));
            package_present |= directory == Some(EntryPresence::Present)
                && (initializer == Some(EntryPresence::Present)
                    || stub_initializer == Some(EntryPresence::Present));
            namespace_present |= directory == Some(EntryPresence::Present)
                && initializer == Some(EntryPresence::Absent)
                && stub_initializer == Some(EntryPresence::Absent);
            unknown |= [module, stub, directory, initializer, stub_initializer]
                .into_iter()
                .any(|state| state.is_none());
        }
        let mut kinds = Vec::new();
        for (present, kind) in [
            (module_present, EntryKind::Module),
            (package_present, EntryKind::Package),
            (namespace_present, EntryKind::Namespace),
        ] {
            if present {
                kinds.push(kind);
            }
        }
        if unknown {
            kinds.push(EntryKind::Unknown);
        } else if kinds.is_empty() {
            kinds.push(EntryKind::Absent);
        } else {
            // Known entry kinds already recorded.
        }
        PrefixProbeOutcome {
            kinds,
            directories: dir_states,
        }
    }
}

impl<I: Instruments, F: Fn(&FilePath, EntryShape) -> ObservedPresence> NamespaceQueriesServicePort
    for ProjectNamespaceService<&I, F>
{
    fn candidates(&self, search_roots: SearchRoots<'_>, roots: &[ImportedRoot]) -> CandidatePaths {
        let SearchRoots::Declared(search_roots) = search_roots else {
            return CandidatePaths::default();
        };
        let ordered = sorted_prefixes(roots);
        let mut directories: BTreeMap<ImportPath, Vec<Option<EntryPresence>>> = BTreeMap::new();
        let mut candidates = BTreeSet::new();
        let mut buf = ProbeBuffer::default();
        for prefix in &ordered {
            let parent_dirs = prefix
                .dotted
                .0
                .rsplit_once('.')
                .and_then(|(parent, _)| directories.get(&ImportPath::from(parent)))
                .map(Vec::as_slice);
            let mut dir_states = Vec::with_capacity(search_roots.len());
            let fs = &prefix.filesystem;
            for (root_index, search) in search_roots.iter().enumerate() {
                let parent_absent = parent_dirs
                    .and_then(|states| states.get(root_index))
                    .is_some_and(|state| *state == Some(EntryPresence::Absent));
                if parent_absent {
                    dir_states.push(Some(EntryPresence::Absent));
                    continue;
                }
                let _: bool = candidates.insert(join_probe(
                    &mut buf,
                    search,
                    fs,
                    NameText::from(MODULE_SUFFIX),
                ));
                let _: bool = candidates.insert(join_probe(
                    &mut buf,
                    search,
                    fs,
                    NameText::from(STUB_SUFFIX),
                ));
                let dir_path = join_probe(&mut buf, search, fs, NameText::from(DIRECTORY_SUFFIX));
                let dir_state =
                    Option::<EntryPresence>::from((self.lookup)(&dir_path, EntryShape::Directory));
                let _: bool = candidates.insert(dir_path);
                dir_states.push(dir_state);
                if dir_state != Some(EntryPresence::Absent) {
                    let _: bool = candidates.insert(join_probe(
                        &mut buf,
                        search,
                        fs,
                        NameText::from(INIT_SUFFIX),
                    ));
                    let _: bool = candidates.insert(join_probe(
                        &mut buf,
                        search,
                        fs,
                        NameText::from(STUB_INIT_SUFFIX),
                    ));
                }
            }
            let _prev = directories.insert(prefix.dotted.clone(), dir_states);
        }
        CandidatePaths(candidates.into_iter().collect())
    }

    fn memberships(
        &self,
        search_roots: SearchRoots<'_>,
        roots: &[ImportedRoot],
        incomplete_notes: IncompleteNoteFiles,
    ) -> NamespaceMemberships {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ProjectNamespaceService.memberships)
        )));
        let ordered = sorted_prefixes(roots);

        let mut classified: BTreeMap<ImportPath, Vec<EntryKind>> = BTreeMap::new();
        let mut directories: BTreeMap<ImportPath, Vec<Option<EntryPresence>>> = BTreeMap::new();
        let mut buf = ProbeBuffer::default();
        for prefix in &ordered {
            let parent_dirs = prefix
                .dotted
                .0
                .rsplit_once('.')
                .and_then(|(parent, _)| directories.get(&ImportPath::from(parent)))
                .map(Vec::as_slice);
            let outcome = self.classify(search_roots, prefix, parent_dirs, &mut buf);
            let _prev = classified.insert(prefix.dotted.clone(), outcome.kinds);
            let _prev_dir = directories.insert(prefix.dotted.clone(), outcome.directories);
        }

        for prefix in &ordered {
            let path = &prefix.dotted;
            let Some((parent, _)) = path.0.rsplit_once('.') else {
                continue;
            };
            let parent = ImportPath::from(parent);
            let present = |kinds: Option<&Vec<EntryKind>>| {
                kinds.is_some_and(|kinds| {
                    kinds.iter().any(|kind| {
                        matches!(
                            kind,
                            EntryKind::Module | EntryKind::Package | EntryKind::Namespace
                        )
                    })
                })
            };
            if present(classified.get(path)) && !present(classified.get(&parent)) {
                let _prev = classified.insert(path.clone(), vec![EntryKind::Unknown]);
            }
        }

        let mut rows = BTreeSet::new();
        for imported in roots {
            for prefix in prefixes(&imported.path) {
                let _: bool = rows.insert(ImportedRoot {
                    file: imported.file,
                    root: imported.root.clone(),
                    path: prefix.dotted,
                });
            }
        }
        let rows = rows
            .into_iter()
            .flat_map(|key| {
                let kinds = classified.get(&key.path).map_or(&[][..], Vec::as_slice);
                kinds.iter().map(move |&kind| {
                    let state = match kind {
                        EntryKind::Module | EntryKind::Package | EntryKind::Namespace => {
                            MembershipState::Present
                        }
                        EntryKind::Absent => MembershipState::Absent,
                        EntryKind::Unknown => MembershipState::Unknown,
                    };
                    NamespaceMembership {
                        file: key.file,
                        root: key.root.clone(),
                        path: key.path.clone(),
                        state,
                        kind,
                    }
                })
            })
            .collect();
        let answer = NamespaceMemberships {
            rows,
            incomplete_notes: incomplete_notes.0,
        };
        self.instruments.leave(start, &[]);
        answer
    }
}
