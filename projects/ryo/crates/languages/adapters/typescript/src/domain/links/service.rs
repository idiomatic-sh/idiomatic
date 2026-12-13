//! Implementation of `Links`: resolves relative, `paths`, and `baseUrl` TypeScript module imports.

use super::constants::{
    CONFIGURATION, CURRENT, EXTENDS_DEPTH, EXTENSIONS, INDEX, PACKAGE_IMPORT, PARENT, REWRITES,
    ROOT, SEPARATOR, UNRESOLVED_CAUSE, WILDCARD,
};
use super::interface::{Links, ResolveLinks, SourceProjection};
use super::types::LinkResolver;
use super::types::{
    Candidate, Cause, FilePlace, ImportOutcome, Linked, Matched, Options, TypeScriptImportLink,
    Unresolved,
};
use crate::domain::fact_notes::types::{Note, Specifier};
use crate::domain::packages::interface::PackageLocations;
use crate::domain::packages::types::{
    AliasPattern, Directory, ManifestPath, Package, PackageSet, PathAlias, RepositoryPath,
};
use ryo_language::{ByteSpan, FileId, FilePath};

/// Worker-bound operations implementing `Links`.
#[derive(Clone, Debug)]
pub(crate) struct LinksService<I, P> {
    /// Recorder selected for this worker.
    instruments: I,
    /// Paths relative to a declaring package.
    packages: P,
}

impl<I: ryo_language::Instruments, P: PackageLocations> LinksService<I, P> {
    /// Bind the worker and its collaborators once at provider composition.
    pub(crate) const fn new(instruments: I, packages: P) -> Self {
        Self {
            instruments,
            packages,
        }
    }
}

impl<I: ryo_language::Instruments, P: PackageLocations + Clone> LinksService<I, P> {
    /// Binary-searches `files` for `path`.
    fn listed(&self, files: &[FilePath], path: RepositoryPath<'_>) -> Option<FileId> {
        match files.binary_search_by(|each| each.as_ref().cmp(path.0)) {
            Ok(place) => Some(self.file_id(FilePlace(place))),
            Err(_) => None,
        }
    }
}

/// Nearest enclosing `tsconfig.json` above `path`.
fn configuration_of<'a>(packages: &'a PackageSet, path: RepositoryPath<'_>) -> Option<&'a Package> {
    packages
        .entries
        .iter()
        .filter(|package| {
            let (place, name) = package
                .manifest
                .0
                .rsplit_once(SEPARATOR)
                .unwrap_or((ROOT, &package.manifest.0));
            name == CONFIGURATION
                && (place.is_empty()
                    || path
                        .0
                        .strip_prefix(place)
                        .is_some_and(|rest| rest.starts_with(SEPARATOR)))
        })
        .max_by_key(|package| package.manifest.0.len())
}

/// Looks up the configuration at exact `path`.
fn configuration_at<'a>(packages: &'a PackageSet, path: &ManifestPath) -> Option<&'a Package> {
    packages
        .entries
        .iter()
        .find(|package| package.manifest == *path)
}

/// Effective `paths` and `baseUrl` following `extends` chains up to `EXTENDS_DEPTH`.
fn options_of<'a>(packages: &'a PackageSet, configuration: &'a Package) -> Options<'a> {
    let mut aliases: &[PathAlias] = &[];
    let mut base: Option<&ManifestPath> = None;
    let mut pending = vec![configuration];
    let mut followed = 0;
    while let Some(each) = pending.pop() {
        if followed == EXTENDS_DEPTH || (!aliases.is_empty() && base.is_some()) {
            break;
        }
        followed += 1;
        if aliases.is_empty() {
            aliases = &each.declared.aliases;
        }
        base = base.or(each.declared.base_url.as_ref());
        pending.extend(
            each.declared
                .extends
                .iter()
                .filter_map(|path| configuration_at(packages, path)),
        );
    }
    Options { aliases, base }
}

/// Matches `specifier` against a `paths` alias pattern containing at most one `*`.
fn matched<'a>(pattern: &AliasPattern, specifier: &'a Specifier) -> Option<Matched<'a>> {
    match pattern.0.split_once(WILDCARD) {
        Some((prefix, suffix)) => specifier
            .0
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(suffix))
            .map(Matched),
        None => (*pattern.0 == *specifier.0).then_some(Matched(ROOT)),
    }
}

impl<I: ryo_language::Instruments, P: PackageLocations + Clone> Links for LinksService<I, P> {
    type Resolver = LinkResolver<I, Self, P>;
    fn into_resolver(self) -> Self::Resolver {
        LinkResolver {
            instruments: self.instruments.clone(),
            packages: self.packages.clone(),
            links: self,
        }
    }

    fn file_id(&self, place: FilePlace) -> FileId {
        FileId::from(u32::try_from(place.0).unwrap_or(u32::MAX))
    }

