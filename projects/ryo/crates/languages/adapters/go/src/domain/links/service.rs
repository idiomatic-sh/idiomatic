//! Implementation of `Links`: cross-file Go package import resolution in module mode.

use super::constants::{GO, ROOT, SEPARATOR, TEST, UNREAD_CAUSE, UNRESOLVED_CAUSE};
use super::interface::{LinkProjection, Links};
use super::types::{
    Doubt, GoFileIndex, GoLinkProjection, ImportOutcome, Layout, Linked, Owner, PackageImportLink,
    Rest, Root, UnlinkedFile,
};
use crate::domain::fact_notes::types::{ImportPath, Note};
use crate::domain::modules::constants::MODULE_FILE;
use crate::domain::modules::interface::Modules;
use crate::domain::modules::types::{Cause, Directory, GoModules, Located, Manifest};
use ryo_language::{ByteSpan, FileId, FilePath};

/// Provider-bound Links operations.
#[derive(Clone, Debug)]
pub(crate) struct LinksService<I, M> {
    /// Selected instruments for this provider.
    instruments: I,
    /// Selected modules for this provider.
    modules: M,
}

/// The directory the file at `path` is in.
fn directory(path: &FilePath) -> Directory<'_> {
    Directory(
        path.as_ref()
            .rsplit_once(SEPARATOR)
            .map_or(ROOT, |(directory, _)| directory),
    )
}

