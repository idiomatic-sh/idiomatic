//! Resolve imports against the packages and source directories of the project.

use super::interface::Links;
use crate::domain::packages::interface::Packages;
use std::collections::BTreeSet;

use ryo_language::{FileId, FilePath};

use super::constants::{
    DOT, MODULE, PACKAGE, ROOT, SEPARATOR, SOURCE_LAYOUT, STUB, UNRESOLVED_CAUSE,
};
use super::types::{
    Dotted, FilePlace, Found, ImportOutcome, Link, Linked, Listing, PythonFileIndex,
    UnlinkedImport, WrittenImport,
};
use crate::domain::fact_notes::types::{ImportForm, ImportNote, Note};
use crate::domain::language::types::PythonFileKind;

use crate::domain::packages::types::{Cause, PackageLocation, PackageSet};
use crate::domain::patterns::types::Directory;

/// The path `part`, its parts separated by `/`, under `directory`: `part` alone under the root.
fn joined(directory: Directory<'_>, part: FilePlace<'_>) -> PackageLocation {
    if directory.0.is_empty() {
        PackageLocation(part.0.into())
    } else {
        PackageLocation(format!("{}{SEPARATOR}{}", directory.0, part.0).into())
    }
}

/// The directory above `directory`; nothing above the root.
fn above(directory: Directory<'_>) -> Option<Directory<'_>> {
    if directory.0.is_empty() {
        return None;
    }
    Some(Directory(
        directory
            .0
            .rsplit_once(SEPARATOR)
            .map_or(ROOT, |(above, _)| above),
    ))
}

/// The directory of the file at `path`; the root for a file at the root.
fn directory_of_file(path: FilePlace<'_>) -> Directory<'_> {
    Directory(
        path.0
            .rsplit_once(SEPARATOR)
            .map_or(ROOT, |(directory, _)| directory),
    )
}

/// The import as it is written, its dots kept.
fn written_import(import: &ImportNote) -> WrittenImport {
    let dots = usize::try_from(import.level.0).unwrap_or(usize::MAX);
    WrittenImport(format!("{}{}", DOT.to_string().repeat(dots), import.path.0).into())
}

/// Project links bound to the provider's policies and recorder.
#[derive(Clone, Debug)]
pub(crate) struct LinksService<P, I> {
    /// Manifest paths and package identity.
    packages: P,
    /// Provider recording kit.
    instruments: I,
}
impl<P: Packages, I: ryo_language::Instruments> LinksService<P, I> {
    /// Bind project policies once for all requested rows.
    #[must_use = "returns the bound project service"]
    pub(crate) const fn new(packages: P, instruments: I) -> Self {
        Self {
            packages,
            instruments,
        }
    }
    /// The number of the file at `path`, if the run lists it.
    fn listed(&self, listing: Listing<'_>, path: FilePlace<'_>) -> Option<FileId> {
        match listing
            .files
            .binary_search_by(|each| (*each.as_ref()).cmp(path.0))
        {
            Ok(place) => Some(self.file_id(PythonFileIndex(place))),
            // The search answers where the path would go: the run does not list it.
            Err(_) => None,
        }
    }

    /// What `import` names under `directory`: the module its path names, or, for `from m import n` with no module `m.n`, the module `m`.
    fn import_at(
        &self,
        listing: Listing<'_>,
        directory: Directory<'_>,
        import: &ImportNote,
    ) -> Found {
        let found = self.module_at(listing, directory, Dotted(&import.path.0));
        if found != Found::Nothing || import.form != ImportForm::Name {
            return found;
        }
        let from = import
            .path
            .0
            .rsplit_once(DOT)
            .map_or(ROOT, |(from, _)| from);
        match self.module_at(listing, directory, Dotted(from)) {
            Found::File(file) => Found::File(file),
            Found::Namespace | Found::Nothing => Found::Nothing,
        }
    }
}
impl<P: Packages, I: ryo_language::Instruments> Links for LinksService<P, I> {
    fn file_id(&self, place: PythonFileIndex) -> FileId {
        FileId::from(u32::try_from(place.0).unwrap_or(u32::MAX))
    }

    fn python_directories<'a>(&self, files: &'a [FilePath]) -> BTreeSet<Directory<'a>> {
        let mut directories = BTreeSet::new();
        for file in files.iter().filter(|file| {
            PythonFileKind::from(ryo_language::SourcePath::from(file.as_ref()))
                == PythonFileKind::Source
        }) {
            let mut directory = Some(directory_of_file(FilePlace(file.as_ref())));
            while let Some(each) = directory {
                if !directories.insert(each) {
                    break;
                }
                directory = above(each);
            }
        }
        directories
    }

    fn module_at(&self, listing: Listing<'_>, directory: Directory<'_>, path: Dotted<'_>) -> Found {
        let stem = if path.0.is_empty() {
            PackageLocation(directory.0.into())
        } else {
            joined(
                directory,
                FilePlace(&path.0.replace(DOT, &SEPARATOR.to_string())),
            )
        };
        let package = joined(Directory(&stem.0), FilePlace(PACKAGE));
        // An empty path is the directory itself: only its `__init__` can be it.
        let module = (!path.0.is_empty()).then_some(&stem);
        let candidates = [
            Some(format!("{}{MODULE}", package.0)),
            module.map(|each| format!("{}{MODULE}", each.0)),
            Some(format!("{}{STUB}", package.0)),
            module.map(|each| format!("{}{STUB}", each.0)),
        ];
        for candidate in candidates.iter().flatten() {
            if let Some(file) = self.listed(listing, FilePlace(candidate)) {
                return Found::File(file);
            }
        }
        if listing.directories.contains(&Directory(&stem.0)) {
            Found::Namespace
        } else {
            Found::Nothing
        }
    }

    fn outcome(
        &self,
        listing: Listing<'_>,
        roots: &[PackageLocation],
        path: FilePlace<'_>,
        import: &ImportNote,
    ) -> ImportOutcome {
        if import.level.0 > 0 {
            let mut directory = Some(directory_of_file(path));
            for _ in 1..import.level.0 {
                directory = directory.and_then(above);
            }
            return match directory.map(|each| self.import_at(listing, each, import)) {
                Some(Found::File(file)) => ImportOutcome::File(file),
                Some(Found::Namespace) => ImportOutcome::Namespace,
                Some(Found::Nothing) | None => ImportOutcome::Unresolved,
            };
        }
        let mut namespace = false;
        for root in roots {
            match self.import_at(listing, Directory(&root.0), import) {
                Found::File(file) => return ImportOutcome::File(file),
                Found::Namespace => namespace = true,
                Found::Nothing => {}
            }
        }
        if namespace {
            return ImportOutcome::Namespace;
        }
        let first = Dotted(import.path.0.split(DOT).next().unwrap_or_default());
        if roots
            .iter()
            .any(|root| self.module_at(listing, Directory(&root.0), first) != Found::Nothing)
        {
            ImportOutcome::Unresolved
        } else {
            ImportOutcome::Outside
        }
    }

    fn roots_for(
        &self,
        listing: Listing<'_>,
        packages: &[PackageLocation],
        path: FilePlace<'_>,
    ) -> Vec<PackageLocation> {
        let own = packages
            .iter()
            .filter(|directory| {
                directory.0.is_empty() || path.0.starts_with(&format!("{}{SEPARATOR}", directory.0))
            })
            .max_by_key(|directory| directory.0.len());
        let mut roots = Vec::new();
        for directory in own
            .into_iter()
            .chain(packages.iter().filter(|each| Some(*each) != own))
        {
            roots.push(directory.clone());
            let source = joined(Directory(&directory.0), FilePlace(SOURCE_LAYOUT));
            if listing.directories.contains(&Directory(&source.0)) {
                roots.push(source);
            }
        }
        roots
    }

    fn package_directories(&self, packages: &PackageSet) -> Vec<PackageLocation> {
        let mut directories: Vec<PackageLocation> = packages
            .packages
            .iter()
            .map(|package| PackageLocation(self.packages.directory_of(&package.manifest).0.into()))
            .collect();
        directories.sort_by(|left, right| left.0.cmp(&right.0));
        directories.dedup();
        if directories.is_empty() {
            directories.push(PackageLocation(ROOT.into()));
        }
        directories
    }
}

