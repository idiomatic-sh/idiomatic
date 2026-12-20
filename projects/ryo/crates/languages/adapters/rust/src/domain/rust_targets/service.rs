//! The `targets` service: the source file of every target of a package, with no IO and no ports. What a directory holds is what the
//! pass has been told; what it has not been told, it wants.
use super::constants::{
    BENCHES, BIN, BUILD, CRATE_SEPARATOR, EXAMPLES, EXTENSION, HIDDEN, LIBRARY, MAIN,
    PACKAGE_SEPARATOR, SOURCE, TESTS,
};
use super::interface::{
    BatchServicePort, CrateNamesServicePort, DiscoverTargetsServicePort, RustTargetsServicePort,
};
use crate::domain::paths::interface::PathsServicePort as Paths;
use crate::domain::paths::types::{
    Asked, DirectoryEntries, Entry, EntryKind, JoinedPath, KnownAnswer, Relative, RepoPath,
    RepoPathSet, Section,
};
use crate::domain::rust_targets::types::{
    Build, Discovery, LibrarySection, Manifest, Package, PackageLibraryRoot, PackageName,
    PackageSection, PackageTargetRoots, SourcePresence, TargetName, TargetPackages, TargetSection,
};
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use std::collections::{BTreeMap, BTreeSet};

/// The name a crate's code writes for the package `name`, or for a dependency a manifest binds to `name`: its `-` written `_`, as
/// Cargo passes it to the compiler.
#[must_use = "discarding the returned value drops computed data"]
fn crate_name(name: &PackageName) -> TargetName {
    TargetName(name.0.replace(PACKAGE_SEPARATOR, CRATE_SEPARATOR).into())
}

impl<I: Instruments, P: Paths> DiscoverTargetsServicePort for RustTargetsService<I, P> {
    fn library_of(
        &self,
        directory: &RepoPath,
        manifest: &Manifest,
        package: &PackageSection,
        entries: &mut Asked<RepoPath, DirectoryEntries>,
    ) -> PackageLibraryRoot {
        if let Section::Present(lib) = &manifest.lib
            && let Section::Present(path) = &lib.path
        {
            return PackageLibraryRoot::from(Option::from(
                self.paths.join(directory, &Relative(path.0.clone())),
            ));
        }
        // SOURCE is a single relative segment. Joining also normalizes repeated
        // directory separators before we consult the repository.
        let JoinedPath::Within(source) = self.paths.join(directory, &Relative(SOURCE.into()))
        else {
            return PackageLibraryRoot::Absent;
        };
        match &manifest.lib {
            Section::Present(_) => {
                PackageLibraryRoot::Found(self.paths.written(&source, &Relative(LIBRARY.into())))
            }
            Section::Absent => PackageLibraryRoot::from(
                (package.autolib == Discovery::Automatic
                    && matches!(
                        self.paths.told(entries, &source),
                        KnownAnswer::Known(DirectoryEntries(listed))
                            if in_source(&listed, LIBRARY.into()) == SourcePresence::Present
                    ))
                .then(|| self.paths.written(&source, &Relative(LIBRARY.into()))),
            ),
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
        entries: &mut Asked<RepoPath, DirectoryEntries>,
    ) -> RepoPathSet {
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
                    Section::Present(path) => {
                        Option::from(self.paths.join(directory, &Relative(path.0.clone())))
                    }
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
        targets.extend(Option::from(self.library_of(
            directory,
            manifest,
            package,
            &mut *entries,
        )));
        // The binaries: `src/main.rs` is the one named for the package.
        let mut bins = self.inferred(
            directory,
            &[Relative(SOURCE.into()), Relative(BIN.into())],
            &mut *entries,
        );
        if let JoinedPath::Within(source) = self.paths.join(directory, &Relative(SOURCE.into()))
            && matches!(
                self.paths.told(entries, &source),
                KnownAnswer::Known(DirectoryEntries(listed))
                    if in_source(&listed, MAIN.into()) == SourcePresence::Present
            )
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
            let found = self.inferred(directory, &[Relative(sub.into())], entries);
            targets.extend(of_kind(declared, &found, discovery));
        }
        // The build script.
        match &package.build {
            Build::Disabled => {}
            Build::At(path) => {
                targets.extend(Option::from(
                    self.paths.join(directory, &Relative(path.0.clone())),
                ));
            }
            Build::Found => {
                if matches!(
                    self.paths.told(entries, directory),
                    KnownAnswer::Known(DirectoryEntries(listed))
                        if in_source(&listed, BUILD.into()) == SourcePresence::Present
                ) {
                    targets.extend([self.paths.written(directory, &Relative(BUILD.into()))]);
                }
            }
        }
        RepoPathSet(targets)
    }
}