    fn normalized(&self, base: Directory<'_>, path: RepositoryPath<'_>) -> Option<Candidate> {
        let mut parts: Vec<&str> = base
            .0
            .split(SEPARATOR)
            .filter(|part| !part.is_empty())
            .collect();
        for part in path.0.split(SEPARATOR) {
            match part {
                PARENT => {
                    let _: &str = parts.pop()?;
                }
                _ if part.is_empty() || part == CURRENT => {}
                _ => parts.push(part),
            }
        }
        Some(Candidate(parts.join(&SEPARATOR.to_string()).into()))
    }

    fn probed(&self, files: &[FilePath], path: RepositoryPath<'_>) -> Option<FileId> {
        if let Some(file) = self.listed(files, path) {
            return Some(file);
        }
        for (ending, endings) in REWRITES {
            if let Some(stem) = path.0.strip_suffix(ending) {
                for each in endings {
                    if let Some(file) = self.listed(files, RepositoryPath(&format!("{stem}{each}")))
                    {
                        return Some(file);
                    }
                }
            }
        }
        let index = if path.0.is_empty() {
            INDEX.to_owned()
        } else {
            format!("{}{SEPARATOR}{INDEX}", path.0)
        };
        EXTENSIONS
            .iter()
            .find_map(|each| self.listed(files, RepositoryPath(&format!("{}{each}", path.0))))
            .or_else(|| {
                EXTENSIONS
                    .iter()
                    .find_map(|each| self.listed(files, RepositoryPath(&format!("{index}{each}"))))
            })
    }
}

impl<I: ryo_language::Instruments, L: Links, P: PackageLocations> ResolveLinks
    for LinkResolver<I, L, P>
{
    fn outcome(
        &self,
        files: &[FilePath],
        packages: &PackageSet,
        path: RepositoryPath<'_>,
        specifier: &Specifier,
    ) -> ImportOutcome {
        let written = &*specifier.0;
        let relative = written == CURRENT
            || written == PARENT
            || written.starts_with(&format!("{CURRENT}{SEPARATOR}"))
            || written.starts_with(&format!("{PARENT}{SEPARATOR}"));
        if relative {
            return self
                .links
                .normalized(self.packages.directory(path), RepositoryPath(written))
                .and_then(|target| self.links.probed(files, RepositoryPath(&target.0)))
                .map_or(ImportOutcome::Unresolved, ImportOutcome::File);
        }
        if written.starts_with(PACKAGE_IMPORT) {
            return ImportOutcome::Unresolved;
        }
        if written.starts_with(SEPARATOR) {
            return ImportOutcome::Outside;
        }
        let Some(configuration) = configuration_of(packages, path) else {
            return ImportOutcome::Outside;
        };
        let options = options_of(packages, configuration);
        let best = options
            .aliases
            .iter()
            .filter_map(|alias| matched(&alias.pattern, specifier).map(|text| (alias, text)))
            .max_by_key(|(alias, _)| {
                alias
                    .pattern
                    .0
                    .split_once(WILDCARD)
                    .map_or(alias.pattern.0.len(), |(prefix, _)| prefix.len())
            });
        if let Some((alias, text)) = best {
            return alias
                .targets
                .iter()
                .filter_map(|target| {
                    self.links.normalized(
                        Directory(ROOT),
                        RepositoryPath(&target.0.replacen(WILDCARD, text.0, 1)),
                    )
                })
                .find_map(|target| self.links.probed(files, RepositoryPath(&target.0)))
                .map_or(ImportOutcome::Unresolved, ImportOutcome::File);
        }
        options
            .base
            .and_then(|base| {
                self.links
                    .normalized(Directory(&base.0), RepositoryPath(&specifier.0))
            })
            .and_then(|target| self.links.probed(files, RepositoryPath(&target.0)))
            .map_or(ImportOutcome::Outside, ImportOutcome::File)
    }

    fn linked(&self, files: &[FilePath], notes: &[Option<Note>], packages: PackageSet) -> Linked {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LinkResolver.linked)
            )));
        let mut found = Linked::default();
        for (place, (file, note)) in files.iter().zip(notes).enumerate() {
            let Some(note) = note else {
                continue;
            };
            let source = self.links.file_id(FilePlace(place));
            found.analyzed.push(source);
            for import in &note.imports {
                match self.outcome(
                    files,
                    &packages,
                    RepositoryPath(file.as_ref()),
                    &import.specifier,
                ) {
                    ImportOutcome::File(target) if target != source => {
                        found.dependencies.push(TypeScriptImportLink {
                            source,
                            target,
                            start: import.start,
                            end: import.end,
                            written: import.text.clone(),
                        });
                    }
                    ImportOutcome::Unresolved => found.unresolved.push(Unresolved {
                        file: source,
                        specifier: import.specifier.clone(),
                    }),
                    ImportOutcome::File(_) | ImportOutcome::Outside => {}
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

impl<I: ryo_language::Instruments, P: PackageLocations + Clone> SourceProjection
    for LinksService<I, P>
{
    fn link_span(&self, link: &TypeScriptImportLink) -> ByteSpan {
        ByteSpan {
            start: link.start,
            end: link.end,
        }
    }
    fn cause_of(&self, unresolved: &Unresolved) -> Cause {
        Cause(format!("`{}` {UNRESOLVED_CAUSE}", unresolved.specifier.0).into())
    }
}
