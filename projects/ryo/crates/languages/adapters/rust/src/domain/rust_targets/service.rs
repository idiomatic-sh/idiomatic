//! The `targets` service: the source file of every target of a package, with no IO and no ports. What a directory holds is what the
//! pass has been told; what it has not been told, it wants.

use crate::domain::paths::interface::Paths;
use std::collections::{BTreeMap, BTreeSet};

use super::constants::{
    BENCHES, BIN, BUILD, CRATE_SEPARATOR, EXAMPLES, EXTENSION, HIDDEN, LIBRARY, MAIN,
    PACKAGE_SEPARATOR, SOURCE, TESTS,
};

use crate::domain::paths::types::Entry;
use crate::domain::paths::types::EntryKind;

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

use super::types::TargetDiscovery;

impl<P: Paths> super::interface::DiscoverTargets for TargetDiscovery<P> {
    type Paths = P;
    /// Bind target discovery to the repository's path conventions.
    fn new(paths: P) -> Self {
        Self { paths }
    }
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
                && in_source(&self.paths.told(entries, &source, Vec::new), LIBRARY.into())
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
        // Infer targets in a subdirectory using Cargo's file and main.rs conventions.
        let inferred = |sub: &[Relative],
                        directories: &mut Asked<RepoPath, Vec<Entry>>|
         -> BTreeMap<TargetName, RepoPath> {
            let Some(folder) = sub
                .iter()
                .try_fold(directory.clone(), |at, part| self.paths.join(&at, part))
            else {
                return BTreeMap::new();
            };
            self.paths
                .told(directories, &folder, Vec::new)
                .into_iter()
                .filter(|entry| !entry.name.starts_with(HIDDEN))
                .filter_map(|Entry { name, kind }| {
                    if kind == EntryKind::Directory {
                        let inside = self.paths.written(&folder, &Relative(name.0.clone()));
                        self.paths
                            .told(directories, &inside, Vec::new)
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
        };
        // A named declaration takes precedence over any automatically discovered target.
        let of_kind = |declared: &[TargetSection],
                       found: &BTreeMap<TargetName, RepoPath>,
                       discovery: Discovery|
         -> BTreeSet<RepoPath> {
            let default_name = &package.name;
            let mut named = BTreeSet::new();
            let mut paths = BTreeSet::new();
            for each in declared {
                let name = target_name(each, default_name);
                paths.extend(match &each.path {
                    Section::Present(path) => self.paths.join(directory, &Relative(path.0.clone())),
                    Section::Absent => found.get(&name).cloned(),
                });
                named.extend([name]);
            }
            if discovery == Discovery::Automatic {
                paths.extend(
                    found
                        .iter()
                        .filter(|(name, _)| !named.contains(*name))
                        .map(|(_, path)| path.clone()),
                );
            }
            paths
        };
        let mut targets = BTreeSet::new();
        // The library.
        targets.extend(self.library_of(directory, manifest, package, &mut *entries));
        // The binaries: `src/main.rs` is the one named for the package.
        let mut bins = inferred(
            &[Relative(SOURCE.into()), Relative(BIN.into())],
            &mut *entries,
        );
        if let Some(source) = self.paths.join(directory, &Relative(SOURCE.into()))
            && in_source(&self.paths.told(entries, &source, Vec::new), MAIN.into())
                == SourcePresence::Present
        {
            bins.extend([(
                TargetName(package.name.0.clone()),
                self.paths.written(&source, &Relative(MAIN.into())),
            )]);
        }
        targets.extend(of_kind(&manifest.bins, &bins, package.autobins));
        for (sub, declared, discovery) in [
            (EXAMPLES, &manifest.examples, package.autoexamples),
            (TESTS, &manifest.tests, package.autotests),
            (BENCHES, &manifest.benches, package.autobenches),
        ] {
            let found = inferred(&[Relative(sub.into())], entries);
            targets.extend(of_kind(declared, &found, discovery));
        }
        // The build script.
        match &package.build {
            Build::Disabled => {}
            Build::At(path) => {
                targets.extend(self.paths.join(directory, &Relative(path.0.clone())));
            }
            Build::Found => {
                if in_source(&self.paths.told(entries, directory, Vec::new), BUILD.into())
                    == SourcePresence::Present
                {
                    targets.extend([self.paths.written(directory, &Relative(BUILD.into()))]);
                }
            }
        }
        targets
    }
}

/// Cargo crate naming and target discovery for `RustTargets`.
#[derive(Clone, Debug)]
pub(crate) struct RustTargetsService<Kit> {
    /// Recorder selected by the provider.
    instruments: Kit,
}

impl<Kit: ryo_language::Instruments> RustTargetsService<Kit> {
    /// Select the provider's rust targets policy.
    pub(crate) const fn new(instruments: Kit) -> Self {
        Self { instruments }
    }
}

impl<Kit: ryo_language::Instruments> super::interface::RustTargets for RustTargetsService<Kit> {
    type Discovery<P: Paths> = TargetDiscovery<P>;
    type Batch<I: ryo_language::Instruments, P: Paths> = super::types::TargetBatch<I, P>;
    fn crate_name(&self, name: &PackageName) -> TargetName {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RustTargetsService.crate_name)
            )),
            || crate_name(name),
        )
    }
}

impl<I: ryo_language::Instruments, P: Paths> super::interface::Batch
    for super::types::TargetBatch<I, P>
{
    type Paths = P;
    type Instruments = I;
    fn new(paths: P, instruments: I) -> Self {
        Self { paths, instruments }
    }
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
                    let package = self.paths.directory_of(manifest);
                    let declared: Vec<RepoPath> = roots
                        .get(&package)
                        .into_iter()
                        .flatten()
                        .filter_map(|root| {
                            self.paths
                                .join(&RepoPath(Box::default()), &Relative(root.0.clone()))
                        })
                        .filter(|root| files.contains(root))
                        .collect();

                    emit(package, declared);
                }
            },
        );
    }
}

/// The name a declared target goes by: its own, or the package's when it gives none.
fn target_name(each: &TargetSection, default_name: &PackageName) -> TargetName {
    match &each.name {
        Section::Present(name) => name.clone(),
        Section::Absent => TargetName(default_name.0.clone()),
    }
}

/// Whether a directory listing contains this source file.
fn in_source(entries: &[Entry], file: ryo_language::NameText<'_>) -> SourcePresence {
    if entries
        .iter()
        .any(|each| &*each.name == <&str>::from(file) && each.kind == EntryKind::File)
    {
        SourcePresence::Present
    } else {
        SourcePresence::Missing
    }
}