/// Resolve names and source roots from the same repository conventions.
#[derive(Debug)]
pub(super) struct RustTargetsService<I, P> {
    /// Repository path conventions.
    paths: P,
    /// Recorder selected for this project worker.
    instruments: I,
}

impl<I: Instruments, P: Paths> RustTargetsService<I, P> {
    /// Discover implicit file and directory targets under a Cargo source directory.
    fn inferred(
        &self,
        directory: &RepoPath,
        sub: &[Relative],
        directories: &mut Asked<RepoPath, DirectoryEntries>,
    ) -> BTreeMap<TargetName, RepoPath> {
        let Some(folder) = sub.iter().try_fold(directory.clone(), |at, part| {
            Option::from(self.paths.join(&at, part))
        }) else {
            return BTreeMap::new();
        };
        let KnownAnswer::Known(DirectoryEntries(listed)) = self.paths.told(directories, &folder)
        else {
            return BTreeMap::new();
        };
        listed
            .into_iter()
            .filter(|entry| !entry.name.starts_with(HIDDEN))
            .filter_map(|Entry { name, kind }| {
                if kind == EntryKind::Directory {
                    let inside = self.paths.written(&folder, &Relative(name.0.clone()));
                    let has_main = matches!(
                        self.paths.told(directories, &inside),
                        KnownAnswer::Known(DirectoryEntries(sub_entries))
                            if sub_entries
                                .iter()
                                .any(|each| &*each.name == MAIN && each.kind == EntryKind::File)
                    );
                    has_main.then(|| {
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
    /// Bind the project worker to the selected policies and recorder.
    pub(super) const fn new(paths: P, instruments: I) -> Self {
        Self { paths, instruments }
    }
}

impl<I: Instruments, P: Paths> RustTargetsServicePort for RustTargetsService<I, P> {}

impl<I: Instruments, P: Paths> CrateNamesServicePort for RustTargetsService<I, P> {
    fn crate_name(&self, name: &PackageName) -> TargetName {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(RustTargetsService.crate_name)
            )),
            || crate_name(name),
        )
    }
}

impl<I: Instruments, P: Paths> BatchServicePort for RustTargetsService<I, P> {
    fn visit_roots(&self, files: &RepoPathSet, roots: &PackageTargetRoots) -> TargetPackages {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TargetBatch.visit_roots)
            )),
            || {
                let mut packages = Vec::new();
                for manifest in files.iter().filter(|path| {
                    path.rsplit('/').next() == Some(crate::domain::paths::constants::MANIFEST)
                }) {
                    let package = self.paths.directory_of(manifest);
                    let declared: Vec<RepoPath> = roots
                        .get(&package)
                        .into_iter()
                        .flatten()
                        .filter_map(|root| {
                            Option::from(
                                self.paths
                                    .join(&RepoPath(Box::default()), &Relative(root.0.clone())),
                            )
                        })
                        .filter(|root| files.contains(root))
                        .collect();

                    packages.push(Package {
                        directory: package,
                        roots: declared,
                    });
                }
                TargetPackages(packages)
            },
        )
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
fn in_source(entries: &[Entry], file: NameText<'_>) -> SourcePresence {
    if entries
        .iter()
        .any(|each| &*each.name == <&str>::from(file) && each.kind == EntryKind::File)
    {
        SourcePresence::Present
    } else {
        SourcePresence::Missing
    }
}