impl<P: Packages, I: ryo_language::Instruments> super::interface::ResolveLinks
    for LinksService<P, I>
{
    fn linked(&self, files: &[FilePath], notes: &[Option<Note>], packages: PackageSet) -> Linked {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                // Saved replay catalogs identify this operation by its original name.
                stringify!(LinkResolver.linked)
            )));
        let directories = self.python_directories(files);
        let listing = Listing {
            files,
            directories: &directories,
        };
        let directories_of_packages = self.package_directories(&packages);
        let mut found = Linked::default();
        for (place, (file, note)) in files.iter().zip(notes).enumerate() {
            let Some(note) = note else {
                continue;
            };
            let source = self.file_id(PythonFileIndex(place));
            found.analyzed.push(source);
            let roots = self.roots_for(listing, &directories_of_packages, FilePlace(file.as_ref()));
            for import in &note.imports {
                match self.outcome(listing, &roots, FilePlace(file.as_ref()), import) {
                    ImportOutcome::File(target) if target != source => {
                        found.dependencies.push(Link {
                            source,
                            target,
                            start: import.start,
                            end: import.end,
                            written: import.text.clone(),
                        });
                    }
                    ImportOutcome::Unresolved => found.unresolved.push(UnlinkedImport {
                        file: source,
                        cause: Cause(
                            format!("`{}` {UNRESOLVED_CAUSE}", written_import(import).0).into(),
                        ),
                    }),
                    ImportOutcome::File(_) | ImportOutcome::Namespace | ImportOutcome::Outside => {}
                }
            }
        }
        found
            .dependencies
            .sort_by_key(|link| (link.source, link.start, link.target));
        found.packages = packages;
        self.instruments.leave(start, &[]);
        found
    }
}
