//! The `targets` service: the source file of every target of a package, with no IO and no ports. What a directory holds is what the
//! pass has been told; what it has not been told, it wants.

use crate::domain::paths::interface::Paths;
use crate::domain::paths::service::PathsService;
use std::collections::{BTreeMap, BTreeSet};

use super::constants::{
    BENCHES, BIN, BUILD, CRATE_SEPARATOR, EXAMPLES, EXTENSION, HIDDEN, LIBRARY, MAIN,
    PACKAGE_SEPARATOR, SOURCE, TESTS,
};

use crate::domain::paths::types::Entry;
use crate::domain::paths::types::EntryKind;
use crate::domain::paths::types::EntryName;
use crate::domain::paths::types::RepoPath;
use crate::domain::paths::types::Section;
use crate::domain::paths::types::{Asked, Relative};
use crate::domain::rust_targets::types::Build;
use crate::domain::rust_targets::types::Discovery;
use crate::domain::rust_targets::types::LibrarySection;
use crate::domain::rust_targets::types::Manifest;
use crate::domain::rust_targets::types::PackageName;
use crate::domain::rust_targets::types::PackageSection;
use crate::domain::rust_targets::types::SourcePresence;
use crate::domain::rust_targets::types::TargetName;
use crate::domain::rust_targets::types::TargetSection;

/// The name a crate's code writes for the package `name`, or for a dependency a manifest binds to `name`: its `-` written `_`, as
/// Cargo passes it to the compiler.
#[must_use = "discarding the returned value drops computed data"]
fn crate_name(name: &PackageName) -> TargetName {
    TargetName(name.0.replace(PACKAGE_SEPARATOR, CRATE_SEPARATOR).into())
}

/// Resolve a package's declared and implicit source locations.
#[derive(Debug)]
pub(crate) struct TargetDiscovery<P> {
    /// Path semantics selected by the Rust provider.
    paths: P,
}

impl<P: Paths> TargetDiscovery<P> {
    /// Bind target discovery to the repository's path conventions.
    pub(crate) const fn new(paths: P) -> Self {
        Self { paths }
    }
    /// Whether the pass was told that `source` holds the file `file`.
    fn in_source(
        &self,
        entries: &mut Asked<RepoPath, Vec<Entry>>,
        source: &RepoPath,
        file: &EntryName,
    ) -> SourcePresence {
        if self
            .paths
            .told(entries, source, Vec::new)
            .iter()
            .any(|each| each.name == *file && each.kind == EntryKind::File)
        {
            SourcePresence::Present
        } else {
            SourcePresence::Missing
        }
    }

    /// The targets Cargo finds by their place in a directory of the package: `<sub>/*.rs` and `<sub>/*/main.rs`, by name.
    fn inferred(
        &self,
        directory: &RepoPath,
        sub: &[Relative],
        entries: &mut Asked<RepoPath, Vec<Entry>>,
    ) -> BTreeMap<TargetName, RepoPath> {
        let mut folder = directory.clone();
        for part in sub {
            let Some(next) = self.paths.join(&folder, part) else {
                return BTreeMap::new();
            };
            folder = next;
        }
        self.paths
            .told(entries, &folder, Vec::new)
            .into_iter()
            .filter(|entry| !entry.name.starts_with(HIDDEN))
            .filter_map(|Entry { name, kind }| {
                if kind == EntryKind::Directory {
                    let inside = self.paths.written(&folder, &Relative(name.0.clone()));
                    self.paths
                        .told(entries, &inside, Vec::new)
                        .iter()
                        .any(|each| &*each.name == MAIN && each.kind == EntryKind::File)
                        .then(|| {
                            (
                                TargetName(name.0.clone()),
                                self.paths.written(&inside, &Relative(MAIN.into())),
                            )
                        })
                } else {
                    name.strip_suffix(EXTENSION).map(|stem| {
                        (
                            TargetName(stem.into()),
                            self.paths.written(&folder, &Relative(name.0.clone())),
                        )
                    })
                }
            })
            .collect()
    }

    /// The source files of the targets of one kind: the ones declared, then the ones found, unless the package leaves them out.
    fn of_kind(
        &self,
        directory: &RepoPath,
        declared: &[TargetSection],
        found: &BTreeMap<TargetName, RepoPath>,
        default_name: &PackageName,
        discovery: Discovery,
    ) -> BTreeSet<RepoPath> {
        let named: BTreeSet<TargetName> = declared
            .iter()
            .map(|each| Self::target_name(each, default_name))
            .collect();
        let mut paths: BTreeSet<RepoPath> = declared
            .iter()
            .filter_map(|each| match &each.path {
                Section::Present(path) => self.paths.join(directory, &Relative(path.0.clone())),
                Section::Absent => found.get(&Self::target_name(each, default_name)).cloned(),
            })
            .collect();
        if discovery == Discovery::Automatic {
            paths.extend(
                found
                    .iter()
                    .filter(|(name, _)| !named.contains(*name))
                    .map(|(_, path)| path.clone()),
            );
        }
        paths
    }

