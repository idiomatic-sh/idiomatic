//! Implementation of `Links`: resolves relative, `paths`, and `baseUrl` TypeScript module imports.
use super::interface::LinksServicePort;
use super::types::{
    Cause, ImportOutcome, Linked, Matched, Options, TypeScriptImportLink, Unresolved,
};
use crate::domain::fact_notes::types::Specifier;
use crate::domain::packages::interface::PackageLocationsServicePort;
use crate::domain::packages::types::{
    AliasPattern, Directory, ManifestPath, Package, PackageSet, PackageView, PathAlias,
    RepositoryPath,
};
use crate::domain::specifiers::constants::{
    CONFIGURATION, CURRENT, EXTENDS_DEPTH, PACKAGE_IMPORT, PARENT, ROOT, SEPARATOR,
    UNRESOLVED_CAUSE, WILDCARD,
};
use crate::domain::specifiers::interface::SpecifiersServicePort;
use crate::domain::specifiers::types::FilePlace;
use ryo_language::ByteSpan;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ManifestInput;

impl<'a> From<&ManifestInput<'a, Linked>> for PackageView<'a> {
    fn from(input: &ManifestInput<'a, Linked>) -> Self {
        Self {
            packages: &input.derived.packages,
            files: input.request.files,
        }
    }
}

/// The selected project policies for links.
#[derive(Clone)]
pub(super) struct LinksService<I, L, P> {
    /// Observer attached to this worker.
    instruments: I,
    /// Import specifier policy.
    links: L,
    /// Selected package path rules.
    packages: P,
}
impl<I, L, P> LinksService<I, L, P>
where
    I: Instruments,
{
    /// Retain the root selections.
    pub(super) const fn new(instruments: I, links: L, packages: P) -> Self {
        Self {
            instruments,
            links,
            packages,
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

impl From<&TypeScriptImportLink> for ByteSpan {
    fn from(link: &TypeScriptImportLink) -> Self {
        ByteSpan {
            start: link.start,
            end: link.end,
        }
    }
}
impl From<&Unresolved> for Cause {
    fn from(unresolved: &Unresolved) -> Self {
        Cause(format!("`{}` {UNRESOLVED_CAUSE}", unresolved.specifier.0).into())
    }
}
impl<I: Instruments, L: SpecifiersServicePort, P: PackageLocationsServicePort> LinksServicePort
    for LinksService<I, L, P>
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
            return match self
                .links
                .normalized(self.packages.directory(path), RepositoryPath(written))
            {
                crate::domain::specifiers::types::NormalizedCandidate::WithinRoot(target) => {
                    Option::<ryo_language::FileId>::from(
                        self.links.probed(files, RepositoryPath(&target.0)),
                    )
                    .map_or(ImportOutcome::Unresolved, ImportOutcome::File)
                }
                crate::domain::specifiers::types::NormalizedCandidate::EscapesRoot => {
                    ImportOutcome::Unresolved
                }
            };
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
                    Option::<crate::domain::specifiers::types::Candidate>::from(
                        self.links.normalized(
                            Directory(ROOT),
                            RepositoryPath(&target.0.replacen(WILDCARD, text.0, 1)),
                        ),
                    )
                })
                .find_map(|target| {
                    Option::<ryo_language::FileId>::from(
                        self.links.probed(files, RepositoryPath(&target.0)),
                    )
                })
                .map_or(ImportOutcome::Unresolved, ImportOutcome::File);
        }
        options
            .base
            .and_then(|base| {
                Option::<crate::domain::specifiers::types::Candidate>::from(
                    self.links
                        .normalized(Directory(&base.0), RepositoryPath(&specifier.0)),
                )
            })
            .and_then(|target| {
                Option::<ryo_language::FileId>::from(
                    self.links.probed(files, RepositoryPath(&target.0)),
                )
            })
            .map_or(ImportOutcome::Outside, ImportOutcome::File)
    }

    fn linked(
        &self,
        files: &[FilePath],
        notes: &[super::types::FileNote],
        packages: PackageSet,
    ) -> Linked {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LinksService.linked)
        )));
        let mut found = Linked::default();
        for (place, (file, note)) in files.iter().zip(notes).enumerate() {
            let super::types::FileNote::Present(note) = note else {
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
