//! Implementation of `Links`: cross-file Go package import resolution in module mode.

use super::constants::{GO, ROOT, SEPARATOR, TEST, UNREAD_CAUSE, UNRESOLVED_CAUSE};
use super::interface::{Links, ResolveLinks};
use super::types::LinkResolver;
use super::types::{
    Doubt, GoFileIndex, ImportOutcome, Layout, Linked, Owner, PackageImportLink, Rest, Root,
    UnlinkedFile,
};
use crate::domain::fact_notes::types::{ImportPath, Note};
use crate::domain::modules::constants::MODULE_FILE;
use crate::domain::modules::interface::Modules as _;
use crate::domain::modules::service::ModulesService;
use crate::domain::modules::types::{Cause, Directory, GoModules, Located, Manifest};
use ryo_language::{ByteSpan, FileId, FilePath, ManifestInput};

/// Stateless service implementing `Links`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LinksService;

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

impl Links for LinksService {
    fn named_symbol(
        &self,
        symbols: &mut ryo_language::Symbols,
        text: ryo_language::NameText<'_>,
    ) -> ryo_language::Symbol {
        use ryo_language::SymbolTable as _;
        ryo_language::SymbolTableService.intern_derived(
            symbols,
            ryo_language::ByteSlice::from(&[][..]),
            text,
        )
    }

    type Resolver<I: ryo_language::Instruments> = LinkResolver<I>;

    fn resolver<I>(&self, instruments: I) -> Self::Resolver<I>
    where
        I: ryo_language::Instruments,
    {
        LinkResolver { instruments }
    }

    fn file_id(&self, place: GoFileIndex) -> FileId {
        FileId::from(u32::try_from(place.0).unwrap_or(u32::MAX))
    }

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

    fn modules_in<'a>(&self, input: &ManifestInput<'a, Linked>) -> &'a GoModules {
        &input.derived.modules
    }

    fn layout_of<'a>(&self, files: &'a [FilePath], modules: &'a GoModules) -> Layout<'a> {
        let mut layout = Layout::default();
        for (place, file) in files.iter().enumerate() {
            let raw = file.as_ref();
            if raw.ends_with(GO) && !raw.ends_with(TEST) {
                layout
                    .packages
                    .entry(Located(directory(file).0.to_owned()))
                    .or_default()
                    .push(self.file_id(GoFileIndex(place)));
            }
        }
        for manifest in &modules.manifests {
            if manifest.declared.module.is_some() {
                let _: Option<Root<'_>> = layout.roots.insert(
                    Located(ModulesService.directory_of(&manifest.manifest).0.to_owned()),
                    Root::Module(manifest),
                );
            }
        }
        for refusal in &modules.refused {
            let file = refusal.manifest.0.rsplit(SEPARATOR).next();
            if file == Some(MODULE_FILE) {
                let _: Option<Root<'_>> = layout.roots.insert(
                    Located(ModulesService.directory_of(&refusal.manifest).0.to_owned()),
                    Root::Refused(&refusal.manifest),
                );
            }
        }
        layout
    }

    fn owner_of<'a>(&self, layout: &Layout<'a>, directory: Directory<'_>) -> Owner<'a> {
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
        let target = joined(ModulesService.directory_of(&module.manifest), Rest(rest));
        let own = matches!(
            self.owner_of(layout, Directory(&target.0)),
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

impl<I: ryo_language::Instruments> ResolveLinks for LinkResolver<I> {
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
            let layout = LinksService.layout_of(files, &modules);
            for (place, (file, note)) in files.iter().zip(notes).enumerate() {
                let Some(note) = note else {
                    continue;
                };
                let source = LinksService.file_id(GoFileIndex(place));
                let module = match LinksService.owner_of(&layout, directory(file)) {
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
                    match LinksService.outcome(&layout, module, &import.path) {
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
