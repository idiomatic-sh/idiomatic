//! Pure project namespace policy over imported roots and one engine-observed entry batch.

use super::interface::ProjectNamespace;
use std::collections::{BTreeMap, BTreeSet};

use ryo_language::{FileId, FilePath};

use super::types::{
    EntryKind, EntryName, EntryPresence, EntryShape, FilesystemPath, ImportPath, ImportedRoot,
    MembershipState, NamespaceMembership, NamespaceMemberships, NamespaceProbe, Prefix,
    PrefixProbeOutcome,
};
use crate::domain::fact_notes::types::Note;

/// Dotted prefixes and their filesystem spellings, from the first component onward.
fn prefixes(path: &ImportPath) -> Vec<Prefix> {
    let mut dotted = String::new();
    let mut filesystem = String::new();
    let mut result = Vec::new();
    for component in path.split('.').filter(|component| !component.is_empty()) {
        if !dotted.is_empty() {
            dotted.push('.');
            filesystem.push('/');
        }
        dotted.push_str(component);
        filesystem.push_str(component);
        result.push(Prefix {
            dotted: ImportPath::from(dotted.clone()),
            filesystem: FilesystemPath(filesystem.clone()),
        });
    }
    result
}

/// The five filesystem probes that classify one dotted prefix beneath `search`.
fn entry_paths(search: &FilePath, filesystem: &FilesystemPath) -> [NamespaceProbe; 5] {
    let filesystem = &filesystem.0;
    let probe = |name: EntryName, shape: EntryShape| NamespaceProbe {
        path: beneath(search, &name),
        shape,
    };
    [
        probe(EntryName(format!("{filesystem}.py")), EntryShape::File),
        probe(EntryName(format!("{filesystem}.pyi")), EntryShape::File),
        probe(EntryName(filesystem.clone()), EntryShape::Directory),
        probe(
            EntryName(format!("{filesystem}/__init__.py")),
            EntryShape::File,
        ),
        probe(
            EntryName(format!("{filesystem}/__init__.pyi")),
            EntryShape::File,
        ),
    ]
}

/// A candidate beneath a declared root; no implicit repository or src root is supplied.
fn beneath(search: &FilePath, entry: &EntryName) -> FilePath {
    if search.as_ref().is_empty() {
        FilePath::from(entry.0.clone())
    } else {
        FilePath::from(format!("{}/{}", search.as_ref(), entry.0))
    }
}

/// Classifies one prefix across all declared `search_roots`, skipping the five child probes under
/// any root where the parent directory was already observed `EntryPresence::Absent` (REQ-LANGUAGES-8).
/// A parent answered `Unknown` (`None`) is still probed so uncertainty is never lost.
fn classify(
    search_roots: Option<&[FilePath]>,
    prefix: &Prefix,
    parent_directories: Option<&[Option<EntryPresence>]>,
    candidate: &impl Fn(&FilePath, EntryShape) -> Option<EntryPresence>,
) -> PrefixProbeOutcome {
    let Some(search_roots) = search_roots else {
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
    for (root_index, search) in search_roots.iter().enumerate() {
        let parent_absent = parent_directories
            .and_then(|states| states.get(root_index))
            .is_some_and(|state| *state == Some(EntryPresence::Absent));
        if parent_absent {
            dir_states.push(Some(EntryPresence::Absent));
            continue;
        }
        let [module, stub, directory, initializer, stub_initializer] =
            entry_paths(search, &prefix.filesystem)
                .map(|probe| candidate(&probe.path, probe.shape));
        dir_states.push(directory);
        module_present |=
            module == Some(EntryPresence::Present) || stub == Some(EntryPresence::Present);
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

/// The `project_namespace` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ProjectNamespaceService;

impl ProjectNamespace for ProjectNamespaceService {
    fn imported_roots(&self, notes: &[Option<Note>]) -> Vec<ImportedRoot> {
        let mut roots = BTreeSet::new();
        for (number, note) in notes.iter().enumerate() {
            let Some(note) = note else { continue };
            let file_id = FileId::from(u32::try_from(number).unwrap_or(u32::MAX));
            roots.extend(ProjectNamespaceService.imported_roots_of(file_id, note));
        }
        roots.into_iter().collect()
    }

    fn imported_roots_of(&self, number: FileId, note: &Note) -> BTreeSet<ImportedRoot> {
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
        roots
    }

    fn candidates(
        &self,
        search_roots: Option<&[FilePath]>,
        roots: &[ImportedRoot],
    ) -> Vec<FilePath> {
        let Some(search_roots) = search_roots else {
            return Vec::new();
        };
        let names: BTreeSet<FilesystemPath> = roots
            .iter()
            .flat_map(|root| {
                prefixes(&root.path)
                    .into_iter()
                    .map(|prefix| prefix.filesystem)
            })
            .collect();
        let mut candidates = BTreeSet::new();
        for search in search_roots {
            for name in &names {
                for probe in entry_paths(search, name) {
                    let _: bool = candidates.insert(probe.path);
                }
            }
        }
        candidates.into_iter().collect()
    }

    fn memberships(
        &self,
        search_roots: Option<&[FilePath]>,
        roots: &[ImportedRoot],
        incomplete_notes: Vec<FileId>,
        candidate: impl Fn(&FilePath, EntryShape) -> Option<EntryPresence>,
    ) -> NamespaceMemberships {
        let unique: BTreeSet<Prefix> = roots.iter().flat_map(|root| prefixes(&root.path)).collect();
        let mut ordered: Vec<Prefix> = unique.into_iter().collect();
        ordered.sort_by(|left, right| {
            left.dotted
                .matches('.')
                .count()
                .cmp(&right.dotted.matches('.').count())
                .then_with(|| left.dotted.cmp(&right.dotted))
        });

        let mut classified: BTreeMap<ImportPath, Vec<EntryKind>> = BTreeMap::new();
        let mut directories: BTreeMap<ImportPath, Vec<Option<EntryPresence>>> = BTreeMap::new();
        for prefix in &ordered {
            let parent_dirs = prefix
                .dotted
                .0
                .rsplit_once('.')
                .and_then(|(parent, _)| directories.get(&ImportPath::from(parent)))
                .map(Vec::as_slice);
            let outcome = classify(search_roots, prefix, parent_dirs, &candidate);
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
        NamespaceMemberships {
            rows,
            incomplete_notes,
        }
    }
}