/// The directory above `directory`; none above the root.
fn above(directory: Directory<'_>) -> Option<Directory<'_>> {
    if directory.0.is_empty() {
        return None;
    }
    Some(
        directory
            .0
            .rsplit_once(SEPARATOR)
            .map_or(Directory(ROOT), |(parent, _)| Directory(parent)),
    )
}

/// The directory the rest of an import path names under the module's directory `root`.
fn joined(root: Directory<'_>, rest: Rest<'_>) -> Located {
    match (root.0.is_empty(), rest.0.is_empty()) {
        (_, true) => Located(root.0.to_owned()),
        (true, false) => Located(rest.0.to_owned()),
        (false, false) => Located(format!("{}{SEPARATOR}{}", root.0, rest.0)),
    }
}

impl<I: ryo_language::Instruments, M: Modules> LinksService<I, M> {
    /// Bind this provider's instruments and readers.
    pub(crate) const fn new(instruments: I, modules: M) -> Self {
        Self {
            instruments,
            modules,
        }
    }
    /// Convert the position in repository order to the corresponding file id.
    fn file_id(place: GoFileIndex) -> FileId {
        FileId::from(u32::try_from(place.0).unwrap_or(u32::MAX))
    }

    /// Index each package and module by its directory.
    fn layout_of<'a>(&self, files: &'a [FilePath], modules: &'a GoModules) -> Layout<'a> {
        let mut layout = Layout::default();
        for (place, file) in files.iter().enumerate() {
            let raw = file.as_ref();
            if raw.ends_with(GO) && !raw.ends_with(TEST) {
                layout
                    .packages
                    .entry(Located(directory(file).0.to_owned()))
                    .or_default()
                    .push(Self::file_id(GoFileIndex(place)));
            }
        }
        for manifest in &modules.manifests {
            if manifest.declared.module.is_some() {
                let _: Option<Root<'_>> = layout.roots.insert(
                    Located(self.modules.directory_of(&manifest.manifest).0.to_owned()),
                    Root::Module(manifest),
                );
            }
        }
        for refusal in &modules.refused {
            let file = refusal.manifest.0.rsplit(SEPARATOR).next();
            if file == Some(MODULE_FILE) {
                let _: Option<Root<'_>> = layout.roots.insert(
                    Located(self.modules.directory_of(&refusal.manifest).0.to_owned()),
                    Root::Refused(&refusal.manifest),
                );
            }
        }
        layout
    }

    /// Locate the nearest enclosing module.
    fn owner_of<'a>(layout: &Layout<'a>, directory: Directory<'_>) -> Owner<'a> {
        let mut at = Some(directory);
        while let Some(each) = at {
            match layout.roots.get(&Located(each.0.to_owned())) {
                Some(Root::Module(manifest)) => return Owner::Module(manifest),
                Some(Root::Refused(manifest)) => return Owner::Refused(manifest),
                None => at = above(each),
            }
        }
        Owner::Nothing
    }

    /// Resolve an import path within its module.
    fn outcome<'a>(
        &self,
        layout: &'a Layout<'_>,
        module: &Manifest,
        path: &ImportPath,
    ) -> ImportOutcome<'a> {
        let Some(name) = module.declared.module.as_ref() else {
            return ImportOutcome::Outside;
        };
        let rest = if *path.0 == *name.0 {
            Some(ROOT)
        } else {
            path.0
                .strip_prefix(&*name.0)
                .and_then(|rest| rest.strip_prefix(SEPARATOR))
        };
        let Some(rest) = rest else {
            return ImportOutcome::Outside;
        };
        let target = joined(self.modules.directory_of(&module.manifest), Rest(rest));
        let own = matches!(
            Self::owner_of(layout, Directory(&target.0)),
            Owner::Module(found) if found.manifest == module.manifest
        );
        if !own {
            return ImportOutcome::Outside;
        }
        layout
            .packages
            .get(&target)
            .map_or(ImportOutcome::Unresolved, |files| {
                ImportOutcome::Files(files)
            })
    }
}
impl<I: ryo_language::Instruments, M: Modules> Links for LinksService<I, M> {
    type Projection = GoLinkProjection;
    fn linked(&self, files: &[FilePath], notes: &[Option<Note>], modules: GoModules) -> Linked {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LinkResolver.linked)
            )));
        let mut found = Linked::default();
        {
            let layout = self.layout_of(files, &modules);
            for (place, (file, note)) in files.iter().zip(notes).enumerate() {
                let Some(note) = note else {
                    continue;
                };
                let source = Self::file_id(GoFileIndex(place));
                let module = match Self::owner_of(&layout, directory(file)) {
                    Owner::Module(module) => Some(module),
                    Owner::Refused(manifest) => {
                        found.unresolved.push(UnlinkedFile {
                            file: source,
                            doubt: Doubt::Module(manifest.clone()),
                        });
                        continue;
                    }
                    Owner::Nothing => None,
                };
                found.analyzed.push(source);
                let Some(module) = module else {
                    continue;
                };
                for import in &note.imports {
                    match self.outcome(&layout, module, &import.path) {
                        ImportOutcome::Files(targets) => {
                            found.dependencies.extend(
                                targets
                                    .iter()
                                    .filter(|target| **target != source)
                                    .map(|target| PackageImportLink {
                                        source,
                                        target: *target,
                                        start: import.start,
                                        end: import.end,
                                        written: import.text.clone(),
                                    }),
                            );
                        }
                        ImportOutcome::Unresolved => found.unresolved.push(UnlinkedFile {
                            file: source,
                            doubt: Doubt::Path(import.path.clone()),
                        }),
                        ImportOutcome::Outside => {}
                    }
                }
            }
        }
        found
            .dependencies
            .sort_by_key(|link| (link.source, link.start, link.target));
        found.modules = modules;
        self.instruments.leave(start, &[]);
        found
    }
}

impl LinkProjection for GoLinkProjection {
    fn link_span(&self, link: &PackageImportLink) -> ByteSpan {
        ByteSpan {
            start: link.start,
            end: link.end,
        }
    }

    fn cause_of(&self, unresolved: &UnlinkedFile) -> Cause {
        match &unresolved.doubt {
            Doubt::Path(path) => Cause(format!("`{}` {UNRESOLVED_CAUSE}", path.0).into()),
            Doubt::Module(manifest) => Cause(format!("{} {UNREAD_CAUSE}", manifest.0).into()),
        }
    }
}