    /// The name a declared target goes by: its own, or the package's when it gives none.
    fn target_name(each: &TargetSection, default_name: &PackageName) -> TargetName {
        match &each.name {
            Section::Present(name) => name.clone(),
            Section::Absent => TargetName(default_name.0.clone()),
        }
    }
}
impl<P: Paths> super::interface::DiscoverTargets for TargetDiscovery<P> {
    fn library_of(
        &self,
        directory: &RepoPath,
        manifest: &Manifest,
        package: &PackageSection,
        entries: &mut Asked<RepoPath, Vec<Entry>>,
    ) -> Option<RepoPath> {
        if let Section::Present(lib) = &manifest.lib
            && let Section::Present(path) = &lib.path
        {
            return self.paths.join(directory, &Relative(path.0.clone()));
        }
        // SOURCE is a single relative segment. Joining also normalizes repeated
        // directory separators before we consult the repository.
        let source = self.paths.join(directory, &Relative(SOURCE.into()))?;
        match &manifest.lib {
            Section::Present(_) => Some(self.paths.written(&source, &Relative(LIBRARY.into()))),
            Section::Absent => (package.autolib == Discovery::Automatic
                && self.in_source(entries, &source, &EntryName(LIBRARY.into()))
                    == SourcePresence::Present)
                .then(|| self.paths.written(&source, &Relative(LIBRARY.into()))),
        }
    }

    fn library_name(&self, manifest: &Manifest, package: &PackageSection) -> TargetName {
        match &manifest.lib {
            Section::Present(LibrarySection {
                name: Section::Present(name),
                ..
            }) => name.clone(),
            Section::Absent
            | Section::Present(LibrarySection {
                name: Section::Absent,
                ..
            }) => crate_name(&package.name),
        }
    }

    fn targets_of(
        &self,
        directory: &RepoPath,
        manifest: &Manifest,
        package: &PackageSection,
        entries: &mut Asked<RepoPath, Vec<Entry>>,
    ) -> BTreeSet<RepoPath> {
        let mut targets = BTreeSet::new();
        // The library.
        targets.extend(self.library_of(directory, manifest, package, &mut *entries));
        // The binaries: `src/main.rs` is the one named for the package.
        let mut bins = self.inferred(
            directory,
            &[Relative(SOURCE.into()), Relative(BIN.into())],
            &mut *entries,
        );
        if let Some(source) = self.paths.join(directory, &Relative(SOURCE.into()))
            && self.in_source(entries, &source, &EntryName(MAIN.into())) == SourcePresence::Present
        {
            bins.extend([(
                TargetName(package.name.0.clone()),
                self.paths.written(&source, &Relative(MAIN.into())),
            )]);
        }
        targets.extend(self.of_kind(
            directory,
            &manifest.bins,
            &bins,
            &package.name,
            package.autobins,
        ));
        targets.extend(self.of_kind(
            directory,
            &manifest.examples,
            &self.inferred(directory, &[Relative(EXAMPLES.into())], &mut *entries),
            &package.name,
            package.autoexamples,
        ));
        targets.extend(self.of_kind(
            directory,
            &manifest.tests,
            &self.inferred(directory, &[Relative(TESTS.into())], &mut *entries),
            &package.name,
            package.autotests,
        ));
        targets.extend(self.of_kind(
            directory,
            &manifest.benches,
            &self.inferred(directory, &[Relative(BENCHES.into())], &mut *entries),
            &package.name,
            package.autobenches,
        ));
        // The build script.
        match &package.build {
            Build::Disabled => {}
            Build::At(path) => {
                targets.extend(self.paths.join(directory, &Relative(path.0.clone())));
            }
            Build::Found => {
                if self
                    .paths
                    .told(entries, directory, Vec::new)
                    .iter()
                    .any(|each| &*each.name == BUILD && each.kind == EntryKind::File)
                {
                    targets.extend([self.paths.written(directory, &Relative(BUILD.into()))]);
                }
            }
        }
        targets
    }
}

/// Stateless service implementing `Targets`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RustTargetsService;

impl super::interface::RustTargets for RustTargetsService {
    type Batch<'i, I: ryo_language::Instruments + 'i> = super::types::TargetBatch<'i, I>;
    fn batch<'i, I>(&self, instruments: &'i I) -> Self::Batch<'i, I>
    where
        I: ryo_language::Instruments,
    {
        super::types::TargetBatch { instruments }
    }

    fn crate_name(&self, name: &PackageName) -> TargetName {
        crate_name(name)
    }
}

impl<I: ryo_language::Instruments> super::interface::Batch for super::types::TargetBatch<'_, I> {
    fn visit_roots(
        &self,
        files: &BTreeSet<RepoPath>,
        roots: &BTreeMap<RepoPath, BTreeSet<RepoPath>>,
        mut emit: impl FnMut(RepoPath, Vec<RepoPath>),
    ) {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TargetBatch.visit_roots)
            )),
            || {
                for manifest in files.iter().filter(|path| {
                    path.rsplit('/').next() == Some(crate::domain::paths::constants::MANIFEST)
                }) {
                    let package = PathsService.directory_of(manifest);
                    let declared: Vec<RepoPath> = roots
                        .get(&package)
                        .into_iter()
                        .flatten()
                        .filter_map(|root| {
                            PathsService.join(&RepoPath(Box::default()), &Relative(root.0.clone()))
                        })
                        .filter(|root| files.contains(root))
                        .collect();

                    emit(package, declared);
                }
            },
        );
    }
}
